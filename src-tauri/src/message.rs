//! What the user reads when something goes wrong.

use crate::settings::ProviderKind;
use fixtype_ai::AiError;
use fixtype_selection::CaptureError;
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiAction {
    Retry,
    Settings,
    None,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct UiError {
    pub message: String,
    pub action: UiAction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Capture(CaptureError),
    Ai(AiError, ProviderKind),
    BadAddress,
    ClipboardBusy,
    OldPopup,
    HotkeyTaken,
    HotkeyInvalid,
    NotTested,
    SaveFailed,
}

impl From<Problem> for UiError {
    fn from(problem: Problem) -> Self {
        use UiAction::{None, Retry, Settings};
        let (message, action) = match problem {
            Problem::Capture(CaptureError::NothingSelected) => ("Select some text first", None),
            Problem::Capture(CaptureError::TooLong) => (
                "That's too long. FixType handles up to 5,000 characters.",
                None,
            ),
            Problem::Capture(CaptureError::Terminal) => ("FixType doesn't work in terminals", None),
            Problem::Capture(CaptureError::Elevated) => {
                ("FixType can't work in apps running as administrator", None)
            }
            Problem::Capture(CaptureError::ClipboardBusy) | Problem::ClipboardBusy => {
                ("Another program is using the clipboard. Try again.", None)
            }
            Problem::Capture(CaptureError::KeysHeld) => {
                ("Let go of the hotkey, then try again", None)
            }
            Problem::Ai(AiError::BadKey, _) => ("Your API key didn't work", Settings),
            Problem::Ai(AiError::LimitReached, ProviderKind::Gemini) => (
                "You've hit Google's free limit. Try again later or change model.",
                Settings,
            ),
            Problem::Ai(AiError::LimitReached, ProviderKind::Other) => (
                "You've hit your AI provider's limit. Try again later.",
                Retry,
            ),
            Problem::Ai(AiError::Offline, _) => (
                "Couldn't reach the AI. Check your internet connection.",
                Retry,
            ),
            Problem::Ai(AiError::TimedOut, _) => ("The AI took too long to answer", Retry),
            Problem::Ai(AiError::Busy, _) => ("The AI is busy right now", Retry),
            Problem::Ai(AiError::ModelMissing, _) => (
                "That AI model isn't available. Choose another in Settings.",
                Settings,
            ),
            Problem::Ai(AiError::Unusable, _) => ("The AI couldn't rewrite this", Retry),
            Problem::BadAddress => (
                "Use an https address. http only works for this PC.",
                Settings,
            ),
            Problem::OldPopup => ("This popup is out of date. Press the hotkey again.", None),
            Problem::HotkeyTaken => (
                "Another program already uses this hotkey. Choose a different one.",
                None,
            ),
            Problem::HotkeyInvalid => (
                "Use Ctrl or Alt with another key, such as Ctrl+Alt+R.",
                None,
            ),
            Problem::NotTested => ("Test the connection first, then save.", None),
            Problem::SaveFailed => ("Couldn't save your settings. Try again.", None),
        };
        Self {
            message: message.into(),
            action,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderKind::{Gemini, Other};

    #[test]
    fn error_messages() {
        use UiAction::{None, Retry, Settings};
        let busy = "Another program is using the clipboard. Try again.";
        for (problem, message, action) in [
            (
                Problem::Capture(CaptureError::NothingSelected),
                "Select some text first",
                None,
            ),
            (
                Problem::Capture(CaptureError::TooLong),
                "That's too long. FixType handles up to 5,000 characters.",
                None,
            ),
            (
                Problem::Capture(CaptureError::Terminal),
                "FixType doesn't work in terminals",
                None,
            ),
            (
                Problem::Capture(CaptureError::Elevated),
                "FixType can't work in apps running as administrator",
                None,
            ),
            (Problem::Capture(CaptureError::ClipboardBusy), busy, None),
            (Problem::ClipboardBusy, busy, None),
            (
                Problem::Capture(CaptureError::KeysHeld),
                "Let go of the hotkey, then try again",
                None,
            ),
            (
                Problem::Ai(AiError::BadKey, Gemini),
                "Your API key didn't work",
                Settings,
            ),
            (
                Problem::Ai(AiError::LimitReached, Gemini),
                "You've hit Google's free limit. Try again later or change model.",
                Settings,
            ),
            (
                Problem::Ai(AiError::LimitReached, Other),
                "You've hit your AI provider's limit. Try again later.",
                Retry,
            ),
            (
                Problem::Ai(AiError::Offline, Gemini),
                "Couldn't reach the AI. Check your internet connection.",
                Retry,
            ),
            (
                Problem::Ai(AiError::TimedOut, Gemini),
                "The AI took too long to answer",
                Retry,
            ),
            (
                Problem::Ai(AiError::Busy, Gemini),
                "The AI is busy right now",
                Retry,
            ),
            (
                Problem::Ai(AiError::ModelMissing, Gemini),
                "That AI model isn't available. Choose another in Settings.",
                Settings,
            ),
            (
                Problem::Ai(AiError::Unusable, Gemini),
                "The AI couldn't rewrite this",
                Retry,
            ),
            (
                Problem::BadAddress,
                "Use an https address. http only works for this PC.",
                Settings,
            ),
        ] {
            assert_eq!(
                UiError::from(problem),
                UiError {
                    message: message.into(),
                    action
                }
            );
        }
    }
}
