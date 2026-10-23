use tauri::State;

use crate::AppState;
use crate::multi::MultiStatus;

/// État actuel du multi-instance.
// `async` : exécutée hors du thread principal (lecture du registre et des process).
#[tauri::command(async)]
pub fn multi_status(state: State<'_, AppState>) -> MultiStatus {
    state.multi.refresh(false)
}

/// Tente de reprendre les objets nommés, même si un client Roblox semble ouvert.
#[tauri::command(async)]
pub fn multi_retry(state: State<'_, AppState>) -> MultiStatus {
    state.multi.refresh(true)
}
