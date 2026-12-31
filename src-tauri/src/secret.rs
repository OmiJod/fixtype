//! API keys, encrypted so that only this Windows account can read them.

use crate::settings::{ProviderKind, write_whole};
use std::path::{Path, PathBuf};
use std::{fs, io};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

/// An empty key removes the saved one.
pub fn store_key(dir: &Path, kind: ProviderKind, key: &str) -> io::Result<()> {
    let file = key_file(dir, kind);
    if key.is_empty() {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let encrypted = convert(key.as_bytes(), |input, output| unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        CryptProtectData(input, PCWSTR::null(), None, None, None, flags, output)
    })
    .map_err(io::Error::other)?;
    write_whole(&file, &encrypted)
}

pub fn load_key(dir: &Path, kind: ProviderKind) -> Option<String> {
    let encrypted = fs::read(key_file(dir, kind)).ok()?;
    let key = convert(&encrypted, |input, output| unsafe {
        CryptUnprotectData(
            input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            output,
        )
    })
    .ok()?;
    String::from_utf8(key).ok()
}

fn key_file(dir: &Path, kind: ProviderKind) -> PathBuf {
    dir.join(match kind {
        ProviderKind::Gemini => "gemini.key",
        ProviderKind::Other => "other.key",
    })
}

/// Runs one of the two Windows calls and copies out the memory it allocates.
fn convert(
    input: &[u8],
    call: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>,
) -> windows::core::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    call(&input, &mut output)?;
    unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderKind::{Gemini, Other};

    const KEY: &str = "AIza-example-key";

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|part| part == needle)
    }

    #[test]
    fn key_is_not_plain_text_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        store_key(dir.path(), Gemini, KEY).unwrap();
        let utf16: Vec<u8> = KEY.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(files.len(), 1);
        for file in files {
            let bytes = std::fs::read(file.unwrap().path()).unwrap();
            assert!(!contains(&bytes, KEY.as_bytes()) && !contains(&bytes, &utf16));
        }
        assert_eq!(load_key(dir.path(), Gemini).as_deref(), Some(KEY));
    }

    #[test]
    fn keys_are_separate_per_provider() {
        let dir = tempfile::tempdir().unwrap();
        store_key(dir.path(), Gemini, "one").unwrap();
        assert_eq!(load_key(dir.path(), Other), None);
        store_key(dir.path(), Other, "two").unwrap();
        assert_eq!(load_key(dir.path(), Gemini).as_deref(), Some("one"));
    }

    #[test]
    fn empty_key_removes_the_saved_one() {
        let dir = tempfile::tempdir().unwrap();
        store_key(dir.path(), Other, "").unwrap();
        store_key(dir.path(), Other, "two").unwrap();
        store_key(dir.path(), Other, "").unwrap();
        assert_eq!(load_key(dir.path(), Other), None);
    }

    #[test]
    fn damaged_key_file_is_none() {
        let dir = tempfile::tempdir().unwrap();
        store_key(dir.path(), Gemini, KEY).unwrap();
        for file in std::fs::read_dir(dir.path()).unwrap() {
            std::fs::write(file.unwrap().path(), b"damaged").unwrap();
        }
        assert_eq!(load_key(dir.path(), Gemini), None);
    }
}
