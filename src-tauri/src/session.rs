//! What the popup is working on. Every hotkey press starts a new session, and
//! anything still running for an older one is cancelled and ignored.

use fixtype_ai::{Rewrite, Style};
use fixtype_selection::{CaptureError, Captured, WindowId};
use std::sync::{Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Sessions(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    id: u64,
    captured: Option<Captured>,
    error: Option<CaptureError>,
    /// The app the last hotkey press was meant for. Kept when a new session starts.
    last_window: Option<WindowId>,
    request: CancellationToken,
    results: Vec<Rewrite>,
    replacing: bool,
}

impl Inner {
    fn clear(&mut self) {
        self.request.cancel();
        self.captured = None;
        self.error = None;
        self.results.clear();
        self.replacing = false;
    }
}

impl Sessions {
    pub fn begin(&self) -> u64 {
        let mut s = self.0.lock().unwrap();
        s.clear();
        s.id += 1;
        s.id
    }

    /// `window` is the app the hotkey was meant for, even if capturing failed.
    pub fn captured(
        &self,
        id: u64,
        window: Option<WindowId>,
        result: Result<Captured, CaptureError>,
    ) {
        let Some(mut s) = self.current(id) else {
            return;
        };
        s.last_window = window.or(s.last_window);
        match result {
            Ok(captured) => s.captured = Some(captured),
            Err(error) => s.error = Some(error),
        }
    }

    pub fn state(&self) -> (u64, Option<CaptureError>) {
        let s = self.0.lock().unwrap();
        (s.id, s.error)
    }

    pub fn last_window(&self) -> Option<WindowId> {
        self.0.lock().unwrap().last_window
    }

    /// Returns the text to rewrite. Cancels any earlier request.
    pub fn start_request(&self, id: u64) -> Option<(String, CancellationToken)> {
        let mut s = self.current(id)?;
        let text = s.captured.as_ref()?.text.clone();
        s.request.cancel();
        s.results.clear();
        s.request = CancellationToken::new();
        Some((text, s.request.clone()))
    }

    /// False if the results came too late to be used.
    pub fn store(&self, id: u64, request: &CancellationToken, results: Vec<Rewrite>) -> bool {
        // A newer request cancels this one while holding the same lock.
        let Some(mut s) = self.current(id).filter(|_| !request.is_cancelled()) else {
            return false;
        };
        s.results = results;
        true
    }

    pub fn result(&self, id: u64, style: Style) -> Option<String> {
        self.current(id)?
            .results
            .iter()
            .find(|r| r.style == style)
            .map(|r| r.text.clone())
    }

    /// Only one replace runs at a time: a held Enter repeats the click.
    pub fn start_replace(&self, id: u64, style: Style) -> Option<(Captured, String)> {
        let mut s = self.current(id).filter(|s| !s.replacing)?;
        let text = s.results.iter().find(|r| r.style == style)?.text.clone();
        let captured = s.captured.clone()?;
        s.replacing = true;
        Some((captured, text))
    }

    pub fn replace_failed(&self, id: u64) {
        if let Some(mut s) = self.current(id) {
            s.replacing = false;
        }
    }

    pub fn close(&self, id: u64) {
        if let Some(mut s) = self.current(id) {
            s.clear();
        }
    }

    fn current(&self, id: u64) -> Option<MutexGuard<'_, Inner>> {
        Some(self.0.lock().unwrap()).filter(|s| s.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn captured(text: &str) -> Captured {
        Captured {
            window: WindowId(7),
            text: text.into(),
        }
    }

    fn hello() -> Vec<Rewrite> {
        vec![Rewrite {
            style: Style::Casual,
            text: "Hello".into(),
        }]
    }

    fn ready(sessions: &Sessions) -> u64 {
        let id = sessions.begin();
        sessions.captured(id, Some(WindowId(7)), Ok(captured("helo")));
        id
    }

    #[test]
    fn replaces_with_the_stored_result() {
        let s = Sessions::default();
        let id = ready(&s);
        let (text, request) = s.start_request(id).unwrap();
        assert_eq!(text, "helo");
        assert!(s.store(id, &request, hello()));
        assert_eq!(s.result(id, Style::Casual).as_deref(), Some("Hello"));
        assert_eq!(
            s.start_replace(id, Style::Polite),
            None,
            "there is no polite result"
        );
        assert_eq!(
            s.start_replace(id, Style::Casual),
            Some((captured("helo"), "Hello".into()))
        );
    }

    #[test]
    fn old_session_cannot_replace() {
        let s = Sessions::default();
        let old = ready(&s);
        let (_, request) = s.start_request(old).unwrap();
        assert!(s.store(old, &request, hello()));
        let new = ready(&s);
        assert_ne!(old, new);
        assert!(request.is_cancelled());
        assert_eq!(s.start_replace(old, Style::Casual), None);
        assert_eq!(s.start_replace(new, Style::Casual), None);
        assert!(!s.store(old, &request, hello()), "a late reply is ignored");
        assert_eq!(s.result(new, Style::Casual), None);
    }

    #[test]
    fn late_capture_of_an_old_session_is_ignored() {
        let s = Sessions::default();
        let old = s.begin();
        let new = s.begin();
        s.captured(old, Some(WindowId(7)), Ok(captured("old")));
        assert!(s.start_request(new).is_none());
    }

    #[test]
    fn closing_cancels_the_request() {
        let s = Sessions::default();
        let id = ready(&s);
        let (_, request) = s.start_request(id).unwrap();
        s.close(id);
        assert!(request.is_cancelled());
        assert!(!s.store(id, &request, hello()));
        assert!(s.start_request(id).is_none());
    }

    #[test]
    fn closing_an_old_session_leaves_the_new_one() {
        let s = Sessions::default();
        let old = ready(&s);
        let new = ready(&s);
        s.close(old);
        assert!(s.start_request(new).is_some());
    }

    #[test]
    fn a_second_choice_cancels_the_first() {
        let s = Sessions::default();
        let id = ready(&s);
        let (_, first) = s.start_request(id).unwrap();
        let (_, second) = s.start_request(id).unwrap();
        assert!(first.is_cancelled() && !second.is_cancelled());
        assert!(!s.store(id, &first, hello()));
        assert!(s.store(id, &second, hello()));
    }

    #[test]
    fn replace_runs_once_unless_it_failed() {
        let s = Sessions::default();
        let id = ready(&s);
        let (_, request) = s.start_request(id).unwrap();
        s.store(id, &request, hello());
        assert!(s.start_replace(id, Style::Casual).is_some());
        assert!(s.start_replace(id, Style::Casual).is_none());
        s.replace_failed(id);
        assert!(s.start_replace(id, Style::Casual).is_some());
    }

    #[test]
    fn remembers_error_and_last_window() {
        let s = Sessions::default();
        ready(&s);
        let id = s.begin();
        assert_eq!(s.last_window(), Some(WindowId(7)));
        s.captured(id, Some(WindowId(8)), Err(CaptureError::NothingSelected));
        assert_eq!(s.state(), (id, Some(CaptureError::NothingSelected)));
        assert_eq!(
            s.last_window(),
            Some(WindowId(8)),
            "the failed attempt was in another app"
        );
    }
}
