//! An executable's version, read from its `FileVersion` resource (what the "Details" tab of the
//! file properties shows). The file is only read: nothing is executed.

use std::ffi::c_void;
use std::ops::Range;
use std::path::Path;

use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::core::HSTRING;

use super::registry::utf16_bytes_to_string;

/// Language and code page used when the file declares none (US English, Unicode).
const DEFAULT_TRANSLATION: (u16, u16) = (0x0409, 0x04B0);

/// The exe's `FileVersion` string, e.g. `0, 745, 0, 7451137`. `None` when absent or unreadable.
///
/// We read the string rather than the `VS_FIXEDFILEINFO` structure: that one stores each number
/// in 16 bits, and the last number of Roblox versions (e.g. 7451137) does not fit.
pub fn file_version_string(path: &Path) -> Option<String> {
    let path = HSTRING::from(path.as_os_str());
    // SAFETY: the path stays valid for the duration of the call.
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0u8; size as usize];
    // SAFETY: the buffer is exactly `size` bytes long.
    unsafe { GetFileVersionInfoW(&path, None, size, block.as_mut_ptr().cast()) }.ok()?;

    let (lang, codepage) = query(&mut block, r"\VarFileInfo\Translation", 1)
        .filter(|range| range.len() >= 4)
        .map(|range| {
            let b = &block[range];
            (
                u16::from_le_bytes([b[0], b[1]]),
                u16::from_le_bytes([b[2], b[3]]),
            )
        })
        .unwrap_or(DEFAULT_TRANSLATION);

    let sub = format!(r"\StringFileInfo\{lang:04x}{codepage:04x}\FileVersion");
    // For a string, Windows reports the length in UTF-16 characters (2 bytes each).
    let range = query(&mut block, &sub, 2)?;
    let version = utf16_bytes_to_string(&block[range]);
    let version = version.trim();
    (!version.is_empty()).then(|| version.to_string())
}

/// Position, within `block`, of the value `sub`. `unit`: size in bytes of the unit Windows counts
/// the length in (1 for a binary value, 2 for a string). The range is checked: it lies entirely
/// inside `block`, otherwise `None`.
fn query(block: &mut [u8], sub: &str, unit: usize) -> Option<Range<usize>> {
    let sub = HSTRING::from(sub);
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `block` was filled by GetFileVersionInfoW and stays alive for the call; it is
    // passed as mutable because Windows may rewrite it (older ANSI resources). The returned
    // pointer is not dereferenced: we turn it into an offset, checked below.
    let ok = unsafe {
        VerQueryValueW(
            block.as_mut_ptr().cast_const().cast(),
            &sub,
            &mut ptr,
            &mut len,
        )
    };
    if !ok.as_bool() || ptr.is_null() {
        return None;
    }
    let start = (ptr as usize).checked_sub(block.as_ptr() as usize)?;
    let end = start.checked_add((len as usize).checked_mul(unit)?)?;
    (end <= block.len()).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn system32(file: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join("System32").join(file)
    }

    #[test]
    fn reads_the_version_of_a_system_dll() {
        let version = file_version_string(&system32("kernel32.dll")).expect("version readable");
        assert!(version.starts_with("10."), "unexpected version: {version}");
    }

    #[test]
    fn missing_file_has_no_version() {
        assert!(file_version_string(&system32("romulti-does-not-exist.exe")).is_none());
    }
}
