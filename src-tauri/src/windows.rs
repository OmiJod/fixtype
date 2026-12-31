use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const SETTINGS: &str = "settings";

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
            .inner_size(500.0, 680.0)
            .min_inner_size(420.0, 480.0)
            .center()
            .build();
    });
}
