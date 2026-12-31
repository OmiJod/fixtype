use crate::clipboard::{Clipboard, Saved, format_id};
use crate::{ClipboardBusy, Desktop, WindowId, WindowKind};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, SMTO_NORMAL, SendMessageTimeoutW,
    SetForegroundWindow, WM_NULL,
};
use windows::core::PWSTR;

const CF_UNICODETEXT: u32 = 13;
const POLL: Duration = Duration::from_millis(10);
const RESTORE_WAIT: Duration = Duration::from_secs(5);
const ACTIVATE_WAIT: Duration = Duration::from_millis(300);

const TERMINAL_CLASSES: [&str; 2] = ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"];
const TERMINAL_PROGRAMS: [&str; 7] = [
    "mintty.exe",
    "putty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "kitty.exe",
    "hyper.exe",
    "tabby.exe",
];

/// The real desktop. Calls block, so keep them off the UI thread.
#[derive(Default)]
pub struct WinDesktop;

impl WinDesktop {
    pub fn new() -> Self {
        Self
    }
}

impl Desktop for WinDesktop {
    type Saved = Saved;

    fn foreground(&self) -> Option<WindowId> {
        let window = unsafe { GetForegroundWindow() };
        (!window.is_invalid()).then_some(WindowId(window.0 as isize))
    }

    fn kind(&self, w: WindowId) -> WindowKind {
        let mut process_id = 0;
        unsafe { GetWindowThreadProcessId(hwnd(w), Some(&mut process_id)) };
        if process_id == unsafe { GetCurrentProcessId() } {
            return WindowKind::Own;
        }
        if TERMINAL_CLASSES.contains(&class_name(w).as_str()) {
            return WindowKind::Terminal;
        }
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }
            .ok()
            .map(Handle);
        let program = process.as_ref().map(program_name).unwrap_or_default();
        if TERMINAL_PROGRAMS.contains(&program.as_str()) {
            return WindowKind::Terminal;
        }
        // Windows blocks our keystrokes to elevated apps unless we are elevated too.
        // If we aren't even allowed to look, treat the app as elevated.
        let elevated = process.is_none_or(|p| is_elevated(p.0).unwrap_or(true));
        let we_are_elevated = is_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false);
        if elevated && !we_are_elevated {
            return WindowKind::Elevated;
        }
        WindowKind::Normal
    }

    fn activate(&self, w: WindowId) -> bool {
        let _ = unsafe { SetForegroundWindow(hwnd(w)) };
        wait_until(ACTIVATE_WAIT, || self.foreground() == Some(w))
    }

    fn wait_keys_released(&self, max: Duration) -> bool {
        // 1 to 7 are mouse buttons and reserved codes.
        wait_until(max, || {
            (8..=254).all(|key| unsafe { GetAsyncKeyState(key) } >= 0)
        })
    }

    fn wait_responding(&self, w: WindowId, max: Duration) -> bool {
        // An empty message only returns once the app is handling messages again.
        let (none, wait) = ((WPARAM(0), LPARAM(0)), max.as_millis() as u32);
        let answered = unsafe {
            SendMessageTimeoutW(hwnd(w), WM_NULL, none.0, none.1, SMTO_NORMAL, wait, None)
        };
        answered.0 != 0
    }

    fn clipboard_seq(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn save_clipboard(&self) -> Result<Saved, ClipboardBusy> {
        Ok(Clipboard::open()?.save())
    }

    fn restore_clipboard(&self, saved: Saved) {
        // Losing the user's clipboard is worse than waiting for it.
        if let Ok(clipboard) = Clipboard::open_within(RESTORE_WAIT) {
            let _ = clipboard.set(saved.items());
        }
    }

    fn read_text(&self) -> Option<String> {
        let units = utf16(&Clipboard::open().ok()?.get(CF_UNICODETEXT)?);
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        Some(String::from_utf16_lossy(&units[..end]))
    }

    fn copied_without_selection(&self) -> bool {
        // VS Code marks a whole-line copy in Chromium's custom clipboard data.
        let mark: Vec<u16> = "\"isFromEmptySelection\":true".encode_utf16().collect();
        Clipboard::open()
            .ok()
            .and_then(|c| c.get(format_id("Chromium Web Custom MIME Data Format")))
            .is_some_and(|data| utf16(&data).windows(mark.len()).any(|part| part == mark))
    }

    fn write_text(&self, text: &str) -> Result<(), ClipboardBusy> {
        let bytes = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        Clipboard::open()?.set(&[(CF_UNICODETEXT, bytes)])
    }

    fn send_copy(&self) {
        send_ctrl(VK_C);
    }

    fn send_paste(&self) {
        send_ctrl(VK_V);
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn hwnd(w: WindowId) -> HWND {
    HWND(w.0 as *mut c_void)
}

fn wait_until(max: Duration, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() >= max {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

fn utf16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect()
}

fn class_name(w: WindowId) -> String {
    let mut name = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd(w), &mut name) };
    String::from_utf16_lossy(&name[..len as usize])
}

/// The program's file name in lower case, such as `discord.exe`.
fn program_name(process: &Handle) -> String {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let found = unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
    };
    if found.is_err() {
        return String::new();
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    path.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

/// `None` if Windows won't let us check.
fn is_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Handle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let out = Some((&raw mut elevation).cast::<c_void>());
        GetTokenInformation(token.0, TokenElevation, out, size, &mut 0).ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}

fn send_ctrl(key: VIRTUAL_KEY) {
    let event = |key, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let down = KEYBD_EVENT_FLAGS(0);
    let keys = [
        event(VK_CONTROL, down),
        event(key, down),
        event(key, KEYEVENTF_KEYUP),
        event(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}
