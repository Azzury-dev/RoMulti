//! Appels API Roblox non sensibles : validation du cookie (utilisateur connecté), résolution
//! d'un lien de partage, et nom d'un jeu (pour l'affichage avant lancement).

use serde::Deserialize;

use super::endpoints::{
    AUTHENTICATED_USER_URL, RESOLVE_SHARE_LINK_URL, games_by_universe_url, universe_from_place_url,
};
use super::http::{HttpError, RobloxClient};

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("cookie invalide ou expiré")]
    InvalidCookie,
    #[error("lien de partage invalide ou expiré")]
    InvalidShareLink,
    #[error("jeu introuvable pour ce lien")]
    GameNotFound,
}

/// Compte renvoyé par `users/authenticated`. Sert à valider un cookie et à récupérer le pseudo.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticatedUser {
    pub id: u64,
    pub name: String,
    pub display_name: String,
}

/// Valide le cookie et renvoie l'utilisateur connecté. 401 → cookie invalide.
pub async fn authenticated_user(
    client: &RobloxClient,
    cookie: &str,
) -> Result<AuthenticatedUser, ApiError> {
    match client
        .get_json::<AuthenticatedUser>(AUTHENTICATED_USER_URL, Some(cookie))
        .await
    {
        Ok(user) => Ok(user),
        Err(HttpError::BadStatus(401)) => Err(ApiError::InvalidCookie),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolveLinkResponse {
    private_server_invite_data: Option<PrivateServerInvite>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrivateServerInvite {
    status: String,
    universe_id: Option<u64>,
    link_code: Option<String>,
}

/// Résout un lien de partage `share?code=...&type=Server` en (placeId, linkCode).
pub async fn resolve_share_link(
    client: &RobloxClient,
    cookie: &str,
    code: &str,
) -> Result<(u64, String), ApiError> {
    let resolution: ResolveLinkResponse = client
        .post_json(
            RESOLVE_SHARE_LINK_URL,
            cookie,
            serde_json::json!({ "linkId": code, "linkType": "Server" }),
        )
        .await?;
    let invite = resolution
        .private_server_invite_data
        .filter(|i| i.status.eq_ignore_ascii_case("Valid"))
        .ok_or(ApiError::InvalidShareLink)?;
    let (universe_id, link_code) = invite
        .universe_id
        .zip(invite.link_code.filter(|c| !c.is_empty()))
        .ok_or(ApiError::InvalidShareLink)?;
    let place_id = root_place_id(client, universe_id).await?;
    Ok((place_id, link_code))
}

#[derive(Deserialize)]
struct UniverseResponse {
    #[serde(rename = "universeId")]
    universe_id: Option<u64>,
}

#[derive(Deserialize)]
struct GamesResponse {
    data: Vec<GameInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameInfo {
    name: Option<String>,
    root_place_id: Option<u64>,
}

async fn root_place_id(client: &RobloxClient, universe_id: u64) -> Result<u64, ApiError> {
    let games: GamesResponse = client
        .get_json(&games_by_universe_url(universe_id), None)
        .await?;
    games
        .data
        .into_iter()
        .find_map(|g| g.root_place_id)
        .ok_or(ApiError::GameNotFound)
}

/// Nom du jeu pour un placeId (affichage avant lancement). `None` si indisponible : non bloquant.
pub async fn game_name(client: &RobloxClient, place_id: u64) -> Option<String> {
    let universe: UniverseResponse = client
        .get_json(&universe_from_place_url(place_id), None)
        .await
        .ok()?;
    let games: GamesResponse = client
        .get_json(&games_by_universe_url(universe.universe_id?), None)
        .await
        .ok()?;
    games.data.into_iter().find_map(|g| g.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Teste le vrai chemin réseau (TLS vers Roblox, liste blanche, parsing JSON) sur un jeu
    /// public connu — aucun cookie requis. Ignoré par défaut : `cargo test -- --ignored`.
    #[test]
    #[ignore = "réseau : nécessite une connexion à roblox.com"]
    fn game_name_of_a_public_place() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let name = rt.block_on(async {
            let client = RobloxClient::new().unwrap();
            // 606849621 = Jailbreak.
            game_name(&client, 606849621).await
        });
        println!("nom du jeu : {name:?}");
        assert!(name.is_some_and(|n| !n.is_empty()));
    }

    /// Vérifie que la liste blanche bloque réellement un hôte non autorisé au niveau réseau.
    #[test]
    #[ignore = "réseau"]
    fn disallowed_host_is_blocked() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result: Result<serde_json::Value, _> = rt.block_on(async {
            let client = RobloxClient::new().unwrap();
            client.get_json("https://example.com/", None).await
        });
        assert!(matches!(result, Err(HttpError::DisallowedHost)));
    }
}
