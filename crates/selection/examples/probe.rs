//! Hand-test tool. Select text in any app and press Ctrl+Alt+R. Three seconds
//! later the text gets [square brackets] around it. It prints only counts and
//! outcomes, never the text.

use fixtype_selection::{Desktop, WinDesktop, capture, replace};
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

fn main() {
    let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    if unsafe { RegisterHotKey(None, 1, modifiers, u32::from(b'R')) }.is_err() {
        println!("Ctrl+Alt+R is already used by another program");
        return;
    }
    println!("Ready. Select text in any app and press Ctrl+Alt+R.");
    let mut message = MSG::default();
    let mut round = 0;
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        if message.message != WM_HOTKEY {
            continue;
        }
        round += 1;
        let d = WinDesktop::new();
        match capture(&d, None) {
            Err(error) => println!("{round}: capture failed: {error:?}"),
            Ok(captured) => {
                let text = &captured.text;
                println!(
                    "{round}: captured {} characters, {} lines, has @: {}, has <@: {}",
                    text.chars().count(),
                    text.lines().count(),
                    text.contains('@'),
                    text.contains("<@"),
                );
                d.sleep(Duration::from_secs(3));
                let outcome = replace(&d, &captured, &format!("[{text}]"), || {});
                println!("{round}: {outcome:?}");
            }
        }
    }
}
