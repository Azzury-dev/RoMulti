//! Read-only access to the autostart entries (Run keys).
//!
//! RoMulti never writes to the registry. This module only exists to warn the user that Roblox
//! starts with Windows (`RobloxPlayerBeta.exe --launch-to-tray`), which makes it claim the named
//! objects before RoMulti does.

use serde::Serialize;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ,
    REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumValueW,
    RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_WOW64: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager records "Enabled / Disabled" for each entry.
const APPROVED_RUN: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_RUN32: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartEntry {
    /// Human-readable location, e.g. `HKCU\...\Run`.
    pub location: String,
    pub name: String,
    pub command: String,
    /// False when the entry was disabled (through Task Manager or Settings).
    pub enabled: bool,
}

pub fn roblox_autostart_entries() -> Vec<AutostartEntry> {
    let sources = [
        (HKEY_CURRENT_USER, "HKCU", RUN, APPROVED_RUN),
        (HKEY_LOCAL_MACHINE, "HKLM", RUN, APPROVED_RUN),
        (HKEY_LOCAL_MACHINE, "HKLM", RUN_WOW64, APPROVED_RUN32),
    ];

    let mut entries = Vec::new();
    for (root, root_name, run_path, approved_path) in sources {
        for (name, command) in string_values(root, run_path) {
            if !is_roblox_entry(&name, &command) {
                continue;
            }
            let enabled = binary_value(root, approved_path, &name)
                .map(|flags| !is_disabled_flag(&flags))
                .unwrap_or(true);
            entries.push(AutostartEntry {
                location: format!(r"{root_name}\{run_path}"),
                name,
                command,
                enabled,
            });
        }
    }
    entries
}

pub fn is_roblox_entry(name: &str, command: &str) -> bool {
    name.to_ascii_lowercase().contains("roblox") || command.to_ascii_lowercase().contains("roblox")
}

/// `StartupApproved` value: the first byte is even when the entry is enabled (0x02, 0x06), odd
/// when it is disabled (0x03, 0x07).
pub fn is_disabled_flag(flags: &[u8]) -> bool {
    flags.first().is_some_and(|b| b & 1 == 1)
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: a key opened by RegOpenKeyExW, closed exactly once here.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Every text value (REG_SZ / REG_EXPAND_SZ) of a key. Missing key: an empty list.
fn string_values(root: HKEY, path: &str) -> Vec<(String, String)> {
    let mut raw = HKEY::default();
    // SAFETY: the path stays valid for the call; `raw` receives the opened key.
    let rc = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut raw) };
    if rc != ERROR_SUCCESS {
        return Vec::new();
    }
    let key = Key(raw);

    // A value name is at most 16,383 characters long.
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u8; 2048];
    let mut values = Vec::new();
    let mut index = 0;

    loop {
        let mut name_len = name.len() as u32;
        let mut data_len = data.len() as u32;
        let mut kind = 0u32;
        // SAFETY: the lengths passed match the buffers.
        let rc = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if rc == ERROR_MORE_DATA && data_len as usize > data.len() {
            data.resize(data_len as usize, 0);
            continue; // same index, bigger buffer
        }
        if rc != ERROR_SUCCESS {
            break; // ERROR_NO_MORE_ITEMS at the end of the list
        }
        index += 1;

        if kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0 {
            values.push((
                String::from_utf16_lossy(&name[..name_len as usize]),
                utf16_bytes_to_string(&data[..data_len as usize]),
            ));
        }
    }
    values
}

fn binary_value(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 64];
    let mut len = data.len() as u32;
    // SAFETY: the length passed matches the buffer.
    let rc = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            &HSTRING::from(name),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    data.truncate(len as usize);
    Some(data)
}

/// Command of the `roblox-player` protocol handler (read only), for example
/// `"C:\...\RobloxPlayerBeta.exe" %1`. Used to locate the client.
pub fn roblox_player_handler_command() -> Option<String> {
    const HKCU_CLASSES: &str = r"Software\Classes\roblox-player\shell\open\command";
    const CLASSES_ROOT: &str = r"roblox-player\shell\open\command";
    sz_default(HKEY_CURRENT_USER, HKCU_CLASSES)
        .or_else(|| sz_default(HKEY_CLASSES_ROOT, CLASSES_ROOT))
}

/// A key's default (unnamed) value, when it is a string. `None` when absent.
fn sz_default(root: HKEY, path: &str) -> Option<String> {
    let subkey = HSTRING::from(path);
    let name = HSTRING::new();
    let mut cap = 1024usize;
    loop {
        let mut data = vec![0u8; cap];
        let mut len = cap as u32;
        // SAFETY: the paths stay valid for the call; the length passed matches the buffer.
        let rc = unsafe {
            RegGetValueW(
                root,
                &subkey,
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        if rc == ERROR_SUCCESS {
            let end = (len as usize).min(data.len());
            return Some(utf16_bytes_to_string(&data[..end]));
        }
        if rc == ERROR_MORE_DATA && len as usize > cap {
            cap = len as usize;
            continue;
        }
        return None;
    }
}

/// Registry strings are little-endian UTF-16, nul-terminated (though not always).
pub(super) fn utf16_bytes_to_string(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_roblox_entries() {
        assert!(is_roblox_entry(
            "RobloxPlayerBeta",
            r#""C:\Users\x\AppData\Local\Roblox\Versions\version-1\RobloxPlayerBeta.exe" --launch-to-tray"#
        ));
        assert!(is_roblox_entry("Something", r"C:\ROBLOX\x.exe"));
        assert!(!is_roblox_entry(
            "Discord",
            r"C:\Users\x\AppData\Local\Discord\Update.exe"
        ));
    }

    #[test]
    fn startup_approved_flags() {
        assert!(!is_disabled_flag(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_disabled_flag(&[6, 0, 0, 0]));
        assert!(is_disabled_flag(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));
        assert!(is_disabled_flag(&[7]));
        assert!(!is_disabled_flag(&[]));
    }

    #[test]
    fn decodes_registry_strings() {
        let bytes: Vec<u8> = "abc\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(utf16_bytes_to_string(&bytes), "abc");
        assert_eq!(utf16_bytes_to_string(&bytes[..6]), "abc");
    }

    #[test]
    fn reads_string_values_from_a_key_present_on_every_windows() {
        let values = string_values(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        );
        let product = values.iter().find(|(name, _)| name == "ProductName");
        assert!(product.is_some_and(|(_, value)| value.starts_with("Windows")));
    }

    #[test]
    fn missing_key_or_value_is_handled() {
        assert!(string_values(HKEY_CURRENT_USER, r"Software\RoMulti-test-missing-key").is_empty());
        assert!(binary_value(HKEY_CURRENT_USER, APPROVED_RUN, "romulti-test-missing").is_none());
    }
}
