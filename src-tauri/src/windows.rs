//! The popup, the short notice, and the Settings window.

use fixtype_selection::WindowId;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{
    App, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};

pub const POPUP: &str = "popup";
pub const NOTICE: &str = "notice";
pub const SETTINGS: &str = "settings";

const POPUP_WIDTH: f64 = 460.0;
const POPUP_MAX_HEIGHT: f64 = 560.0;
const NOTICE_SIZE: (f64, f64) = (260.0, 48.0);
const NOTICE_TIME: Duration = Duration::from_secs(4);

/// Where the mouse was when the hotkey was pressed, and whether the popup still
/// has to be shown for that press.
#[derive(Default)]
pub struct PopupPlace(Mutex<((i32, i32), bool)>);

/// Creates the popup and the notice, both hidden.
pub fn create_hidden(app: &App) -> tauri::Result<()> {
    app.manage(PopupPlace::default());
    let page = |name: &str| WebviewUrl::App(format!("{name}.html").into());
    WebviewWindowBuilder::new(app, POPUP, page(POPUP))
        .title("FixType")
        .inner_size(POPUP_WIDTH, 64.0)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    WebviewWindowBuilder::new(app, NOTICE, page(NOTICE))
        .title("FixType")
        .inner_size(NOTICE_SIZE.0, NOTICE_SIZE.1)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .visible(false)
        .build()?;
    Ok(())
}

/// Tells the popup page about a new session. The popup appears once the page
/// has drawn it and calls [`fit_popup`], so old results never flash up.
pub fn announce_session(app: &AppHandle) {
    let cursor = app
        .cursor_position()
        .map(|p| (p.x as i32, p.y as i32))
        .unwrap_or_default();
    *app.state::<PopupPlace>().0.lock().unwrap() = (cursor, true);
    let _ = app.emit_to(POPUP, "new-session", ());
}

/// Sizes the popup to its content, keeps it on screen, and shows it if it's new.
pub fn fit_popup(app: &AppHandle, height: f64) {
    let Some(popup) = app.get_webview_window(POPUP) else {
        return;
    };
    let (cursor, new) = {
        let state = app.state::<PopupPlace>();
        let mut place = state.0.lock().unwrap();
        (place.0, std::mem::take(&mut place.1))
    };
    move_near(
        &popup,
        cursor,
        (POPUP_WIDTH, height.clamp(48.0, POPUP_MAX_HEIGHT)),
    );
    if new {
        let _ = popup.show();
        let _ = popup.set_focus();
    }
}

/// The popup's window, as the selection code sees it.
pub fn popup_id(app: &AppHandle) -> Option<WindowId> {
    let handle = app.get_webview_window(POPUP)?.hwnd().ok()?;
    Some(WindowId(handle.0 as isize))
}

pub fn hide_popup(app: &AppHandle) {
    if let Some(popup) = app.get_webview_window(POPUP) {
        let _ = popup.hide();
    }
}

pub fn show_popup_again(app: &AppHandle) {
    if let Some(popup) = app.get_webview_window(POPUP) {
        let _ = popup.show();
        let _ = popup.set_focus();
    }
}

/// Shows "Press Ctrl+V to paste" for a few seconds, without taking focus.
pub fn show_notice(app: &AppHandle) {
    static LATEST: AtomicU64 = AtomicU64::new(0);
    let this = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(notice) = app.get_webview_window(NOTICE) else {
        return;
    };
    let cursor = app.state::<PopupPlace>().0.lock().unwrap().0;
    move_near(&notice, cursor, NOTICE_SIZE);
    set_visible_without_focus(&notice, true);
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(NOTICE_TIME);
        if LATEST.load(Ordering::SeqCst) == this {
            set_visible_without_focus(&notice, false);
        }
    });
}

fn set_visible_without_focus(window: &WebviewWindow, visible: bool) {
    let inner = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(handle) = inner.hwnd() {
            let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            let _ = unsafe { ShowWindow(HWND(handle.0.cast::<c_void>()), command) };
        }
    });
}

fn move_near(window: &WebviewWindow, cursor: (i32, i32), size: (f64, f64)) {
    let Ok(Some(monitor)) = window.monitor_from_point(cursor.0.into(), cursor.1.into()) else {
        return;
    };
    let scale = monitor.scale_factor();
    let size = (
        (size.0 * scale).round() as i32,
        (size.1 * scale).round() as i32,
    );
    let area = monitor.work_area();
    let area = Area {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width as i32,
        height: area.size.height as i32,
    };
    let (x, y) = place(cursor, size, area);
    // Moving to a monitor with different scaling makes Windows resize the window,
    // so set the size after the move.
    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
}

/// Opens Settings, or brings it to the front if it is already open.
pub fn open_settings(app: &AppHandle) {
    let app = app.clone();
    // Creating a window directly inside an event handler can hang on Windows.
    tauri::async_runtime::spawn(async move {
        if let Some(window) = app.get_webview_window(SETTINGS) {
            let _ = window.unminimize();
            let _ = window.set_focus();
            return;
        }
        let page = WebviewUrl::App("settings.html".into());
        let _ = WebviewWindowBuilder::new(&app, SETTINGS, page)
            .title("FixType Settings")
            .inner_size(500.0, 620.0)
            .min_inner_size(420.0, 480.0)
            // Small or zoomed-in screens: stay above the taskbar, and let the page scroll.
            .prevent_overflow()
            .center()
            .build();
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Just below the mouse, moved as needed to stay inside the work area.
pub fn place(cursor: (i32, i32), size: (i32, i32), area: Area) -> (i32, i32) {
    let x = (cursor.0 + 8).min(area.x + area.width - size.0).max(area.x);
    let y = (cursor.1 + 16)
        .min(area.y + area.height - size.1)
        .max(area.y);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    /// A monitor to the left of and above the main one.
    const LEFT: Area = Area {
        x: -1280,
        y: -200,
        width: 1280,
        height: 984,
    };

    fn fits((x, y): (i32, i32), (w, h): (i32, i32), a: Area) -> bool {
        x >= a.x && y >= a.y && x + w <= a.x + a.width && y + h <= a.y + a.height
    }

    #[test]
    fn place_keeps_popup_on_screen() {
        let size = (460, 560);
        for (cursor, area) in [
            ((100, 100), MAIN),
            ((1919, 1039), MAIN),
            ((0, 0), MAIN),
            ((-1, 783), LEFT),
            ((-1280, -200), LEFT),
        ] {
            assert!(fits(place(cursor, size, area), size, area), "{cursor:?}");
        }
    }

    #[test]
    fn place_is_just_below_the_mouse_when_there_is_room() {
        let (x, y) = place((100, 100), (460, 64), MAIN);
        assert!(
            (100..130).contains(&x) && (101..130).contains(&y),
            "{x},{y}"
        );
    }

    #[test]
    fn popup_bigger_than_the_screen_shows_its_top_left() {
        let small = Area {
            x: 10,
            y: 20,
            width: 300,
            height: 200,
        };
        assert_eq!(place((100, 100), (460, 560), small), (10, 20));
    }
}
