use tauri::State;

use crate::AppState;
use crate::multi::MultiStatus;

// `async`: runs off the main thread (reads the registry and the process list).
#[tauri::command(async)]
pub fn multi_status(state: State<'_, AppState>) -> MultiStatus {
    state.multi.refresh(false)
}

/// Tries to reclaim the named objects, even when a Roblox client seems to be open.
#[tauri::command(async)]
pub fn multi_retry(state: State<'_, AppState>) -> MultiStatus {
    state.multi.refresh(true)
}
