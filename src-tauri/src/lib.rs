mod commands;
mod hotkey;
mod message;
mod secret;
mod session;
mod settings;
mod setup;
mod windows;

use hotkey::ActiveHotkey;
use session::Sessions;
use settings::Settings;
use std::{path::PathBuf, sync::Mutex};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::ShortcutState;

/// The saved settings and the folder they live in.
struct Config {
    dir: PathBuf,
    settings: Mutex<Settings>,
}

pub fn run() {
    tauri::Builder::default()
        // The single-instance plugin must come first.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            windows::open_settings(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    // It also fires when the keys are released.
                    if event.state() == ShortcutState::Pressed {
                        commands::on_hotkey(app);
                    }
                })
                .build(),
        )
        .manage(ActiveHotkey::default())
        .manage(Sessions::default())
        .invoke_handler(tauri::generate_handler![
            commands::popup_state,
            commands::rewrite,
            commands::replace_with,
            commands::copy_result,
            commands::fit_popup,
            commands::close_popup,
            commands::open_settings,
            commands::load_settings,
            commands::test_connection,
            commands::save_settings,
            commands::open_key_page,
        ])
        .on_window_event(|window, event| {
            // Alt+F4 must only hide these two. They are made once and reused.
            if let WindowEvent::CloseRequested { api, .. } = event
                && [windows::POPUP, windows::NOTICE].contains(&window.label())
            {
                api.prevent_close();
                if window.label() == windows::POPUP {
                    let app = window.app_handle().clone();
                    tauri::async_runtime::spawn(commands::close_popup(app));
                }
            }
        })
        .setup(|app| {
            start(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("FixType could not start")
        .run(|_, event| {
            // Closing the last window leaves FixType in the tray. Only Quit has a code.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

fn start(app: &App) -> tauri::Result<()> {
    let dir = app.path().app_config_dir()?;
    let settings = Settings::load(&dir);
    let hotkey = settings.hotkey.clone();
    app.manage(Config {
        dir,
        settings: Mutex::new(settings),
    });

    windows::create_hidden(app)?;

    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let pause_item = CheckMenuItem::with_id(app, "pause", "Pause", true, false, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings_item, &pause_item, &quit_item])?;
    TrayIconBuilder::with_id("main")
        .icon(
            app.default_window_icon()
                .expect("the icon is built in")
                .clone(),
        )
        .tooltip("FixType")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "settings" => windows::open_settings(app),
            "pause" => {
                let paused = pause_item.is_checked().unwrap_or(false);
                if hotkey::set_paused(app, paused).is_err() {
                    windows::open_settings(app);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    let hotkey_failed = hotkey::set_hotkey(app.handle(), &hotkey).is_err();
    if hotkey_failed || !setup::is_set_up(&app.state::<Config>()) {
        windows::open_settings(app.handle());
    }
    Ok(())
}
