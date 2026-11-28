use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{AppHandle, State};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::AppState;
use crate::accounts::AccountView;
use crate::accounts::secret::RobloxCookie;
use crate::accounts::store::{AccountStore, StoreStatus};
use crate::error::AppError;
use crate::login::{self, LoginError};
use crate::roblox::api;
use crate::roblox::api::ApiError;

/// Interval between two cookie reads during the login.
const LOGIN_POLL: Duration = Duration::from_millis(1200);
/// Past this point we give up and close the login window.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

fn lock(store: &Mutex<AccountStore>) -> MutexGuard<'_, AccountStore> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Takes a copy of an account's cookie (wiped from memory when it is dropped).
fn cookie_of(state: &AppState, id: Uuid) -> Result<Zeroizing<String>, AppError> {
    Ok(lock(&state.accounts).with_cookie(id, |c| Zeroizing::new(c.expose().to_string()))?)
}

#[tauri::command(async)]
pub fn accounts_list(state: State<'_, AppState>) -> Vec<AccountView> {
    lock(&state.accounts).list()
}

/// Secondary method: the user pastes their own cookie. This is the only moment a cookie passes
/// through the frontend; it is wiped from Rust memory as soon as it has been used.
///
/// The cookie is validated against Roblox (`users/authenticated`) before being stored, which also
/// fills in the account's username.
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

/// Primary method: the user signs in through a window that displays the **real** Roblox page
/// (username + password, 2FA/captcha handled by Roblox). RoMulti then reads the `.ROBLOSECURITY`
/// cookie that the browser stored for that session, validates it, then stores it encrypted. The
/// cookie never passes through our own frontend.
///
/// The window is closed in every case (success, cancellation, timeout, error).
#[tauri::command]
pub async fn account_add_login(
    app: AppHandle,
    state: State<'_, AppState>,
    alias: String,
) -> Result<AccountView, AppError> {
    let window = login::open_login_window(&app)?;
    // The WebView2 profile is shared: clear any previous session, then open the login page. That
    // way every addition starts signed out and we never capture an older session.
    login::clear_session(&window);
    tokio::time::sleep(login::RESET_DELAY).await;
    login::go_to_login(&window);

    let deadline = Instant::now() + LOGIN_TIMEOUT;

    let outcome = loop {
        tokio::time::sleep(LOGIN_POLL).await;

        if !login::is_open(&app) {
            break Err(AppError::Login(LoginError::Cancelled));
        }
        if Instant::now() >= deadline {
            break Err(AppError::Login(LoginError::TimedOut));
        }

        let Some(value) = login::read_roblosecurity(&window) else {
            continue;
        };
        let value = Zeroizing::new(value);
        let Ok(cookie) = RobloxCookie::parse(&value) else {
            continue;
        };

        // The cookie is only validated once present: while it is not accepted (not signed in yet,
        // or session signed out), the window stays open.
        match api::authenticated_user(&state.roblox, cookie.expose()).await {
            Ok(user) => {
                let view = lock(&state.accounts).add(&alias, cookie)?;
                break lock(&state.accounts)
                    .set_identity(view.account.id, user.id, &user.name, &user.display_name)
                    .map_err(AppError::from);
            }
            Err(ApiError::InvalidCookie) => continue,
            Err(e) => break Err(e.into()),
        }
    };

    login::close_login_window(&window);
    outcome
}

/// Revalidates an account's cookie and refreshes its username. Errors out when the cookie has
/// expired.
#[tauri::command]
pub async fn account_revalidate(
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<AccountView, AppError> {
    let cookie = cookie_of(&state, id)?;
    let user = api::authenticated_user(&state.roblox, &cookie).await?;
    Ok(lock(&state.accounts).set_identity(id, user.id, &user.name, &user.display_name)?)
}

/// Updates an account's editable metadata (alias, notes, color, tags, group).
/// Touches neither the cookie nor the Roblox identity (username/userId).
#[tauri::command(async)]
pub fn account_update(
    state: State<'_, AppState>,
    id: Uuid,
    alias: String,
    notes: String,
    color: Option<String>,
    tags: Vec<String>,
    group: String,
) -> Result<AccountView, AppError> {
    Ok(lock(&state.accounts).update_meta(id, &alias, &notes, color.as_deref(), &tags, &group)?)
}

/// Changes the display order of the accounts. `order` is the list of ids in the wanted order.
#[tauri::command(async)]
pub fn accounts_reorder(state: State<'_, AppState>, order: Vec<Uuid>) -> Result<(), AppError> {
    Ok(lock(&state.accounts).reorder(&order)?)
}

#[tauri::command(async)]
pub fn account_remove(state: State<'_, AppState>, id: Uuid) -> Result<(), AppError> {
    Ok(lock(&state.accounts).remove(id)?)
}

#[tauri::command(async)]
pub fn vault_status(state: State<'_, AppState>) -> StoreStatus {
    lock(&state.accounts).status()
}
