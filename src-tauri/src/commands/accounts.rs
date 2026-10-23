use std::sync::{Mutex, MutexGuard};

use tauri::State;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::AppState;
use crate::accounts::AccountView;
use crate::accounts::secret::RobloxCookie;
use crate::accounts::store::{AccountStore, StoreStatus};
use crate::error::AppError;

fn lock(store: &Mutex<AccountStore>) -> MutexGuard<'_, AccountStore> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command(async)]
pub fn accounts_list(state: State<'_, AppState>) -> Vec<AccountView> {
    lock(&state.accounts).list()
}

/// Méthode secondaire (mode avancé) : l'utilisateur colle son cookie. C'est le seul moment où
/// un cookie passe par le frontend ; il est effacé de la mémoire Rust dès qu'il est chiffré.
#[tauri::command(async)]
pub fn account_add_cookie(
    state: State<'_, AppState>,
    cookie: String,
    alias: String,
) -> Result<AccountView, AppError> {
    let cookie = {
        let raw = Zeroizing::new(cookie);
        RobloxCookie::parse(&raw)?
    };
    Ok(lock(&state.accounts).add(&alias, cookie)?)
}

#[tauri::command(async)]
pub fn account_remove(state: State<'_, AppState>, id: Uuid) -> Result<(), AppError> {
    Ok(lock(&state.accounts).remove(id)?)
}

#[tauri::command(async)]
pub fn vault_status(state: State<'_, AppState>) -> StoreStatus {
    lock(&state.accounts).status()
}
