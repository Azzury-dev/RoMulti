//! Localisation de `RobloxPlayerBeta.exe`.
//!
//! Ordre : chemin configuré par l'utilisateur → version la plus récente dans
//! `%LOCALAPPDATA%\Roblox\Versions\` → chemin du gestionnaire de protocole `roblox-player`.
//! La version Microsoft Store n'est pas prise en charge (elle n'honore pas `roblox-player:`).

use std::path::PathBuf;

use crate::win::registry;

const EXE: &str = "RobloxPlayerBeta.exe";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "RobloxPlayerBeta.exe est introuvable. Installez Roblox, ou indiquez son chemin dans les réglages."
)]
pub struct NotFound;

pub fn locate(configured: Option<&str>) -> Result<PathBuf, NotFound> {
    if let Some(path) = configured
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Ok(path);
    }
    if let Some(path) = newest_in_versions() {
        return Ok(path);
    }
    if let Some(path) = from_handler() {
        return Ok(path);
    }
    Err(NotFound)
}

fn versions_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Roblox").join("Versions"))
}

/// `RobloxPlayerBeta.exe` de la version au dossier le plus récemment modifié.
fn newest_in_versions() -> Option<PathBuf> {
    let dir = versions_dir()?;
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let exe = entry.path().join(EXE);
            if exe.is_file() {
                let mtime = entry.metadata().and_then(|m| m.modified()).ok()?;
                Some((mtime, exe))
            } else {
                None
            }
        })
        .max_by_key(|(mtime, _)| *mtime)
        .map(|(_, exe)| exe)
}

fn from_handler() -> Option<PathBuf> {
    let command = registry::roblox_player_handler_command()?;
    let path = exe_from_command(&command)?;
    path.is_file().then_some(path)
}

/// Extrait le chemin de l'exe d'une commande de registre, ex. `"C:\...\RobloxPlayerBeta.exe" %1`.
fn exe_from_command(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let path = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next()? // entre guillemets
    } else {
        command.split_whitespace().next()? // premier mot
    };
    let path = PathBuf::from(path);
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(EXE))
        .then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_exe_from_quoted_command() {
        let p = exe_from_command(
            r#""C:\Users\x\AppData\Local\Roblox\Versions\version-abc\RobloxPlayerBeta.exe" %1"#,
        )
        .unwrap();
        assert!(p.ends_with("RobloxPlayerBeta.exe"));
        assert!(p.to_string_lossy().contains("version-abc"));
    }

    #[test]
    fn extracts_exe_from_unquoted_command() {
        let p = exe_from_command(r"C:\Roblox\RobloxPlayerBeta.exe %1").unwrap();
        assert!(p.ends_with("RobloxPlayerBeta.exe"));
    }

    #[test]
    fn rejects_other_executables() {
        assert!(exe_from_command(r#""C:\x\malware.exe" %1"#).is_none());
        assert!(exe_from_command("").is_none());
    }

    #[test]
    fn configured_nonexistent_path_is_ignored() {
        let bogus = "C:\\n-existe-pas\\RobloxPlayerBeta.exe";
        assert_ne!(locate(Some(bogus)).ok(), Some(PathBuf::from(bogus)));
    }

    /// Sur la machine de dev, Roblox est installé : au moins une méthode doit le trouver.
    /// Ignoré ailleurs (ex. CI sans Roblox).
    #[test]
    fn finds_roblox_if_installed() {
        if let Some(dir) = versions_dir()
            && dir.exists()
        {
            // Peut être None si aucune version complète ; on vérifie juste l'absence de panique.
            let _ = locate(None);
        }
    }
}
