//! Erreur renvoyée au frontend par les commandes. Elle est sérialisée en simple message : aucun
//! des messages sources ne contient de secret (vérifié par les tests de chaque module).

use serde::{Serialize, Serializer};

use crate::accounts::secret::CookieError;
use crate::accounts::store::StoreError;
use crate::links::ParseError;
use crate::roblox::api::ApiError;
use crate::roblox::auth::AuthError;
use crate::roblox::client_locator::NotFound;
use crate::roblox::http::HttpError;
use crate::win::process::LaunchError;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Cookie refusé : {0}")]
    Cookie(#[from] CookieError),
    #[error("Stockage des comptes : {0}")]
    Store(#[from] StoreError),
    #[error("Lien : {0}")]
    Link(#[from] ParseError),
    #[error("Authentification : {0}")]
    Auth(#[from] AuthError),
    #[error("{0}")]
    Api(#[from] ApiError),
    #[error("Réseau : {0}")]
    Http(#[from] HttpError),
    #[error("{0}")]
    Locate(#[from] NotFound),
    #[error("{0}")]
    Launch(#[from] LaunchError),
    #[error("Ajoutez d'abord un compte avec un cookie valide pour résoudre un lien de partage.")]
    NoAccountForResolve,
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
