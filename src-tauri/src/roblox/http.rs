//! Client HTTP unique de l'application.
//!
//! Garde-fou central : **aucune requête ne part vers un autre domaine que `*.roblox.com` ou
//! `*.rbxcdn.com`**. L'hôte est vérifié avant chaque envoi, et une politique de redirection
//! refuse toute redirection vers un hôte non autorisé. Les cookies ne sont jamais journalisés.

use std::sync::Arc;

use reqwest::{Client, Response, StatusCode, redirect};
use serde::de::DeserializeOwned;

use super::endpoints::is_allowed_host;

/// User-Agent proche d'un navigateur : certains endpoints Roblox filtrent les autres.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     Chrome/128.0.0.0 Safari/537.36";

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("hôte non autorisé (seuls *.roblox.com et *.rbxcdn.com le sont)")]
    DisallowedHost,
    #[error("réseau : {0}")]
    Network(String),
    #[error("réponse inattendue de Roblox (code {0})")]
    BadStatus(u16),
    #[error("réponse de Roblox illisible")]
    Decode,
}

#[derive(Clone)]
pub struct RobloxClient {
    client: Client,
}

impl RobloxClient {
    pub fn new() -> Result<Self, HttpError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .redirect(allowlist_redirect_policy())
            .build()
            .map_err(|e| HttpError::Network(e.to_string()))?;
        Ok(Self { client })
    }

    /// GET renvoyant du JSON. `cookie` : valeur brute de `.ROBLOSECURITY` si la requête est
    /// authentifiée.
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        cookie: Option<&str>,
    ) -> Result<T, HttpError> {
        check_url(url)?;
        let response = self
            .send_with_csrf(|csrf| {
                let req = self.client.get(url);
                add_common_headers(req, cookie, csrf)
            })
            .await?;
        read_json(url, response).await
    }

    /// POST authentifié renvoyant du JSON (gère le CSRF).
    pub async fn post_json<T: DeserializeOwned>(
        &self,
        url: &str,
        cookie: &str,
        body: serde_json::Value,
    ) -> Result<T, HttpError> {
        let response = self.post_csrf(url, Some(cookie), body).await?;
        read_json(url, response).await
    }

    /// POST authentifié avec corps JSON, en gérant le jeton CSRF (403 → relance). Renvoie la
    /// réponse brute : l'appelant peut lire un en-tête (ex. le ticket) ou le corps.
    pub async fn post_csrf(
        &self,
        url: &str,
        cookie: Option<&str>,
        body: serde_json::Value,
    ) -> Result<Response, HttpError> {
        check_url(url)?;
        let body = Arc::new(body);
        self.send_with_csrf(move |csrf| {
            let req = self.client.post(url).json(body.as_ref());
            add_common_headers(req, cookie, csrf)
        })
        .await
    }

    /// Envoie la requête ; si Roblox répond 403 avec un `x-csrf-token`, relance une fois avec ce
    /// jeton. Le jeton n'est pas mis en cache (il dépend de la session du compte).
    async fn send_with_csrf(
        &self,
        build: impl Fn(Option<&str>) -> reqwest::RequestBuilder,
    ) -> Result<Response, HttpError> {
        let first = self.send(build(None)).await?;
        if first.status() == StatusCode::FORBIDDEN
            && let Some(token) = first
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        {
            return self.send(build(Some(&token))).await;
        }
        Ok(first)
    }

    /// Vérifie l'hôte, puis exécute sur le client configuré (User-Agent, https_only, politique de
    /// redirection). L'hôte est revalidé ici, filet de sécurité en cas d'erreur de construction.
    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Response, HttpError> {
        let request = req.build().map_err(|e| HttpError::Network(e.to_string()))?;
        if !request.url().host_str().is_some_and(is_allowed_host) {
            return Err(HttpError::DisallowedHost);
        }
        self.client
            .execute(request)
            .await
            .map_err(|e| HttpError::Network(e.to_string()))
    }
}

fn add_common_headers(
    req: reqwest::RequestBuilder,
    cookie: Option<&str>,
    csrf: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut req = req
        .header("Origin", "https://www.roblox.com")
        .header("Referer", "https://www.roblox.com/")
        .header("Accept", "application/json, text/plain, */*");
    if let Some(cookie) = cookie {
        req = req.header("Cookie", format!(".ROBLOSECURITY={cookie}"));
    }
    if let Some(csrf) = csrf {
        req = req.header("x-csrf-token", csrf);
    }
    req
}

async fn read_json<T: DeserializeOwned>(url: &str, response: Response) -> Result<T, HttpError> {
    check_status(url, &response)?;
    response.json::<T>().await.map_err(|_| HttpError::Decode)
}

pub fn check_status(_url: &str, response: &Response) -> Result<(), HttpError> {
    let status = response.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(HttpError::BadStatus(status.as_u16()))
    }
}

fn check_url(url: &str) -> Result<(), HttpError> {
    match url::Url::parse(url) {
        Ok(parsed) if parsed.host_str().is_some_and(is_allowed_host) => Ok(()),
        _ => Err(HttpError::DisallowedHost),
    }
}

/// Suit les redirections uniquement vers des hôtes autorisés, sinon les arrête.
fn allowlist_redirect_policy() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("trop de redirections");
        }
        match attempt.url().host_str() {
            Some(host) if is_allowed_host(host) => attempt.follow(),
            _ => attempt.stop(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_url_blocks_other_domains() {
        assert!(check_url("https://auth.roblox.com/v1/client-assertion").is_ok());
        assert!(matches!(
            check_url("https://evil.com/x"),
            Err(HttpError::DisallowedHost)
        ));
        assert!(matches!(
            check_url("https://auth.roblox.com.evil.com/x"),
            Err(HttpError::DisallowedHost)
        ));
        assert!(matches!(
            check_url("pas une url"),
            Err(HttpError::DisallowedHost)
        ));
    }

    #[test]
    fn client_builds() {
        assert!(RobloxClient::new().is_ok());
    }
}
