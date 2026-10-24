use std::sync::{Mutex, MutexGuard};

use tauri::State;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::AppState;
use crate::accounts::AccountView;
use crate::accounts::secret::RobloxCookie;
use crate::accounts::store::{AccountStore, StoreStatus};
use crate::error::AppError;
use crate::roblox::api;

fn lock(store: &Mutex<AccountStore>) -> MutexGuard<'_, AccountStore> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Récupère une copie du cookie d'un compte (effacée en mémoire à sa libération).
fn cookie_of(state: &AppState, id: Uuid) -> Result<Zeroizing<String>, AppError> {
    Ok(lock(&state.accounts).with_cookie(id, |c| Zeroizing::new(c.expose().to_string()))?)
}

#[tauri::command(async)]
pub fn accounts_list(state: State<'_, AppState>) -> Vec<AccountView> {
    lock(&state.accounts).list()
}

/// Méthode secondaire (mode avancé) : l'utilisateur colle son cookie. C'est le seul moment où un
/// cookie passe par le frontend ; il est effacé de la mémoire Rust dès qu'il est utilisé.
///
/// Le cookie est validé auprès de Roblox (`users/authenticated`) avant d'être enregistré, ce qui
/// renseigne aussi le pseudo du compte.
#[tauri::command]
pub async fn account_add_cookie(
    state: State<'_, AppState>,
    cookie: String,
    alias: String,
) -> Result<AccountView, AppError> {
    let cookie = {
        let raw = Zeroizing::new(cookie);
        RobloxCookie::parse(&raw)?
    };

    let user = api::authenticated_user(&state.roblox, cookie.expose()).await?;

    let view = lock(&state.accounts).add(&alias, cookie)?;
    let view = lock(&state.accounts).set_identity(
        view.account.id,
        user.id,
        &user.name,
        &user.display_name,
    )?;
    Ok(view)
}

/// Revalide le cookie d'un compte et rafraîchit son pseudo. Erreur si le cookie a expiré.
#[tauri::command]
pub async fn account_revalidate(
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<AccountView, AppError> {
    let cookie = cookie_of(&state, id)?;
    let user = api::authenticated_user(&state.roblox, &cookie).await?;
    Ok(lock(&state.accounts).set_identity(id, user.id, &user.name, &user.display_name)?)
}

#[tauri::command(async)]
pub fn account_remove(state: State<'_, AppState>, id: Uuid) -> Result<(), AppError> {
    Ok(lock(&state.accounts).remove(id)?)
}

#[tauri::command(async)]
pub fn vault_status(state: State<'_, AppState>) -> StoreStatus {
    lock(&state.accounts).status()
}
