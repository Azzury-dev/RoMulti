//! Comptes Roblox : métadonnées (en clair, sans secret) et cookies (chiffrés dans le coffre).

pub mod secret;
pub mod store;
mod vault;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MAX_ALIAS_CHARS: usize = 64;

/// Métadonnées d'un compte, écrites telles quelles dans `accounts.json`. Ne contient aucun
/// secret : le cookie est dans le coffre, indexé par `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Identifiant interne (le frontend ne manipule que lui).
    pub id: Uuid,
    pub alias: String,
    /// Renseignés à la validation du cookie (étape 3).
    #[serde(default)]
    pub user_id: Option<u64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Secondes Unix.
    pub created_at: u64,
}

/// Ce que le frontend reçoit pour un compte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    #[serde(flatten)]
    pub account: Account,
    /// Faux si le cookie manque dans le coffre (coffre illisible ou écriture interrompue).
    pub has_cookie: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("l'alias dépasse {MAX_ALIAS_CHARS} caractères")]
pub struct AliasTooLong;

/// Alias saisi par l'utilisateur ; vide : « Compte N ».
pub fn normalize_alias(input: &str, position: usize) -> Result<String, AliasTooLong> {
    let alias = input.trim();
    if alias.is_empty() {
        return Ok(format!("Compte {position}"));
    }
    if alias.chars().count() > MAX_ALIAS_CHARS {
        return Err(AliasTooLong);
    }
    Ok(alias.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_normalization() {
        assert_eq!(normalize_alias("  Testeur 1 ", 1).unwrap(), "Testeur 1");
        assert_eq!(normalize_alias("   ", 3).unwrap(), "Compte 3");
        assert_eq!(
            normalize_alias(&"é".repeat(64), 1).unwrap().chars().count(),
            64
        );
        assert_eq!(normalize_alias(&"é".repeat(65), 1), Err(AliasTooLong));
    }

    #[test]
    fn old_files_without_optional_fields_still_load() {
        let account: Account = serde_json::from_str(
            r#"{ "id": "67e55044-10b1-426f-9247-bb680e5fe0c8", "alias": "A", "createdAt": 1 }"#,
        )
        .unwrap();
        assert!(account.tags.is_empty());
        assert_eq!(account.user_id, None);
    }
}
