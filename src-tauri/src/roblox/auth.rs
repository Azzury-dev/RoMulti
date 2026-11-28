//! Obtains the authentication ticket from the `.ROBLOSECURITY` cookie.
//!
//! This is exactly the flow behind the "Play" button on roblox.com:
//!   1. `GET /v1/client-assertion` (with the cookie) -> `clientAssertion`;
//!   2. `POST /v1/authentication-ticket/` (cookie + CSRF token + `clientAssertion`) -> the
//!      ticket, returned in the `rbx-authentication-ticket` header.
//!
//! The ticket is a single-use login token, as sensitive as the cookie: it is returned inside a
//! `Zeroizing<String>` and is never logged.

use serde::Deserialize;
use zeroize::Zeroizing;

use super::endpoints::{AUTH_TICKET_URL, CLIENT_ASSERTION_URL};
use super::http::{HttpError, RobloxClient, check_status};

const TICKET_HEADER: &str = "rbx-authentication-ticket";

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("Roblox returned no clientAssertion (expired cookie?)")]
    NoClientAssertion,
    #[error("Roblox returned no ticket (expired or invalid cookie?)")]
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
