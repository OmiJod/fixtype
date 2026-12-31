use fixtype_selection::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

const APP: WindowId = WindowId(1);
const POPUP: WindowId = WindowId(2);
const OLD: &str = "what the user copied earlier";

/// Behaves like a small Windows: Ctrl+C puts the next scripted selection on
/// the clipboard, and every action is logged in order.
struct FakeDesktop {
    front: Cell<WindowId>,
    app_kind: WindowKind,
    can_activate: bool,
    keys_released: bool,
    whole_line: bool,
    /// What each Ctrl+C copies. `None` means nothing was selected.
    selections: RefCell<VecDeque<Option<String>>>,
    clipboard: RefCell<Option<String>>,
    seq: Cell<u32>,
    user_copies_after_paste: Option<String>,
    front_after_write: Option<WindowId>,
    front_after_key_wait: Option<WindowId>,
    stuck_after_paste: bool,
    /// How long the app takes to read the clipboard after Ctrl+V.
    paste_delay: Duration,
    paste_due: Cell<Option<Duration>>,
    clock: Cell<Duration>,
    pasted: RefCell<Vec<String>>,
    log: RefCell<Vec<&'static str>>,
}

impl FakeDesktop {
    fn selecting(selections: &[Option<&str>]) -> Self {
        Self {
            front: Cell::new(APP),
            app_kind: WindowKind::Normal,
            can_activate: true,
            keys_released: true,
            whole_line: false,
            selections: RefCell::new(selections.iter().map(|s| s.map(String::from)).collect()),
            clipboard: RefCell::new(Some(OLD.into())),
            seq: Cell::new(1),
            user_copies_after_paste: None,
            front_after_write: None,
            front_after_key_wait: None,
            stuck_after_paste: false,
            paste_delay: Duration::ZERO,
            paste_due: Cell::new(None),
            clock: Cell::new(Duration::ZERO),
            pasted: RefCell::new(vec![]),
            log: RefCell::new(vec![]),
        }
    }
    fn note(&self, what: &'static str) {
        self.log.borrow_mut().push(what);
    }
    fn did(&self, what: &str) -> bool {
        self.log.borrow().contains(&what)
    }
    fn set_clipboard(&self, text: Option<String>) {
        *self.clipboard.borrow_mut() = text;
        self.seq.set(self.seq.get() + 1);
    }
    fn read_paste_if_due(&self) {
        if self
            .paste_due
            .get()
            .is_some_and(|due| self.clock.get() >= due)
        {
            self.paste_due.set(None);
            self.pasted.borrow_mut().push(self.clipboard());
        }
    }
    fn clipboard(&self) -> String {
        self.clipboard.borrow().clone().unwrap_or_default()
    }
}

impl Desktop for FakeDesktop {
    type Saved = Option<String>;
    fn foreground(&self) -> Option<WindowId> {
        Some(self.front.get())
    }
    fn kind(&self, w: WindowId) -> WindowKind {
        if w == POPUP {
            WindowKind::Own
        } else {
            self.app_kind
        }
    }
    fn activate(&self, w: WindowId) -> bool {
        self.note("activate");
        if self.can_activate {
            self.front.set(w);
        }
        self.can_activate
    }
    fn wait_keys_released(&self, _: Duration) -> bool {
        self.note("wait_keys");
        if let Some(w) = self.front_after_key_wait {
            self.front.set(w);
        }
        self.keys_released
    }
    fn wait_responding(&self, _: WindowId, _: Duration) -> bool {
        !(self.stuck_after_paste && self.did("paste"))
    }
    fn clipboard_seq(&self) -> u32 {
        self.seq.get()
    }
    fn save_clipboard(&self) -> Result<Self::Saved, ClipboardBusy> {
        self.note("save");
        Ok(self.clipboard.borrow().clone())
    }
    fn restore_clipboard(&self, saved: Self::Saved) {
        self.note("restore");
        self.set_clipboard(saved);
    }
    fn read_text(&self) -> Option<String> {
        self.clipboard.borrow().clone()
    }
    fn copied_without_selection(&self) -> bool {
        self.whole_line
    }
    fn write_text(&self, text: &str) -> Result<(), ClipboardBusy> {
        self.note("write");
        self.set_clipboard(Some(text.into()));
        if let Some(w) = self.front_after_write {
            self.front.set(w);
        }
        Ok(())
    }
    fn send_copy(&self) {
        self.note("copy");
        if let Some(text) = self.selections.borrow_mut().pop_front().flatten() {
            self.set_clipboard(Some(text));
        }
    }
    fn send_paste(&self) {
        self.note("paste");
        self.paste_due
            .set(Some(self.clock.get() + self.paste_delay));
        self.read_paste_if_due();
        if let Some(text) = &self.user_copies_after_paste {
            self.set_clipboard(Some(text.clone()));
        }
    }
    fn sleep(&self, d: Duration) {
        self.clock.set(self.clock.get() + d);
        self.read_paste_if_due();
    }
}

fn original(text: &str) -> Captured {
    Captured {
        window: APP,
        text: text.into(),
    }
}

fn assert_left_on_clipboard(d: &FakeDesktop, result: Result<ReplaceOutcome, ClipboardBusy>) {
    assert_eq!(result, Ok(ReplaceOutcome::LeftOnClipboard));
    assert!(!d.did("paste"), "must not paste");
    assert_eq!(d.clipboard(), "Hello");
}

#[test]
fn captures_and_restores_clipboard() {
    let d = FakeDesktop::selecting(&[Some("helo")]);
    assert_eq!(capture(&d, None), Ok(original("helo")));
    assert_eq!(d.clipboard(), OLD);
}

#[test]
fn selection_equal_to_clipboard_is_captured() {
    let d = FakeDesktop::selecting(&[Some(OLD)]);
    assert_eq!(capture(&d, None), Ok(original(OLD)));
}

#[test]
fn no_clipboard_change_is_nothing_selected() {
    let d = FakeDesktop::selecting(&[None]);
    assert_eq!(capture(&d, None), Err(CaptureError::NothingSelected));
}

#[test]
fn whitespace_only_is_nothing_selected() {
    let d = FakeDesktop::selecting(&[Some(" \n")]);
    assert_eq!(capture(&d, None), Err(CaptureError::NothingSelected));
}

#[test]
fn whole_line_copy_is_nothing_selected() {
    let mut d = FakeDesktop::selecting(&[Some("let x = 1;\n")]);
    d.whole_line = true;
    assert_eq!(capture(&d, None), Err(CaptureError::NothingSelected));
}

#[test]
fn terminal_gets_no_ctrl_c() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.app_kind = WindowKind::Terminal;
    assert_eq!(capture(&d, None), Err(CaptureError::Terminal));
    assert!(!d.did("copy"));
}

#[test]
fn elevated_gets_no_ctrl_c() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.app_kind = WindowKind::Elevated;
    assert_eq!(capture(&d, None), Err(CaptureError::Elevated));
    assert!(!d.did("copy"));
}

#[test]
fn waits_for_keys_before_copy() {
    let d = FakeDesktop::selecting(&[Some("helo")]);
    capture(&d, None).unwrap();
    assert_eq!(*d.log.borrow(), ["wait_keys", "save", "copy", "restore"]);

    let mut held = FakeDesktop::selecting(&[Some("helo")]);
    held.keys_released = false;
    assert_eq!(capture(&held, None), Err(CaptureError::KeysHeld));
    assert!(!held.did("copy"));
}

#[test]
fn failed_capture_restores_clipboard() {
    let too_long = "a".repeat(5_001);
    for (text, whole_line) in [(too_long.as_str(), false), (" \n", false), ("line\n", true)] {
        let mut d = FakeDesktop::selecting(&[Some(text)]);
        d.whole_line = whole_line;
        capture(&d, None).unwrap_err();
        assert_eq!(d.clipboard(), OLD);
    }
}

#[test]
fn limit_is_5000_characters() {
    let d = FakeDesktop::selecting(&[Some(&"é".repeat(5_000))]);
    assert!(capture(&d, None).is_ok());
    let d = FakeDesktop::selecting(&[Some(&"é".repeat(5_001))]);
    assert_eq!(capture(&d, None), Err(CaptureError::TooLong));
}

#[test]
fn own_popup_in_front_uses_window_behind() {
    let d = FakeDesktop::selecting(&[Some("helo")]);
    d.front.set(POPUP);
    assert_eq!(capture(&d, Some(APP)), Ok(original("helo")));
    assert_eq!(d.front.get(), APP);

    let d = FakeDesktop::selecting(&[Some("popup text")]);
    d.front.set(POPUP);
    assert_eq!(capture(&d, None), Err(CaptureError::NothingSelected));
    assert!(!d.did("copy"));
}

#[test]
fn replace_pastes_then_restores() {
    let d = FakeDesktop::selecting(&[Some("helo")]);
    let result = replace(&d, &original("helo"), "Hello", || d.note("activated"));
    assert_eq!(result, Ok(ReplaceOutcome::Replaced));
    assert_eq!(*d.pasted.borrow(), ["Hello"]);
    assert_eq!(d.clipboard(), OLD);
    assert_eq!(
        *d.log.borrow(),
        [
            "wait_keys",
            "save",
            "activate",
            "activated",
            "copy",
            "write",
            "paste",
            "restore"
        ]
    );
}

#[test]
fn replace_waits_for_keys_before_activating() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.keys_released = false;
    let result = replace(&d, &original("helo"), "Hello", || {});
    assert_left_on_clipboard(&d, result);
    assert!(!d.did("activate"));
}

#[test]
fn window_not_in_front_does_not_paste() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.can_activate = false;
    let result = replace(&d, &original("helo"), "Hello", || {});
    assert_left_on_clipboard(&d, result);
}

#[test]
fn window_changing_at_the_last_moment_does_not_paste() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.front_after_write = Some(WindowId(9));
    let result = replace(&d, &original("helo"), "Hello", || {});
    assert_left_on_clipboard(&d, result);
}

#[test]
fn different_selection_does_not_paste() {
    let d = FakeDesktop::selecting(&[Some("text in another channel")]);
    let result = replace(&d, &original("helo"), "Hello", || {});
    assert_left_on_clipboard(&d, result);
}

#[test]
fn lost_selection_does_not_paste() {
    let d = FakeDesktop::selecting(&[None]);
    // The old clipboard happens to hold the original text. It still isn't a selection.
    *d.clipboard.borrow_mut() = Some("helo".into());
    let result = replace(&d, &original("helo"), "Hello", || {});
    assert_left_on_clipboard(&d, result);
}

#[test]
fn crlf_and_lf_count_as_the_same_text() {
    let d = FakeDesktop::selecting(&[Some("a\r\nb"), Some("a\r\nb")]);
    let captured = capture(&d, None).unwrap();
    assert_eq!(captured.text, "a\nb");
    assert_eq!(
        replace(&d, &captured, "A\nB", || {}),
        Ok(ReplaceOutcome::Replaced)
    );
    assert_eq!(*d.pasted.borrow(), ["A\r\nB"]);
}

#[test]
fn keeps_outer_whitespace() {
    let d = FakeDesktop::selecting(&[Some("helo ")]);
    replace(&d, &original("helo "), "Hello", || {}).unwrap();
    assert_eq!(*d.pasted.borrow(), ["Hello "]);
}

#[test]
fn newer_clipboard_content_is_kept() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.user_copies_after_paste = Some("just copied".into());
    replace(&d, &original("helo"), "Hello", || {}).unwrap();
    assert!(!d.did("restore"));
    assert_eq!(d.clipboard(), "just copied");
}

#[test]
fn slow_app_still_gets_the_new_text() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.paste_delay = Duration::from_millis(900);
    replace(&d, &original("helo"), "Hello", || {}).unwrap();
    assert_eq!(*d.pasted.borrow(), ["Hello"]);
    assert_eq!(d.clipboard(), OLD);
}

#[test]
fn stuck_app_never_gets_the_old_clipboard() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.stuck_after_paste = true;
    replace(&d, &original("helo"), "Hello", || {}).unwrap();
    assert!(!d.did("restore"), "it may still read the clipboard later");
    assert_eq!(d.clipboard(), "Hello");
}

#[test]
fn window_changing_while_waiting_for_keys_gets_no_ctrl_c() {
    let mut d = FakeDesktop::selecting(&[Some("helo")]);
    d.front_after_key_wait = Some(WindowId(9));
    assert_eq!(capture(&d, None), Err(CaptureError::NothingSelected));
    assert!(!d.did("copy"));
}
