//! Reads the selected text from the app in front, and swaps in new text.
//!
//! The rules live here and are tested against a fake desktop. The Windows
//! calls sit behind the [`Desktop`] trait.

#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::WinDesktop;

use std::time::Duration;

pub const MAX_CHARS: usize = 5_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowId(pub isize);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowKind {
    Normal,
    Terminal,
    Elevated,
    /// One of FixType's own windows.
    Own,
}

/// Selected text and where it came from. Line breaks are always `\n`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Captured {
    pub window: WindowId,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureError {
    NothingSelected,
    TooLong,
    Terminal,
    Elevated,
    ClipboardBusy,
    KeysHeld,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplaceOutcome {
    Replaced,
    /// It wasn't safe to paste, so the new text is waiting on the clipboard.
    LeftOnClipboard,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClipboardBusy;

pub trait Desktop {
    type Saved;
    fn foreground(&self) -> Option<WindowId>;
    fn kind(&self, w: WindowId) -> WindowKind;
    /// True only if `w` is in front afterwards.
    fn activate(&self, w: WindowId) -> bool;
    fn wait_keys_released(&self, max: Duration) -> bool;
    /// Waits for the app to handle its messages. False if it is stuck.
    fn wait_responding(&self, w: WindowId, max: Duration) -> bool;
    fn clipboard_seq(&self) -> u32;
    fn save_clipboard(&self) -> Result<Self::Saved, ClipboardBusy>;
    fn restore_clipboard(&self, saved: Self::Saved);
    fn read_text(&self) -> Option<String>;
    /// True if an editor copied a whole line because nothing was selected.
    fn copied_without_selection(&self) -> bool;
    fn write_text(&self, text: &str) -> Result<(), ClipboardBusy>;
    fn send_copy(&self);
    fn send_paste(&self);
    fn sleep(&self, d: Duration);
}

const KEY_RELEASE: Duration = Duration::from_secs(2);
const COPY_POLL: Duration = Duration::from_millis(10);
const COPY_POLLS: u32 = 50;
/// Time for the app to read the clipboard after Ctrl+V. Restoring too early
/// would paste the user's old clipboard instead of the new text.
const PASTE_SETTLE: Duration = Duration::from_millis(1500);
const COPY_STUCK: Duration = Duration::from_secs(2);
const PASTE_STUCK: Duration = Duration::from_secs(10);

/// Reads the selection from the app in front, leaving the clipboard as it was.
///
/// `behind_popup` is the app to use when FixType's own popup is in front.
pub fn capture<D: Desktop>(
    d: &D,
    behind_popup: Option<WindowId>,
) -> Result<Captured, CaptureError> {
    let front = d.foreground().ok_or(CaptureError::NothingSelected)?;
    let popup_in_front = d.kind(front) == WindowKind::Own;
    let window = if popup_in_front {
        behind_popup.ok_or(CaptureError::NothingSelected)?
    } else {
        front
    };
    // Ctrl+C can stop a running program in a terminal, so refuse before sending it.
    match d.kind(window) {
        WindowKind::Normal => {}
        WindowKind::Terminal => return Err(CaptureError::Terminal),
        WindowKind::Elevated => return Err(CaptureError::Elevated),
        WindowKind::Own => return Err(CaptureError::NothingSelected),
    }
    if !d.wait_keys_released(KEY_RELEASE) {
        return Err(CaptureError::KeysHeld);
    }
    if popup_in_front && !d.activate(window) {
        return Err(CaptureError::NothingSelected);
    }
    // The user may have clicked into another app, even a terminal, while we waited.
    if d.foreground() != Some(window) {
        return Err(CaptureError::NothingSelected);
    }

    let saved = d
        .save_clipboard()
        .map_err(|_| CaptureError::ClipboardBusy)?;
    let seq = d.clipboard_seq();
    let text = copy_selection(d, window);
    if d.clipboard_seq() != seq {
        d.restore_clipboard(saved);
    }

    let text = text.ok_or(CaptureError::NothingSelected)?;
    if text.chars().count() > MAX_CHARS {
        return Err(CaptureError::TooLong);
    }
    Ok(Captured { window, text })
}

/// Swaps the selection for `new_text`, but only if the same text is still
/// selected in the same window. Otherwise the new text is left on the clipboard.
///
/// `on_activated` runs once the app is back in front. Hide the popup there:
/// Windows only lets the front app hand over focus, so hiding it earlier can fail.
pub fn replace<D: Desktop>(
    d: &D,
    original: &Captured,
    new_text: &str,
    on_activated: impl FnOnce(),
) -> Result<ReplaceOutcome, ClipboardBusy> {
    let output = to_clipboard_text(&original.text, new_text);
    // An Enter still held from pressing Replace could otherwise reach the app
    // and send the message.
    if !d.wait_keys_released(KEY_RELEASE) {
        d.write_text(&output)?;
        return Ok(ReplaceOutcome::LeftOnClipboard);
    }

    let saved = d.save_clipboard()?;
    let mut safe = d.activate(original.window);
    if safe {
        on_activated();
        safe = copy_selection(d, original.window).as_deref() == Some(original.text.as_str());
    }
    if let Err(busy) = d.write_text(&output) {
        d.restore_clipboard(saved);
        return Err(busy);
    }
    if !safe || d.foreground() != Some(original.window) {
        return Ok(ReplaceOutcome::LeftOnClipboard);
    }

    let ours = d.clipboard_seq();
    d.send_paste();
    let responding = d.wait_responding(original.window, PASTE_STUCK);
    d.sleep(PASTE_SETTLE);
    // A stuck app may still read the clipboard later, so leave the new text there.
    if responding && d.clipboard_seq() == ours {
        d.restore_clipboard(saved);
    }
    Ok(ReplaceOutcome::Replaced)
}

/// Sends Ctrl+C and returns what was selected, or `None` if nothing was.
fn copy_selection<D: Desktop>(d: &D, window: WindowId) -> Option<String> {
    let before = d.clipboard_seq();
    d.send_copy();
    // Gives a busy app time, so its copy doesn't land after we stop looking.
    d.wait_responding(window, COPY_STUCK);
    // Compare the sequence number, not the text: the selection may already be
    // on the clipboard.
    for _ in 0..COPY_POLLS {
        if d.clipboard_seq() != before {
            break;
        }
        d.sleep(COPY_POLL);
    }
    if d.clipboard_seq() == before || d.copied_without_selection() {
        return None;
    }
    let text = normalize(&d.read_text()?);
    (!text.trim().is_empty()).then_some(text)
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Keeps the original's outer spaces and line breaks, and uses Windows line breaks.
fn to_clipboard_text(original: &str, new_text: &str) -> String {
    let start = &original[..original.len() - original.trim_start().len()];
    let end = &original[original.trim_end().len()..];
    format!("{start}{}{end}", normalize(new_text).trim()).replace('\n', "\r\n")
}
