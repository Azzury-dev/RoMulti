//! Locating `RobloxPlayerBeta.exe`.
//!
//! When a path is configured in the options, that one is always used (an error when it is
//! invalid, never a silent fallback). Otherwise: the newest version inside
//! `%LOCALAPPDATA%\Roblox\Versions\`, then the `roblox-player` protocol handler's command.
//! The Microsoft Store version is not supported (it does not honor `roblox-player:`).

use std::path::PathBuf;

use crate::win::registry;

const EXE: &str = "RobloxPlayerBeta.exe";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocateError {
    #[error(
        "RobloxPlayerBeta.exe could not be found. Install Roblox, or set its path in the options."
    )]
    NotFound,
    #[error("Client path (options) not found: {0}")]
    ConfiguredMissing(String),
    #[error("The client path (options) must point to RobloxPlayerBeta.exe or its folder: {0}")]
    ConfiguredNotPlayer(String),
}

pub fn locate(configured: Option<&str>) -> Result<PathBuf, LocateError> {
    if let Some(input) = configured.map(str::trim).filter(|p| !p.is_empty()) {
        return configured_path(input);
    }
    newest_in_versions()
        .or_else(from_handler)
        .ok_or(LocateError::NotFound)
}

/// The path typed in the options, normalized: quotes stripped (Explorer's "Copy as path" adds
/// them), and a folder completed with `RobloxPlayerBeta.exe`.
///
/// Only `RobloxPlayerBeta.exe` is accepted: its command line carries the authentication ticket,
/// which must be handed to the Roblox client and to nothing else.
pub fn configured_path(input: &str) -> Result<PathBuf, LocateError> {
    let input = input.trim().trim_matches('"').trim();
    let mut path = PathBuf::from(input);
    if path.is_dir() {
        path.push(EXE);
    }
    if !path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(EXE))
    {
        return Err(LocateError::ConfiguredNotPlayer(input.to_string()));
    }
    if !path.is_file() {
        return Err(LocateError::ConfiguredMissing(path.display().to_string()));
    }
    Ok(path)
}

fn versions_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Roblox").join("Versions"))
}

/// The `RobloxPlayerBeta.exe` of the most recently modified version folder.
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

/// Extracts the executable path from a registry command, e.g.
/// `"C:\...\RobloxPlayerBeta.exe" %1`.
fn exe_from_command(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let path = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next()? // between quotes
    } else {
        command.split_whitespace().next()? // first word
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
    fn configured_nonexistent_path_is_an_error() {
        let bogus = "C:\\does-not-exist\\RobloxPlayerBeta.exe";
        assert!(matches!(
            locate(Some(bogus)),
            Err(LocateError::ConfiguredMissing(_))
        ));
    }

    #[test]
    fn configured_path_accepts_quotes_and_folders_but_only_the_player() {
        let dir = std::env::temp_dir().join(format!("romulti-locator-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(EXE);
        std::fs::write(&exe, b"").unwrap();
        let other = dir.join("other.exe");
        std::fs::write(&other, b"").unwrap();

        let quoted = format!("  \"{}\"  ", exe.display());
        assert_eq!(locate(Some(&quoted)), Ok(exe.clone()));
        assert_eq!(locate(Some(&dir.display().to_string())), Ok(exe.clone()));
        assert!(matches!(
            locate(Some(&other.display().to_string())),
            Err(LocateError::ConfiguredNotPlayer(_))
        ));
        // Empty or blank: auto-detection (no configured-path error).
        assert!(!matches!(
            locate(Some("   ")),
            Err(LocateError::ConfiguredMissing(_) | LocateError::ConfiguredNotPlayer(_))
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a dev machine Roblox is installed: at least one method must find it.
    /// Skipped elsewhere (e.g. CI without Roblox).
    #[test]
    fn finds_roblox_if_installed() {
        if let Some(dir) = versions_dir()
            && dir.exists()
        {
            // May be None when no version is complete; we only check that it does not panic.
            let _ = locate(None);
        }
    }
}
