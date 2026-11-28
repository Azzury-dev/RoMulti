//! Tracking of Roblox clients and the list of running instances.
//!
//! The PID -> account link is kept **in memory**, for the duration of the session: it comes from
//! the launches RoMulti performs itself. Clients opened some other way are listed as "external".
//! No instance data is ever written to disk.
//!
//! Actions on an instance, all of them also available from Task Manager or the taskbar:
//! - closing, through `win::process::terminate` (the equivalent of "End task");
//! - eco mode: minimize the window without activating it (`win::window`) and efficiency mode
//!   (`win::process::set_efficiency_mode`, the green leaf in Task Manager).
//!
//! As a safeguard, every action refuses a PID that is not, at that moment, a
//! `RobloxPlayerBeta.exe`: RoMulti will never act on another process, even if the frontend asked
//! it to.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use uuid::Uuid;

use crate::win::process::{self, EfficiencyError, TerminateError};
use crate::win::window;

const ROBLOX_PLAYER_EXE: &str = "RobloxPlayerBeta.exe";

/// What RoMulti launched itself (display metadata, no secret).
#[derive(Clone)]
struct Launched {
    account_id: Uuid,
    alias: String,
    place_id: Option<u64>,
    launched_at: u64,
}

/// A running Roblox instance, as displayed by the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub pid: u32,
    pub account_id: Option<Uuid>,
    pub alias: Option<String>,
    pub place_id: Option<u64>,
    /// True when RoMulti launched this client itself during this session.
    pub launched_by_romulti: bool,
    /// Unix seconds, only for clients launched by RoMulti.
    pub launched_at: Option<u64>,
    /// Client window minimized; `None` while it has no window yet (starting up).
    pub minimized: Option<bool>,
    /// Efficiency mode; `None` when Windows denies the read.
    pub efficiency_mode: Option<bool>,
}

#[derive(Debug, thiserror::Error)]
pub enum InstanceError {
    #[error("this PID is not a Roblox client (the client may have closed already)")]
    NotRoblox,
    #[error("the client has no window yet (it may still be starting): try again in a few seconds")]
    NoWindow,
    #[error(transparent)]
    Terminate(#[from] TerminateError),
    #[error(transparent)]
    Efficiency(#[from] EfficiencyError),
}

#[derive(Default)]
pub struct LaunchRegistry {
    inner: Mutex<HashMap<u32, Launched>>,
}

impl LaunchRegistry {
    pub fn record(&self, pid: u32, account_id: Uuid, alias: String, place_id: Option<u64>) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            pid,
            Launched {
                account_id,
                alias,
                place_id,
                launched_at: now(),
            },
        );
    }

    /// Lists the running Roblox clients, annotating the ones launched by RoMulti. While at it,
    /// prunes from the registry the PIDs that are no longer running.
    pub fn list(&self) -> Vec<Instance> {
        let pids = process::pids_by_exe(ROBLOX_PLAYER_EXE);
        let windows = window::main_windows(&pids);
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|pid, _| pids.contains(pid));

        pids.into_iter()
            .map(|pid| {
                let minimized = windows.get(&pid).map(|&hwnd| window::is_minimized(hwnd));
                let efficiency_mode = process::efficiency_mode(pid);
                match map.get(&pid) {
                    Some(l) => Instance {
                        pid,
                        account_id: Some(l.account_id),
                        alias: Some(l.alias.clone()),
                        place_id: l.place_id,
                        launched_by_romulti: true,
                        launched_at: Some(l.launched_at),
                        minimized,
                        efficiency_mode,
                    },
                    None => Instance {
                        pid,
                        account_id: None,
                        alias: None,
                        place_id: None,
                        launched_by_romulti: false,
                        launched_at: None,
                        minimized,
                        efficiency_mode,
                    },
                }
            })
            .collect()
    }

    /// Closes a Roblox client. Refuses any PID that is not a running `RobloxPlayerBeta.exe`.
    pub fn close(&self, pid: u32) -> Result<(), InstanceError> {
        ensure_roblox(pid)?;
        process::terminate(pid)?;
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&pid);
        Ok(())
    }
}

/// Eco mode for a client: window minimized without activating it, then efficiency mode.
/// `eco = false` restores the window and normal priority. Rendering is not turned off (we never
/// touch the client): Roblox decides whether it keeps drawing a minimized window.
///
/// The window first: if Windows then refuses the efficiency mode, the window stays minimized and
/// the instance list shows a partial state.
pub fn set_eco(pid: u32, eco: bool) -> Result<(), InstanceError> {
    ensure_roblox(pid)?;
    let hwnd = *window::main_windows(&[pid])
        .get(&pid)
        .ok_or(InstanceError::NoWindow)?;
    if !window::set_minimized(hwnd, eco) {
        return Err(InstanceError::NoWindow);
    }
    process::set_efficiency_mode(pid, eco)?;
    Ok(())
}

/// Refuses any PID that is not, at this instant, a `RobloxPlayerBeta.exe`.
fn ensure_roblox(pid: u32) -> Result<(), InstanceError> {
    if process::pids_by_exe(ROBLOX_PLAYER_EXE).contains(&pid) {
        Ok(())
    } else {
        Err(InstanceError::NotRoblox)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_refuses_a_non_roblox_pid() {
        let registry = LaunchRegistry::default();
        // Our own process is not RobloxPlayerBeta.exe: it must never be terminated.
        assert!(matches!(
            registry.close(std::process::id()),
            Err(InstanceError::NotRoblox)
        ));
    }

    #[test]
    fn eco_refuses_a_non_roblox_pid() {
        assert!(matches!(
            set_eco(std::process::id(), true),
            Err(InstanceError::NotRoblox)
        ));
    }

    #[test]
    fn dead_pids_are_pruned_from_the_listing() {
        let registry = LaunchRegistry::default();
        // An implausible PID, absent from the process list: pruned, never listed.
        registry.record(4_000_000_000, Uuid::new_v4(), "A".into(), Some(1));
        assert!(registry.list().iter().all(|i| i.pid != 4_000_000_000));
    }
}
