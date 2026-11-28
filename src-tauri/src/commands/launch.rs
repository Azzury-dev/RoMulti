use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::State;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::AppState;
use crate::accounts::store::AccountStore;
use crate::error::AppError;
use crate::launcher::build_launch_uri;
use crate::links::{self, ParsedLink};
use crate::roblox::endpoints::JoinTarget;
use crate::roblox::{api, auth, client_locator, client_version};
use crate::win::process;

fn lock(store: &Mutex<AccountStore>) -> MutexGuard<'_, AccountStore> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Result of parsing a link: ready to display, then passed back as-is to `launch`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLink {
    pub target: JoinTarget,
    pub place_id: Option<u64>,
    pub server_type: String,
    pub game_name: Option<String>,
}

/// Parses the pasted link and, when needed, resolves it through the API (share links). Also
/// returns the game name, for display before launching.
#[tauri::command]
pub async fn link_resolve(
    state: State<'_, AppState>,
    input: String,
) -> Result<ResolvedLink, AppError> {
    let target = match links::parse(&input)? {
        ParsedLink::Target(target) => target,
        ParsedLink::ShareCode(code) => {
            // Resolving a share link requires a session: we use one of the accounts.
            let account_id = lock(&state.accounts)
                .first_account_with_cookie()
                .ok_or(AppError::NoAccountForResolve)?;
            let cookie = lock(&state.accounts)
                .with_cookie(account_id, |c| Zeroizing::new(c.expose().to_string()))?;
            let (place_id, link_code) =
                api::resolve_share_link(&state.roblox, &cookie, &code).await?;
            JoinTarget::PrivateServer {
                place_id,
                link_code,
            }
        }
    };

    let game_name = match target.place_id() {
        Some(place_id) => api::game_name(&state.roblox, place_id).await,
        None => None,
    };

    Ok(ResolvedLink {
        place_id: target.place_id(),
        server_type: target.server_type().to_string(),
        game_name,
        target,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub account_id: Uuid,
    pub pid: u32,
}

/// Launches an account into the given target: authentication ticket, then client startup.
#[tauri::command]
pub async fn launch(
    state: State<'_, AppState>,
    account_id: Uuid,
    target: JoinTarget,
) -> Result<LaunchResult, AppError> {
    let cookie = lock(&state.accounts)
        .with_cookie(account_id, |c| Zeroizing::new(c.expose().to_string()))?;

    let (client_path, locale) = {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        (settings.client_path.clone(), settings.locale.clone())
    };

    // Checked before asking for the ticket: an outdated client would only start the installer.
    let exe = locate_checked(&state, client_path.as_deref()).await?;
    let ticket = auth::fetch_auth_ticket(&state.roblox, &cookie).await?;
    let uri = build_launch_uri(&ticket, &target, &locale);
    let pid = process::launch_player(&exe, &uri)?;

    // Remember the PID -> account link for the instances view (in memory, for this session).
    let alias = lock(&state.accounts)
        .list()
        .into_iter()
        .find(|v| v.account.id == account_id)
        .map(|v| v.account.alias);
    state.instances.record(
        pid,
        account_id,
        alias.unwrap_or_default(),
        target.place_id(),
    );

    Ok(LaunchResult { account_id, pid })
}

/// Check only, launching nothing: "Launch all" calls it once before the batch, so it can stop
/// right away instead of failing account by account.
#[tauri::command]
pub async fn client_check(state: State<'_, AppState>) -> Result<(), AppError> {
    let client_path = state
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .client_path
        .clone();
    locate_checked(&state, client_path.as_deref()).await?;
    Ok(())
}

/// Locates the client and checks that it can be launched. With a path forced in the options, its
/// version is not compared to the current one: the user picks their own executable. Detecting a
/// running installer stays active in every case.
async fn locate_checked(state: &AppState, client_path: Option<&str>) -> Result<PathBuf, AppError> {
    let exe = client_locator::locate(client_path)?;
    let compare_version = client_path.is_none_or(|p| p.trim().is_empty());
    client_version::check_ready(&state.roblox, &exe, compare_version).await?;
    Ok(exe)
}
