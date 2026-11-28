//! Roblox accounts: metadata (plain text, no secret) and cookies (encrypted in the vault).

pub mod secret;
pub mod store;
mod vault;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MAX_ALIAS_CHARS: usize = 64;
const MAX_TAGS: usize = 12;
const MAX_TAG_CHARS: usize = 24;
const MAX_GROUP_CHARS: usize = 48;
const MAX_NOTES_CHARS: usize = 2000;

/// Allowed category colors. Only a stable key is stored (never a free-form CSS value): the
/// frontend renders it through a CSS class, so no arbitrary style can be injected.
pub const ACCOUNT_COLORS: &[&str] = &[
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "gray",
];

/// Metadata of an account, written as-is into `accounts.json`. Holds no secret: the cookie lives
/// in the vault, indexed by `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Internal id (the only thing the frontend ever handles).
    pub id: Uuid,
    pub alias: String,
    /// Filled in when the cookie is validated.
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
    /// Free-form group used to organize the display (empty = none).
    #[serde(default)]
    pub group: String,
    /// Unix seconds.
    pub created_at: u64,
}

/// What the frontend receives for an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    #[serde(flatten)]
    pub account: Account,
    /// False when the cookie is missing from the vault (unreadable vault, or interrupted write).
    pub has_cookie: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the alias is longer than {MAX_ALIAS_CHARS} characters")]
pub struct AliasTooLong;

/// Alias typed by the user; empty becomes "Account N".
pub fn normalize_alias(input: &str, position: usize) -> Result<String, AliasTooLong> {
    let alias = input.trim();
    if alias.is_empty() {
        return Ok(format!("Account {position}"));
    }
    if alias.chars().count() > MAX_ALIAS_CHARS {
        return Err(AliasTooLong);
    }
    Ok(alias.to_string())
}

/// Keeps the color key only when it belongs to the known palette (otherwise: none).
pub fn normalize_color(input: Option<&str>) -> Option<String> {
    let color = input.map(str::trim).filter(|c| !c.is_empty())?;
    ACCOUNT_COLORS
        .iter()
        .find(|c| c.eq_ignore_ascii_case(color))
        .map(|c| (*c).to_string())
}

/// Cleans up the tags: empty ones dropped, length bounded, duplicates (case-insensitive) removed,
/// count capped.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag: String = tag.trim().chars().take(MAX_TAG_CHARS).collect();
        if tag.is_empty() || out.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_TAGS {
            break;
        }
    }
    out
}

pub fn normalize_group(input: &str) -> String {
    input.trim().chars().take(MAX_GROUP_CHARS).collect()
}

pub fn normalize_notes(input: &str) -> String {
    input.chars().take(MAX_NOTES_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_normalization() {
        assert_eq!(normalize_alias("  Tester 1 ", 1).unwrap(), "Tester 1");
        assert_eq!(normalize_alias("   ", 3).unwrap(), "Account 3");
        // Multi-byte characters: the limit counts characters, not bytes.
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
        assert_eq!(account.group, "");
    }

    #[test]
    fn color_must_be_in_the_palette() {
        assert_eq!(normalize_color(Some("blue")), Some("blue".to_string()));
        assert_eq!(normalize_color(Some("BLUE")), Some("blue".to_string()));
        assert_eq!(normalize_color(Some("  green ")), Some("green".to_string()));
        assert_eq!(normalize_color(Some("")), None);
        assert_eq!(normalize_color(None), None);
        // A free-form value is rejected: no CSS injection is possible through this field.
        assert_eq!(normalize_color(Some("#fff; url(evil)")), None);
        assert_eq!(normalize_color(Some("rebeccapurple")), None);
    }

    #[test]
    fn tags_are_trimmed_deduped_and_capped() {
        let tags = normalize_tags(&[
            " alt ".into(),
            "Alt".into(), // case-insensitive duplicate
            "".into(),
            "   ".into(),
            "test".into(),
        ]);
        assert_eq!(tags, vec!["alt".to_string(), "test".to_string()]);

        let many: Vec<String> = (0..50).map(|i| format!("t{i}")).collect();
        assert_eq!(normalize_tags(&many).len(), MAX_TAGS);
    }

    #[test]
    fn group_and_notes_are_bounded() {
        assert_eq!(normalize_group("  Alts  "), "Alts");
        assert_eq!(
            normalize_group(&"g".repeat(100)).chars().count(),
            MAX_GROUP_CHARS
        );
        assert_eq!(
            normalize_notes(&"n".repeat(5000)).chars().count(),
            MAX_NOTES_CHARS
        );
    }
}
