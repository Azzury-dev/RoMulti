//! Settings persisted in `settings.json` (inside the app's data folder).
//!
//! The file is optional; when it does not exist, the defaults apply. When it exists but cannot be
//! read, `load` returns an error that the caller shows to the user instead of overwriting it.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Kind of Windows kernel object to create under a given name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Mutex,
    Event,
}

/// A named object that RoMulti creates and holds in order to allow multi-instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingletonObject {
    pub name: String,
    pub kind: ObjectKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Configurable names: Roblox changes them from time to time.
    #[serde(default = "default_singleton_objects")]
    pub singleton_objects: Vec<SingletonObject>,
    /// Forced path to `RobloxPlayerBeta.exe` (otherwise auto-detected).
    #[serde(default)]
    pub client_path: Option<String>,
    /// Locale passed to the client (e.g. `en_us`, `fr_fr`).
    #[serde(default = "default_locale")]
    pub locale: String,
    /// Delay (ms) between two launches when several accounts are launched in a row.
    #[serde(default = "default_stagger_ms")]
    pub launch_stagger_ms: u64,
    /// The window's close button hides it to the notification area instead of quitting.
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            singleton_objects: default_singleton_objects(),
            client_path: None,
            locale: default_locale(),
            launch_stagger_ms: default_stagger_ms(),
            close_to_tray: default_close_to_tray(),
        }
    }
}

fn default_locale() -> String {
    "en_us".to_string()
}

fn default_stagger_ms() -> u64 {
    4000
}

fn default_close_to_tray() -> bool {
    true
}

/// Default values. The name `ROBLOX_singletonEvent` is deliberately created as a **mutex** and
/// not as an event: see the explanation in `win/singleton.rs`.
pub fn default_singleton_objects() -> Vec<SingletonObject> {
    vec![
        SingletonObject {
            name: "ROBLOX_singletonMutex".into(),
            kind: ObjectKind::Mutex,
        },
        SingletonObject {
            name: "ROBLOX_singletonEvent".into(),
            kind: ObjectKind::Mutex,
        },
    ]
}

/// Loads the settings. Missing file: defaults. Unreadable file: an error, which the caller shows
/// to the user instead of overwriting the file.
pub fn load(path: &Path) -> Result<Settings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn parse(text: &str) -> Result<Settings, serde_json::Error> {
    serde_json::from_str(text)
}

/// Writes the settings (temporary file then rename: never half-written). `settings.json` holds no
/// secret.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_object_gives_defaults() {
        assert_eq!(parse("{}").unwrap(), Settings::default());
    }

    #[test]
    fn custom_names_are_read() {
        let s = parse(
            r#"{ "singletonObjects": [ { "name": "X_mutex", "kind": "mutex" }, { "name": "X_event", "kind": "event" } ] }"#,
        )
        .unwrap();
        assert_eq!(s.singleton_objects.len(), 2);
        assert_eq!(s.singleton_objects[1].kind, ObjectKind::Event);
    }

    #[test]
    fn invalid_kind_is_an_error() {
        assert!(
            parse(r#"{ "singletonObjects": [ { "name": "X", "kind": "semaphore" } ] }"#).is_err()
        );
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = std::env::temp_dir().join("romulti-test-does-not-exist/settings.json");
        assert_eq!(load(&path).unwrap(), Settings::default());
    }

    #[test]
    fn stagger_default_and_save_load_round_trip() {
        assert_eq!(Settings::default().launch_stagger_ms, 4000);
        assert!(Settings::default().close_to_tray);

        let dir = std::env::temp_dir().join(format!("romulti-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let s = Settings {
            locale: "fr_fr".into(),
            launch_stagger_ms: 2500,
            close_to_tray: false,
            ..Default::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).unwrap(), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
