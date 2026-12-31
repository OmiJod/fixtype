//! What the pages may ask the app to do.

use crate::message::{Problem, UiError};
use crate::session::Sessions;
use crate::setup::{self, Draft, SettingsView, TestResult};
use crate::{Config, hotkey, secret, windows};
use fixtype_ai::{Action, GEMINI_BASE, Rewrite, Style};
use fixtype_selection::{Desktop, ReplaceOutcome, WinDesktop, WindowKind, capture, replace};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::{spawn, spawn_blocking};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

/// Held while using the clipboard. Two hotkey presses at once would otherwise
/// save each other's copied text as the user's clipboard.
static DESKTOP: Mutex<()> = Mutex::new(());

async fn on_desktop<T: Send + 'static>(
    work: impl FnOnce(&WinDesktop) -> T + Send + 'static,
) -> Option<T> {
    spawn_blocking(move || {
        let _one_at_a_time = DESKTOP.lock().unwrap_or_else(|broken| broken.into_inner());
        work(&WinDesktop::new())
    })
    .await
    .ok()
}

pub fn on_hotkey(app: &AppHandle) {
    let app = app.clone();
    spawn(async move {
        if !setup::is_set_up(&app.state::<Config>()) {
            windows::open_settings(&app);
            return;
        }
        let sessions = app.state::<Sessions>();
        let popup = windows::popup_id(&app);
        let last = sessions.last_window();
        let id = sessions.begin();
        // Read the selection before showing the popup, which takes focus.
        let read = on_desktop(move |d| {
            let front = d.foreground();
            let behind = last.filter(|_| front == popup);
            let target = front.filter(|w| d.kind(*w) != WindowKind::Own).or(behind);
            (target, capture(d, behind))
        });
        let Some((target, result)) = read.await else {
            return;
        };
        sessions.captured(id, target, result);
        if sessions.state().0 == id {
            windows::announce_session(&app);
        }
    });
}

#[derive(Serialize)]
pub struct PopupState {
    session: u64,
    error: Option<UiError>,
}

#[tauri::command]
pub fn popup_state(sessions: State<'_, Sessions>) -> PopupState {
    let (session, error) = sessions.state();
    PopupState {
        session,
        error: error.map(|e| Problem::Capture(e).into()),
    }
}

#[tauri::command]
pub async fn rewrite(
    sessions: State<'_, Sessions>,
    config: State<'_, Config>,
    session: u64,
    action: Action,
) -> Result<Vec<Rewrite>, UiError> {
    let (text, request) = sessions.start_request(session).ok_or(Problem::OldPopup)?;
    let settings = config.settings.lock().unwrap().clone();
    let key = secret::load_key(&config.dir, settings.provider);
    let provider = setup::provider(&settings, key, GEMINI_BASE)?;
    let results = request
        .run_until_cancelled(provider.rewrite(action, &text))
        .await
        .ok_or(Problem::OldPopup)?
        .map_err(|error| Problem::Ai(error, settings.provider))?;
    if !sessions.store(session, &request, results.clone()) {
        return Err(Problem::OldPopup.into());
    }
    Ok(results)
}

#[tauri::command]
pub async fn replace_with(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    session: u64,
    style: Style,
) -> Result<(), UiError> {
    let (original, text) = sessions
        .start_replace(session, style)
        .ok_or(Problem::OldPopup)?;
    let popup = app.clone();
    let outcome =
        on_desktop(move |d| replace(d, &original, &text, || windows::hide_popup(&popup))).await;
    match outcome {
        Some(Ok(ReplaceOutcome::Replaced)) => sessions.close(session),
        Some(Ok(ReplaceOutcome::LeftOnClipboard)) => {
            sessions.close(session);
            hide_popup_when_keys_are_up(&app, session).await;
            windows::show_notice(&app);
        }
        Some(Err(_)) | None => {
            sessions.replace_failed(session);
            if sessions.state().0 == session {
                windows::show_popup_again(&app);
            }
            return Err(Problem::ClipboardBusy.into());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn copy_result(
    sessions: State<'_, Sessions>,
    session: u64,
    style: Style,
) -> Result<(), UiError> {
    let text = sessions.result(session, style).ok_or(Problem::OldPopup)?;
    match on_desktop(move |d| d.write_text(&text.replace('\n', "\r\n"))).await {
        Some(Ok(())) => Ok(()),
        _ => Err(Problem::ClipboardBusy.into()),
    }
}

#[tauri::command]
pub async fn fit_popup(app: AppHandle, height: f64) {
    windows::fit_popup(&app, height);
}

#[tauri::command]
pub async fn close_popup(app: AppHandle) {
    let sessions = app.state::<Sessions>();
    let session = sessions.state().0;
    sessions.close(session);
    hide_popup_when_keys_are_up(&app, session).await;
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    close_popup(app.clone()).await;
    windows::open_settings(&app);
}

#[tauri::command]
pub fn load_settings(app: AppHandle, config: State<'_, Config>) -> SettingsView {
    setup::view(&config, hotkey::works(&app))
}

#[tauri::command]
pub async fn test_connection(
    config: State<'_, Config>,
    draft: Draft,
) -> Result<TestResult, UiError> {
    Ok(setup::check(&config, &draft, GEMINI_BASE).await?)
}

/// Not async on purpose: this keeps it on the main thread, where hotkeys must change.
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    config: State<'_, Config>,
    draft: Draft,
) -> Result<(), UiError> {
    let saved = setup::save(&config, draft, |keys| hotkey::set_hotkey(&app, keys))?;
    let autostart = app.autolaunch();
    if autostart.is_enabled().unwrap_or(false) != saved.start_with_windows {
        let _ = if saved.start_with_windows {
            autostart.enable()
        } else {
            autostart.disable()
        };
    }
    Ok(())
}

#[tauri::command]
pub async fn open_key_page(app: AppHandle) {
    let _ = app
        .opener()
        .open_url("https://aistudio.google.com/apikey", None::<&str>);
}

/// Hiding the popup puts the user's app back in front. If Enter were still held
/// at that moment, it could send their message.
async fn hide_popup_when_keys_are_up(app: &AppHandle, session: u64) {
    let _ = spawn_blocking(|| WinDesktop::new().wait_keys_released(Duration::from_secs(60))).await;
    if app.state::<Sessions>().state().0 == session {
        windows::hide_popup(app);
    }
}
