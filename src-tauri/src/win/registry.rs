//! Lecture seule des entrées de démarrage automatique (clés Run).
//!
//! RoMulti n'écrit jamais dans le registre. Ce module sert uniquement à prévenir l'utilisateur
//! que Roblox se lance avec Windows (`RobloxPlayerBeta.exe --launch-to-tray`), ce qui lui fait
//! prendre les objets nommés avant RoMulti.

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
/// Où le Gestionnaire des tâches mémorise « Activé / Désactivé » pour chaque entrée.
const APPROVED_RUN: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_RUN32: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartEntry {
    /// Emplacement lisible, ex. `HKCU\…\Run`.
    pub location: String,
    /// Nom de la valeur de registre (ex. `RobloxPlayerBeta`).
    pub name: String,
    pub command: String,
    /// Faux si l'entrée a été désactivée (Gestionnaire des tâches ou Paramètres).
    pub enabled: bool,
}

/// Entrées de démarrage automatique qui concernent Roblox.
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

/// Valeur `StartupApproved` : le premier octet est pair si l'entrée est activée (0x02, 0x06),
/// impair si elle est désactivée (0x03, 0x07).
pub fn is_disabled_flag(flags: &[u8]) -> bool {
    flags.first().is_some_and(|b| b & 1 == 1)
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY : clé ouverte par RegOpenKeyExW, fermée une seule fois ici.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Toutes les valeurs texte (REG_SZ / REG_EXPAND_SZ) d'une clé. Clé absente : liste vide.
fn string_values(root: HKEY, path: &str) -> Vec<(String, String)> {
    let mut raw = HKEY::default();
    // SAFETY : chemin valide pendant l'appel ; `raw` reçoit la clé ouverte.
    let rc = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut raw) };
    if rc != ERROR_SUCCESS {
        return Vec::new();
    }
    let key = Key(raw);

    // Un nom de valeur fait au plus 16 383 caractères.
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u8; 2048];
    let mut values = Vec::new();
    let mut index = 0;

    loop {
        let mut name_len = name.len() as u32;
        let mut data_len = data.len() as u32;
        let mut kind = 0u32;
        // SAFETY : les longueurs passées correspondent aux buffers.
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
            continue; // même index, buffer plus grand
        }
        if rc != ERROR_SUCCESS {
            break; // ERROR_NO_MORE_ITEMS en fin de liste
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
    // SAFETY : la longueur passée correspond au buffer.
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

/// Commande du gestionnaire de protocole `roblox-player` (lecture seule), par exemple
/// `"C:\...\RobloxPlayerBeta.exe" %1`. Sert à localiser le client.
pub fn roblox_player_handler_command() -> Option<String> {
    const HKCU_CLASSES: &str = r"Software\Classes\roblox-player\shell\open\command";
    const CLASSES_ROOT: &str = r"roblox-player\shell\open\command";
    sz_default(HKEY_CURRENT_USER, HKCU_CLASSES)
        .or_else(|| sz_default(HKEY_CLASSES_ROOT, CLASSES_ROOT))
}

/// Valeur par défaut (sans nom) d'une clé, si c'est une chaîne. `None` si absente.
fn sz_default(root: HKEY, path: &str) -> Option<String> {
    let subkey = HSTRING::from(path);
    let name = HSTRING::new();
    let mut cap = 1024usize;
    loop {
        let mut data = vec![0u8; cap];
        let mut len = cap as u32;
        // SAFETY : chemins valides pendant l'appel ; la longueur passée correspond au buffer.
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

/// Les chaînes du registre sont en UTF-16 little-endian, terminées par un zéro (pas toujours).
fn utf16_bytes_to_string(bytes: &[u8]) -> String {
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
