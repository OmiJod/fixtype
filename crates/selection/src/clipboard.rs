//! The Windows clipboard as a list of formats and their bytes.

use crate::ClipboardBusy;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{HSTRING, w};

const OPEN_WAIT: Duration = Duration::from_millis(200);
const OPEN_RETRY: Duration = Duration::from_millis(20);

/// Everything on the clipboard that can be copied and put back.
pub struct Saved(Vec<(u32, Vec<u8>)>);

impl Saved {
    pub fn items(&self) -> &[(u32, Vec<u8>)] {
        &self.0
    }
}

/// The clipboard, open until dropped.
pub struct Clipboard {
    owner: HWND,
}

impl Clipboard {
    pub fn open() -> Result<Self, ClipboardBusy> {
        Self::open_within(OPEN_WAIT)
    }

    /// Keeps trying while another program has the clipboard open.
    pub fn open_within(max: Duration) -> Result<Self, ClipboardBusy> {
        // Without an owner window, SetClipboardData fails after EmptyClipboard.
        let owner = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map_err(|_| ClipboardBusy)?;
        let start = Instant::now();
        loop {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self { owner });
            }
            if start.elapsed() >= max {
                break;
            }
            sleep(OPEN_RETRY);
        }
        let _ = unsafe { DestroyWindow(owner) };
        Err(ClipboardBusy)
    }

    pub fn get(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(memory);
            let data = GlobalLock(memory);
            if data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    pub fn save(&self) -> Saved {
        // These two point at the program that copied, so they can't be put back.
        let live = [format_id("DataObject"), format_id("Ole Private Data")];
        let mut items = vec![];
        let mut format = 0;
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                return Saved(items);
            }
            if is_plain_memory(format)
                && !live.contains(&format)
                && let Some(bytes) = self.get(format)
            {
                items.push((format, bytes));
            }
        }
    }

    /// Replaces everything on the clipboard, and keeps it out of clipboard history.
    /// If a format is refused, the others are still written.
    pub fn set(&self, items: &[(u32, Vec<u8>)]) -> Result<(), ClipboardBusy> {
        unsafe { EmptyClipboard() }.map_err(|_| ClipboardBusy)?;
        if items.is_empty() {
            return Ok(());
        }
        let marks = [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ]
        .map(format_id);
        for mark in marks {
            let _ = put(mark, &0u32.to_le_bytes());
        }
        let mut result = Ok(());
        for (format, bytes) in items.iter().filter(|(f, _)| !marks.contains(f)) {
            if put(*format, bytes).is_err() {
                result = Err(ClipboardBusy);
            }
        }
        result
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.owner);
        }
    }
}

pub fn format_id(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn put(format: u32, bytes: &[u8]) -> Result<(), ClipboardBusy> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|_| ClipboardBusy)?;
        let data = GlobalLock(memory);
        if data.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(ClipboardBusy);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(memory);
        // On success Windows owns the memory. On failure it is still ours to free.
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return Err(ClipboardBusy);
        }
        Ok(())
    }
}

/// False for formats that hold a drawing handle or belong to one program.
/// Windows recreates bitmaps from the plain-memory versions.
fn is_plain_memory(format: u32) -> bool {
    const BITMAP: u32 = 2;
    const METAFILEPICT: u32 = 3;
    const PALETTE: u32 = 9;
    const ENHMETAFILE: u32 = 14;
    !matches!(
        format,
        BITMAP | METAFILEPICT | PALETTE | ENHMETAFILE | 0x80..=0x8F | 0x200..=0x3FF
    )
}
