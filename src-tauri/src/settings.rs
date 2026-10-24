//! Réglages persistés dans `settings.json` (dossier de config de l'app).
//!
//! Étape 1 : seulement les objets nommés du multi-instance. Le fichier est optionnel ; s'il
//! n'existe pas, les valeurs par défaut s'appliquent. Les autres réglages arriveront avec le
//! mode avancé.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Type d'objet noyau Windows à créer sous un nom donné.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Mutex,
    Event,
}

/// Un objet nommé que RoMulti crée et détient pour permettre le multi-instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingletonObject {
    pub name: String,
    pub kind: ObjectKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Noms configurables : Roblox les change parfois.
    #[serde(default = "default_singleton_objects")]
    pub singleton_objects: Vec<SingletonObject>,
    /// Chemin de `RobloxPlayerBeta.exe` imposé (sinon détection automatique).
    #[serde(default)]
    pub client_path: Option<String>,
    /// Locale passée au client (ex. `en_us`, `fr_fr`).
    #[serde(default = "default_locale")]
    pub locale: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            singleton_objects: default_singleton_objects(),
            client_path: None,
            locale: default_locale(),
        }
    }
}

fn default_locale() -> String {
    "en_us".to_string()
}

/// Valeurs par défaut. Le nom `ROBLOX_singletonEvent` est volontairement créé en tant que
/// **mutex** et non d'event : voir l'explication dans `win/singleton.rs`.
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

/// Charge les réglages. Fichier absent : valeurs par défaut. Fichier illisible : erreur, que
/// l'appelant affiche à l'utilisateur au lieu de l'écraser.
pub fn load(path: &Path) -> Result<Settings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).map_err(|e| format!("{} : {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("{} : {e}", path.display())),
    }
}

fn parse(text: &str) -> Result<Settings, serde_json::Error> {
    serde_json::from_str(text)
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
}
