//! Erreur renvoyée au frontend par les commandes. Elle est sérialisée en simple message : aucun
//! des messages sources ne contient de secret (vérifié par les tests de chaque module).

use serde::{Serialize, Serializer};

use crate::accounts::secret::CookieError;
use crate::accounts::store::StoreError;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Cookie refusé : {0}")]
    Cookie(#[from] CookieError),
    #[error("Stockage des comptes : {0}")]
    Store(#[from] StoreError),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
