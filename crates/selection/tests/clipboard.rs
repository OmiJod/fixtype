//! These use the real clipboard and put it back afterwards. Run them with:
//! cargo test -p fixtype-selection --test clipboard -- --ignored --test-threads=1
#![cfg(windows)]

use fixtype_selection::clipboard::{Clipboard, Saved, format_id};
use fixtype_selection::{Desktop, WinDesktop};

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;

/// Puts the user's own clipboard back, even if the test fails.
struct KeepUsersClipboard(Option<Saved>);
impl KeepUsersClipboard {
    fn new() -> Self {
        Self(Some(WinDesktop::new().save_clipboard().unwrap()))
    }
}
impl Drop for KeepUsersClipboard {
    fn drop(&mut self) {
        WinDesktop::new().restore_clipboard(self.0.take().unwrap());
    }
}

/// A 1x1 bitmap: BITMAPINFOHEADER followed by one 32-bit pixel.
fn tiny_image() -> Vec<u8> {
    let mut b = vec![];
    for n in [40u32, 1, 1] {
        b.extend(n.to_le_bytes());
    }
    b.extend([1, 0, 32, 0]);
    b.extend([0; 24]);
    b.extend([10, 20, 30, 255]);
    b
}

/// A DROPFILES header followed by one path and a double terminator.
fn file_list() -> Vec<u8> {
    let mut b = vec![];
    for n in [20u32, 0, 0, 0, 1] {
        b.extend(n.to_le_bytes());
    }
    b.extend(
        "C:\\example.txt\0\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    b
}

#[test]
#[ignore = "uses the real clipboard"]
fn text_round_trips() {
    let _keep = KeepUsersClipboard::new();
    let d = WinDesktop::new();
    d.write_text("before 🙌 é").unwrap();
    let saved = d.save_clipboard().unwrap();
    let seq = d.clipboard_seq();
    d.write_text("x").unwrap();
    assert_ne!(d.clipboard_seq(), seq);
    assert_eq!(d.read_text().as_deref(), Some("x"));
    d.restore_clipboard(saved);
    assert_eq!(d.read_text().as_deref(), Some("before 🙌 é"));
}

#[test]
#[ignore = "uses the real clipboard"]
fn image_and_files_round_trip() {
    let _keep = KeepUsersClipboard::new();
    let d = WinDesktop::new();
    let items = [(CF_DIB, tiny_image()), (CF_HDROP, file_list())];
    Clipboard::open().unwrap().set(&items).unwrap();
    let saved = d.save_clipboard().unwrap();
    d.write_text("x").unwrap();
    d.restore_clipboard(saved);
    let clipboard = Clipboard::open().unwrap();
    for (format, bytes) in items {
        // Windows may round the size up, so compare the part we wrote.
        assert_eq!(clipboard.get(format).unwrap()[..bytes.len()], bytes);
    }
}

#[test]
#[ignore = "uses the real clipboard"]
fn one_bad_format_does_not_lose_the_rest() {
    let _keep = KeepUsersClipboard::new();
    let clipboard = Clipboard::open().unwrap();
    // Format 0 doesn't exist, so Windows refuses it.
    let _ = clipboard.set(&[(0, vec![1]), (CF_HDROP, file_list())]);
    assert!(clipboard.get(CF_HDROP).is_some());
}

#[test]
#[ignore = "uses the real clipboard"]
fn restore_waits_for_a_busy_clipboard() {
    let _keep = KeepUsersClipboard::new();
    let d = WinDesktop::new();
    d.write_text("before").unwrap();
    let saved = d.save_clipboard().unwrap();
    d.write_text("x").unwrap();
    let (opened, wait) = std::sync::mpsc::channel();
    let other = std::thread::spawn(move || {
        let _busy = Clipboard::open().unwrap();
        opened.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(900));
    });
    wait.recv().unwrap();
    d.restore_clipboard(saved);
    other.join().unwrap();
    assert_eq!(d.read_text().as_deref(), Some("before"));
}

#[test]
#[ignore = "uses the real clipboard"]
fn our_writes_skip_history() {
    let _keep = KeepUsersClipboard::new();
    let d = WinDesktop::new();
    let assert_marked = || {
        let clipboard = Clipboard::open().unwrap();
        let get = |name| clipboard.get(format_id(name));
        assert!(get("ExcludeClipboardContentFromMonitorProcessing").is_some());
        assert_eq!(get("CanIncludeInClipboardHistory").unwrap()[..4], [0; 4]);
        assert_eq!(get("CanUploadToCloudClipboard").unwrap()[..4], [0; 4]);
    };
    d.write_text("x").unwrap();
    assert_marked();
    let saved = d.save_clipboard().unwrap();
    d.restore_clipboard(saved);
    assert_marked();
}
