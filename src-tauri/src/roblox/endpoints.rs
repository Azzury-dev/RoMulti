//! **Le seul endroit du code qui contient des URLs Roblox.**
//!
//! Tout est en fonctions pures et testées : la construction de l'URL PlaceLauncher et de l'URI
//! `roblox-player:` ne fait aucune requête réseau et ne touche à aucun secret. Ces formats
//! évoluent côté Roblox ; les regrouper ici permet de les corriger à un seul endroit.

use serde::{Deserialize, Serialize};

/// Hôtes autorisés pour toute requête sortante (voir `roblox/http.rs`).
pub const ALLOWED_HOST_SUFFIXES: &[&str] = &[".roblox.com", ".rbxcdn.com"];
pub const ALLOWED_HOSTS_EXACT: &[&str] = &["roblox.com", "rbxcdn.com"];

pub const CLIENT_ASSERTION_URL: &str = "https://auth.roblox.com/v1/client-assertion";
// Barre finale : c'est le chemin exact servi par Roblox (évite une redirection 308 sur le POST).
pub const AUTH_TICKET_URL: &str = "https://auth.roblox.com/v1/authentication-ticket/";
pub const AUTHENTICATED_USER_URL: &str = "https://users.roblox.com/v1/users/authenticated";
pub const RESOLVE_SHARE_LINK_URL: &str = "https://apis.roblox.com/sharelinks/v1/resolve-link";
const PLACE_LAUNCHER_URL: &str = "https://www.roblox.com/Game/PlaceLauncher.ashx";

/// `GET games.roblox.com/v1/games?universeIds=<id>` → nom du jeu, rootPlaceId.
pub fn games_by_universe_url(universe_id: u64) -> String {
    format!("https://games.roblox.com/v1/games?universeIds={universe_id}")
}

/// `GET apis.roblox.com/universes/v1/places/<placeId>/universe` → universeId d'un placeId.
pub fn universe_from_place_url(place_id: u64) -> String {
    format!("https://apis.roblox.com/universes/v1/places/{place_id}/universe")
}

/// Ce dans quoi un compte va être lancé. Sérialisable : calculé par `link_resolve`, renvoyé au
/// frontend pour affichage, puis repassé tel quel à `launch`. Ne contient aucun secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum JoinTarget {
    /// Serveur public au hasard.
    PublicRandom { place_id: u64 },
    /// Serveur précis (JobId / DataModel.JobId).
    SpecificServer { place_id: u64, job_id: String },
    /// Serveur privé, via son code de lien.
    PrivateServer { place_id: u64, link_code: String },
    /// Rejoindre un joueur.
    FollowUser { user_id: u64 },
}

impl JoinTarget {
    pub fn place_id(&self) -> Option<u64> {
        match self {
            JoinTarget::PublicRandom { place_id }
            | JoinTarget::SpecificServer { place_id, .. }
            | JoinTarget::PrivateServer { place_id, .. } => Some(*place_id),
            JoinTarget::FollowUser { .. } => None,
        }
    }

    /// Libellé court pour l'interface.
    pub fn server_type(&self) -> &'static str {
        match self {
            JoinTarget::PublicRandom { .. } => "Serveur public (au hasard)",
            JoinTarget::SpecificServer { .. } => "Serveur précis (JobId)",
            JoinTarget::PrivateServer { .. } => "Serveur privé",
            JoinTarget::FollowUser { .. } => "Rejoindre un joueur",
        }
    }
}

/// URL PlaceLauncher à placer (encodée) dans l'URI `roblox-player:`.
pub fn place_launcher_url(target: &JoinTarget, browser_tracker_id: u64) -> String {
    let base = PLACE_LAUNCHER_URL;
    match target {
        JoinTarget::PublicRandom { place_id } => format!(
            "{base}?request=RequestGame&browserTrackerId={browser_tracker_id}\
             &placeId={place_id}&isPlayTogetherGame=false"
        ),
        JoinTarget::SpecificServer { place_id, job_id } => format!(
            "{base}?request=RequestGameJob&browserTrackerId={browser_tracker_id}\
             &placeId={place_id}&gameId={job_id}&isPlayTogetherGame=false"
        ),
        JoinTarget::PrivateServer {
            place_id,
            link_code,
        } => format!(
            "{base}?request=RequestPrivateGame&browserTrackerId={browser_tracker_id}\
             &placeId={place_id}&linkCode={link_code}"
        ),
        JoinTarget::FollowUser { user_id } => format!(
            "{base}?request=RequestFollowUser&browserTrackerId={browser_tracker_id}\
             &userId={user_id}"
        ),
    }
}

/// URI `roblox-player:` passée au client. `ticket` est un secret (jeton de connexion à usage
/// unique) : ne jamais journaliser la chaîne renvoyée en entier.
pub fn player_uri(
    ticket: &str,
    launcher_url: &str,
    browser_tracker_id: u64,
    launch_time_ms: u128,
    locale: &str,
) -> String {
    let encoded = percent_encode_all(launcher_url);
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{launch_time_ms}\
         +placelauncherurl:{encoded}+browsertrackerid:{browser_tracker_id}\
         +robloxLocale:{locale}+gameLocale:{locale}+channel:"
    )
}

/// Encode tout sauf les caractères non réservés (RFC 3986), comme `encodeURIComponent`.
fn percent_encode_all(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Hôte autorisé pour une requête sortante ? (insensible à la casse)
pub fn is_allowed_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ALLOWED_HOSTS_EXACT.contains(&host.as_str())
        || ALLOWED_HOST_SUFFIXES
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_allowlist() {
        for ok in [
            "auth.roblox.com",
            "www.roblox.com",
            "apis.roblox.com",
            "t0.rbxcdn.com",
            "roblox.com",
            "AUTH.ROBLOX.COM",
            "www.roblox.com.", // point final (FQDN)
        ] {
            assert!(is_allowed_host(ok), "{ok} devrait être autorisé");
        }
        for bad in [
            "roblox.com.evil.com",
            "evilroblox.com",
            "notroblox.com",
            "rbxcdn.com.attacker.net",
            "localhost",
            "example.com",
            "roblox.com.br", // domaine distinct, pas un sous-domaine
        ] {
            assert!(!is_allowed_host(bad), "{bad} ne devrait pas être autorisé");
        }
    }

    #[test]
    fn public_launcher_url() {
        let url = place_launcher_url(&JoinTarget::PublicRandom { place_id: 123 }, 42);
        assert!(url.contains("request=RequestGame&"));
        assert!(url.contains("placeId=123"));
    }

    #[test]
    fn specific_server_launcher_url() {
        let url = place_launcher_url(
            &JoinTarget::SpecificServer {
                place_id: 123,
                job_id: "abc-def".into(),
            },
            42,
        );
        assert!(url.contains("request=RequestGameJob"));
        assert!(url.contains("gameId=abc-def"));
    }

    #[test]
    fn private_server_launcher_url() {
        let url = place_launcher_url(
            &JoinTarget::PrivateServer {
                place_id: 55,
                link_code: "XYZ123".into(),
            },
            7,
        );
        assert!(url.contains("request=RequestPrivateGame"));
        assert!(url.contains("placeId=55"));
        assert!(url.contains("linkCode=XYZ123"));
    }

    #[test]
    fn follow_user_launcher_url() {
        let url = place_launcher_url(&JoinTarget::FollowUser { user_id: 999 }, 1);
        assert!(url.contains("request=RequestFollowUser"));
        assert!(url.contains("userId=999"));
    }

    #[test]
    fn player_uri_embeds_ticket_raw_and_encodes_launcher() {
        let launcher = place_launcher_url(&JoinTarget::PublicRandom { place_id: 123 }, 42);
        let uri = player_uri("TICKET-VALUE", &launcher, 42, 1700000000000, "en_us");
        assert!(uri.starts_with("roblox-player:1+launchmode:play+gameinfo:TICKET-VALUE+"));
        // L'URL imbriquée est encodée : plus de "://" ni de "&" bruts.
        assert!(uri.contains("placelauncherurl:https%3A%2F%2Fwww.roblox.com"));
        assert!(!uri.contains("PlaceLauncher.ashx?"));
        assert!(uri.contains("robloxLocale:en_us"));
        assert!(uri.ends_with("+channel:"));
    }

    #[test]
    fn percent_encoding_matches_encodeuricomponent() {
        assert_eq!(percent_encode_all("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(percent_encode_all("ABC-_.~123"), "ABC-_.~123");
        assert_eq!(percent_encode_all("/"), "%2F");
    }

    #[test]
    fn target_metadata() {
        assert_eq!(
            JoinTarget::PrivateServer {
                place_id: 1,
                link_code: "x".into()
            }
            .place_id(),
            Some(1)
        );
        assert_eq!(JoinTarget::FollowUser { user_id: 1 }.place_id(), None);
    }
}
