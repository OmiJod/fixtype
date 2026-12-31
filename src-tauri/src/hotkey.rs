//! The one global hotkey.
//!
//! Call these from the main thread: the plugin does its work there, so waiting
//! for it from another thread while holding the lock could hang.

use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

#[derive(Default)]
pub struct ActiveHotkey(Mutex<Active>);

#[derive(Default)]
struct Active {
    current: Option<Shortcut>,
    paused: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HotkeyError {
    /// Another program already uses it.
    Taken,
    /// It isn't a usable hotkey.
    Invalid,
}

pub fn parse_hotkey(text: &str) -> Result<Shortcut, HotkeyError> {
    let hotkey: Shortcut = text.parse().map_err(|_| HotkeyError::Invalid)?;
    // With only Shift, or nothing, the hotkey would block normal typing.
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    // FixType itself sends these two to copy and paste.
    let copy_or_paste =
        hotkey.mods == Modifiers::CONTROL && matches!(hotkey.key, Code::KeyC | Code::KeyV);
    if !hotkey.mods.intersects(strong) || copy_or_paste {
        return Err(HotkeyError::Invalid);
    }
    Ok(hotkey)
}

/// Switches to a new hotkey. If that fails, the old one keeps working.
pub fn set_hotkey(app: &AppHandle, text: &str) -> Result<(), HotkeyError> {
    let new = parse_hotkey(text)?;
    let state = app.state::<ActiveHotkey>();
    let mut active = state.0.lock().unwrap();
    let hotkeys = app.global_shortcut();
    if !hotkeys.is_registered(new) {
        // Even while paused, this finds out whether another program has it.
        hotkeys.register(new).map_err(|_| HotkeyError::Taken)?;
    }
    if let Some(old) = active.current.replace(new).filter(|old| *old != new) {
        let _ = hotkeys.unregister(old);
    }
    if active.paused {
        let _ = hotkeys.unregister(new);
    }
    Ok(())
}

/// False if another program has the hotkey.
pub fn works(app: &AppHandle) -> bool {
    let state = app.state::<ActiveHotkey>();
    let active = state.0.lock().unwrap();
    let registered = |hotkey| app.global_shortcut().is_registered(hotkey);
    active
        .current
        .is_some_and(|hotkey| active.paused || registered(hotkey))
}

pub fn set_paused(app: &AppHandle, paused: bool) -> Result<(), HotkeyError> {
    let state = app.state::<ActiveHotkey>();
    let mut active = state.0.lock().unwrap();
    active.paused = paused;
    let Some(hotkey) = active.current else {
        return Ok(());
    };
    let hotkeys = app.global_shortcut();
    if paused {
        let _ = hotkeys.unregister(hotkey);
    } else if !hotkeys.is_registered(hotkey) {
        hotkeys.register(hotkey).map_err(|_| HotkeyError::Taken)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_hotkeys() {
        for text in ["Ctrl+Alt+R", "Ctrl+Shift+Space", "Alt+F9", "Super+J"] {
            assert!(parse_hotkey(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn refuses_hotkeys_that_would_break_typing_or_copying() {
        for text in [
            "R",
            "Shift+R",
            "Ctrl+C",
            "ctrl+v",
            "Ctrl",
            "Ctrl+Alt",
            "",
            "Ctrl+Banana",
        ] {
            assert_eq!(parse_hotkey(text), Err(HotkeyError::Invalid), "{text}");
        }
    }
}
