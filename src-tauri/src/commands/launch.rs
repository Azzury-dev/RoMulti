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
use crate::roblox::{api, auth, client_locator};
use crate::win::process;

fn lock(store: &Mutex<AccountStore>) -> MutexGuard<'_, AccountStore> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Résultat de l'analyse d'un lien : prêt à être affiché, puis repassé tel quel à `launch`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLink {
    pub target: JoinTarget,
    pub place_id: Option<u64>,
    pub server_type: String,
    pub game_name: Option<String>,
}

/// Analyse le lien collé et, si besoin, le résout via l'API (liens de partage). Renvoie aussi le
/// nom du jeu pour affichage avant lancement.
#[tauri::command]
pub async fn link_resolve(
    state: State<'_, AppState>,
    input: String,
) -> Result<ResolvedLink, AppError> {
    let target = match links::parse(&input)? {
        ParsedLink::Target(target) => target,
        ParsedLink::ShareCode(code) => {
            // La résolution d'un lien de partage nécessite une session : on utilise un compte.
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

/// Lance un compte dans la cible indiquée : ticket d'authentification, puis démarrage du client.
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

    let ticket = auth::fetch_auth_ticket(&state.roblox, &cookie).await?;
    let exe = client_locator::locate(client_path.as_deref())?;
    let uri = build_launch_uri(&ticket, &target, &locale);
    let pid = process::launch_player(&exe, &uri)?;

    Ok(LaunchResult { account_id, pid })
}
