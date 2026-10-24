//! Obtention du ticket d'authentification à partir du cookie `.ROBLOSECURITY`.
//!
//! C'est exactement le flux du bouton « Jouer » du site roblox.com :
//!   1. `GET /v1/client-assertion` (avec le cookie) → `clientAssertion` ;
//!   2. `POST /v1/authentication-ticket/` (cookie + jeton CSRF + `clientAssertion`) → le ticket,
//!      renvoyé dans l'en-tête `rbx-authentication-ticket`.
//!
//! Le ticket est un jeton de connexion à usage unique, aussi sensible que le cookie : il est
//! renvoyé dans un `Zeroizing<String>` et n'est jamais journalisé.

use serde::Deserialize;
use zeroize::Zeroizing;

use super::endpoints::{AUTH_TICKET_URL, CLIENT_ASSERTION_URL};
use super::http::{HttpError, RobloxClient, check_status};

const TICKET_HEADER: &str = "rbx-authentication-ticket";

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("Roblox n'a pas renvoyé de clientAssertion (cookie expiré ?)")]
    NoClientAssertion,
    #[error("Roblox n'a pas renvoyé de ticket (cookie expiré ou invalide ?)")]
    NoTicket,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientAssertion {
    client_assertion: Option<String>,
}

pub async fn fetch_auth_ticket(
    client: &RobloxClient,
    cookie: &str,
) -> Result<Zeroizing<String>, AuthError> {
    let assertion: ClientAssertion = client.get_json(CLIENT_ASSERTION_URL, Some(cookie)).await?;
    let assertion = assertion
        .client_assertion
        .filter(|s| !s.is_empty())
        .ok_or(AuthError::NoClientAssertion)?;

    let response = client
        .post_csrf(
            AUTH_TICKET_URL,
            Some(cookie),
            serde_json::json!({ "clientAssertion": assertion }),
        )
        .await?;
    check_status(AUTH_TICKET_URL, &response)?;

    let ticket = response
        .headers()
        .get(TICKET_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(|t| Zeroizing::new(t.trim().to_owned()))
        .filter(|t| !t.is_empty())
        .ok_or(AuthError::NoTicket)?;
    Ok(ticket)
}
