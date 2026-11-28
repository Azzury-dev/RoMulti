//! Error returned to the frontend by the commands. It is serialized as a plain message: none of
//! the source messages contains a secret (checked by each module's tests).

use serde::{Serialize, Serializer};

use crate::accounts::secret::CookieError;
use crate::accounts::store::StoreError;
use crate::instances::InstanceError;
use crate::links::ParseError;
use crate::login::LoginError;
use crate::roblox::api::ApiError;
use crate::roblox::auth::AuthError;
use crate::roblox::client_locator::LocateError;
use crate::roblox::client_version::ClientCheckError;
use crate::roblox::http::HttpError;
use crate::win::process::LaunchError;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Cookie rejected: {0}")]
    Cookie(#[from] CookieError),
    #[error("Account storage: {0}")]
    Store(#[from] StoreError),
    #[error("Link: {0}")]
    Link(#[from] ParseError),
    #[error("Authentication: {0}")]
    Auth(#[from] AuthError),
    #[error("{0}")]
    Api(#[from] ApiError),
    #[error("Network: {0}")]
    Http(#[from] HttpError),
    #[error("{0}")]
    Locate(#[from] LocateError),
    #[error("{0}")]
    ClientCheck(#[from] ClientCheckError),
    #[error("{0}")]
    Launch(#[from] LaunchError),
    #[error("Instance: {0}")]
    Instance(#[from] InstanceError),
    #[error("Login: {0}")]
    Login(#[from] LoginError),
    #[error("Settings: {0}")]
    Settings(String),
    #[error("Add an account with a valid cookie first in order to resolve a share link.")]
    NoAccountForResolve,
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
