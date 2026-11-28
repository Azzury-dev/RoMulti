//! A Roblox client's main window: finding it, knowing whether it is minimized, minimizing or
//! restoring it.
//!
//! Only what the taskbar also does (`ShowWindowAsync`): no read or write of the client's memory,
//! no message sent to its window. The async version never blocks RoMulti, even when the client
//! has stopped responding.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_RESTORE, SW_SHOWMINNOACTIVE, ShowWindowAsync,
};
use windows::core::BOOL;

/// Maximum time for Windows to apply the requested minimize / restore.
const APPLY_TIMEOUT: Duration = Duration::from_secs(1);

/// The main window (visible, owner-less) of each of the `pids`. A PID without a window (a client
/// still starting up, for example) is absent from the map.
pub fn main_windows(pids: &[u32]) -> HashMap<u32, HWND> {
    let mut search = Search {
        pids,
        found: HashMap::new(),
    };
    // SAFETY: `search` lives for the whole call, which is synchronous; the callback does not keep
    // it beyond that.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

struct Search<'a> {
    pids: &'a [u32],
    found: HashMap<u32, HWND>,
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` points to the `Search` from `main_windows`, alive during the enumeration.
    let search = unsafe { &mut *(lparam.0 as *mut Search) };
    let mut pid = 0u32;
    // SAFETY: `hwnd` comes from EnumWindows; only `pid` is written.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if search.pids.contains(&pid) && !search.found.contains_key(&pid) && is_main_window(hwnd) {
        search.found.insert(pid, hwnd);
    }
    true.into() // keep enumerating
}

/// A visible top-level window (a minimized window still counts as "visible") with no owner: the
/// one the taskbar shows.
fn is_main_window(hwnd: HWND) -> bool {
    // SAFETY: plain state reads; GetWindow fails when there is no owner.
    unsafe { IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).is_err() }
}

pub fn is_minimized(hwnd: HWND) -> bool {
    // SAFETY: a plain state read.
    unsafe { IsIconic(hwnd).as_bool() }
}

/// Minimizes the window without activating the client (the active window stays active), or
/// restores it to its previous size (maximized or full screen included). Waits at most
/// `APPLY_TIMEOUT` for Windows to apply it, so that the state read right after is the right one.
/// Returns `false` when the window disappeared in the meantime.
pub fn set_minimized(hwnd: HWND, minimized: bool) -> bool {
    let command = if minimized {
        SW_SHOWMINNOACTIVE
    } else {
        SW_RESTORE
    };
    // SAFETY: ShowWindowAsync posts the request to the window's thread without waiting for it.
    if !unsafe { ShowWindowAsync(hwnd, command) }.as_bool() {
        return false;
    }
    let start = Instant::now();
    while is_minimized(hwnd) != minimized && start.elapsed() < APPLY_TIMEOUT {
        std::thread::sleep(Duration::from_millis(25));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_pid_has_no_window() {
        // Not the test's own PID: Windows may attribute its console window to it.
        assert!(main_windows(&[4_000_000_000]).is_empty());
    }
}
