//! Pre-launch check: is the client up to date, and is no update in progress?
//!
//! At startup, every `RobloxPlayerBeta.exe` compares its own version to the current version
//! published by Roblox. When it is older, it usually closes right away to start
//! `RobloxPlayerInstaller.exe` (`FORCE` mode in its logs). Launching several accounts with an
//! outdated client therefore gives clients that close themselves and duplicate installers
//! ("another RobloxPlayerInstaller is running"). RoMulti makes the same comparison before
//! launching, and refuses with a clear message.

use std::path::Path;

use serde::Deserialize;

use super::endpoints::CLIENT_VERSION_URL;
use super::http::RobloxClient;
use crate::win::{process, version};

const INSTALLER_EXE: &str = "RobloxPlayerInstaller.exe";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClientCheckError {
    #[error(
        "Roblox is updating itself (RobloxPlayerInstaller.exe is running). Wait for the update to \
         finish, then launch again."
    )]
    InstallerRunning,
    #[error(
        "The installed Roblox client ({installed}) is older than the current version ({live}): it \
         would close at startup to update itself. Close every Roblox client, start Roblox once so \
         it updates, then launch again."
    )]
    Outdated { installed: String, live: String },
}

#[derive(Deserialize)]
struct LiveVersion {
    version: String,
}

/// Checks that `exe` can be launched without triggering an update. With `compare_version` false,
/// only a running installer is checked for.
///
/// When either version cannot be read (no network, missing resource), we let it through: this
/// check must never block a launch by mistake.
pub async fn check_ready(
    client: &RobloxClient,
    exe: &Path,
    compare_version: bool,
) -> Result<(), ClientCheckError> {
    if !process::pids_by_exe(INSTALLER_EXE).is_empty() {
        return Err(ClientCheckError::InstallerRunning);
    }
    if !compare_version {
        return Ok(());
    }
    let Some(installed) = version::file_version_string(exe) else {
        return Ok(());
    };
    let Ok(live) = client
        .get_json::<LiveVersion>(CLIENT_VERSION_URL, None)
        .await
    else {
        return Ok(());
    };
    match (parse(&installed), parse(&live.version)) {
        (Some(installed), Some(current)) if installed < current => {
            Err(ClientCheckError::Outdated {
                installed: display(&installed),
                live: display(&current),
            })
        }
        _ => Ok(()),
    }
}

/// `0, 745, 0, 7451137` (the exe's resource) or `0.745.0.7451137` (the API) ->
/// `[0, 745, 0, 7451137]`. The lists compare number by number, in order.
fn parse(version: &str) -> Option<Vec<u64>> {
    let parts = version
        .split([',', '.'])
        .map(|part| part.trim().parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    (parts.len() >= 2).then_some(parts)
}

fn display(parts: &[u64]) -> String {
    parts
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_formats() {
        assert_eq!(parse("0, 744, 0, 7441080"), Some(vec![0, 744, 0, 7441080]));
        assert_eq!(parse("0.745.0.7451137"), Some(vec![0, 745, 0, 7451137]));
        assert_eq!(parse("10.0.26100.1 (WinBuild.160101.0800)"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("745"), None);
    }

    #[test]
    fn older_newer_and_equal() {
        let v = |s| parse(s).unwrap();
        assert!(v("0, 744, 0, 7441080") < v("0.745.0.7451137"));
        // A fix within the same minor version.
        assert!(v("0, 743, 0, 7431129") < v("0.743.0.7431134"));
        assert!(v("0, 745, 0, 7451137") >= v("0.745.0.7451137"));
        // A newer client (test channel): not blocked.
        assert!(v("0, 746, 0, 7460001") >= v("0.745.0.7451137"));
    }

    #[test]
    fn displays_with_dots() {
        assert_eq!(display(&[0, 744, 0, 7441080]), "0.744.0.7441080");
    }

    #[test]
    fn outdated_message_names_both_versions() {
        let message = ClientCheckError::Outdated {
            installed: "0.744.0.7441080".into(),
            live: "0.745.0.7451137".into(),
        }
        .to_string();
        assert!(message.contains("0.744.0.7441080") && message.contains("0.745.0.7451137"));
    }

    /// The real network path to the version API. Ignored by default: `cargo test -- --ignored`.
    #[test]
    #[ignore = "network: requires a connection to roblox.com"]
    fn live_version_is_readable() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let live: LiveVersion = rt.block_on(async {
            let client = RobloxClient::new().unwrap();
            client.get_json(CLIENT_VERSION_URL, None).await.unwrap()
        });
        println!("current version: {}", live.version);
        assert!(parse(&live.version).is_some());
    }

    /// Diagnostic on this machine: the installed client's version and the check's verdict.
    /// Ignored by default: `cargo test client_version -- --ignored --nocapture`.
    #[test]
    #[ignore = "network + Roblox installed"]
    fn diagnose_installed_client() {
        let Ok(exe) = super::super::client_locator::locate(None) else {
            println!("Roblox not found");
            return;
        };
        println!("exe: {}", exe.display());
        println!("version: {:?}", version::file_version_string(&exe));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let verdict =
            rt.block_on(async { check_ready(&RobloxClient::new().unwrap(), &exe, true).await });
        println!("check: {verdict:?}");
    }
}
