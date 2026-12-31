//! What the pages may ask the app to do.

use crate::message::{Problem, UiError};
use crate::session::Sessions;
use crate::settings::{ProviderKind, Settings};
use crate::{Config, secret, windows};
use fixtype_ai::{
    Action, AiError, GEMINI_BASE, Gemini, OpenAiCompatible, Provider, Rewrite, Style, is_this_pc,
};
use fixtype_selection::{Desktop, ReplaceOutcome, WinDesktop, capture, replace};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::{spawn, spawn_blocking};
use tauri::{AppHandle, Manager, State};

const ONLINE_TIMEOUT: Duration = Duration::from_secs(30);
/// Local models can take a while to load.
const LOCAL_TIMEOUT: Duration = Duration::from_secs(120);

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
        let sessions = app.state::<Sessions>();
        let popup_in_front = app
            .get_webview_window(windows::POPUP)
            .is_some_and(|popup| popup.is_focused().unwrap_or(false));
        let behind = sessions.last_window().filter(|_| popup_in_front);
        let id = sessions.begin();
        // Read the selection before showing the popup, which takes focus.
        let Some(result) = on_desktop(move |d| capture(d, behind)).await else {
            return;
        };
        sessions.captured(id, result);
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
    let provider = provider(&settings, key)?;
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

/// The AI the settings ask for.
pub fn provider(settings: &Settings, key: Option<String>) -> Result<Provider, Problem> {
    match settings.provider {
        ProviderKind::Gemini => {
            let key = key.ok_or(Problem::Ai(AiError::BadKey, ProviderKind::Gemini))?;
            let gemini = Gemini::new(GEMINI_BASE, &key, &settings.model, ONLINE_TIMEOUT);
            Ok(Provider::Gemini(gemini))
        }
        ProviderKind::Other => {
            let url = settings.other_url.trim();
            let timeout = if is_this_pc(url) {
                LOCAL_TIMEOUT
            } else {
                ONLINE_TIMEOUT
            };
            OpenAiCompatible::new(url, key.as_deref(), &settings.model, timeout)
                .map(Provider::OpenAi)
                .map_err(|_| Problem::BadAddress)
        }
    }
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
            windows::show_popup_again(&app);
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
pub async fn close_popup(app: AppHandle, sessions: State<'_, Sessions>) -> Result<(), ()> {
    let session = sessions.state().0;
    sessions.close(session);
    hide_popup_when_keys_are_up(&app, session).await;
    Ok(())
}

#[tauri::command]
pub async fn open_settings(app: AppHandle, sessions: State<'_, Sessions>) -> Result<(), ()> {
    close_popup(app.clone(), sessions).await?;
    windows::open_settings(&app);
    Ok(())
}

/// Hiding the popup puts the user's app back in front. If Enter were still held
/// at that moment, it could send their message.
async fn hide_popup_when_keys_are_up(app: &AppHandle, session: u64) {
    let _ = spawn_blocking(|| WinDesktop::new().wait_keys_released(Duration::from_secs(60))).await;
    if app.state::<Sessions>().state().0 == session {
        windows::hide_popup(app);
    }
}
