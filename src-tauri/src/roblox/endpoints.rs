//! **The only place in the code that holds Roblox URLs.**
//!
//! Everything here is pure and tested: building the PlaceLauncher URL and the `roblox-player:`
//! URI makes no network request and touches no secret. These formats change on Roblox's side;
//! keeping them together means they can be fixed in one place.

use serde::{Deserialize, Serialize};

/// Hosts allowed for any outgoing request (see `roblox/http.rs`).
pub const ALLOWED_HOST_SUFFIXES: &[&str] = &[".roblox.com", ".rbxcdn.com"];
pub const ALLOWED_HOSTS_EXACT: &[&str] = &["roblox.com", "rbxcdn.com"];

pub const CLIENT_ASSERTION_URL: &str = "https://auth.roblox.com/v1/client-assertion";
// Trailing slash: that is the exact path Roblox serves (it avoids a 308 redirect on the POST).
pub const AUTH_TICKET_URL: &str = "https://auth.roblox.com/v1/authentication-ticket/";
pub const AUTHENTICATED_USER_URL: &str = "https://users.roblox.com/v1/users/authenticated";
pub const RESOLVE_SHARE_LINK_URL: &str = "https://apis.roblox.com/sharelinks/v1/resolve-link";
/// Current Windows client version, the one every client compares its own version to at startup.
pub const CLIENT_VERSION_URL: &str =
    "https://clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer";
const PLACE_LAUNCHER_URL: &str = "https://www.roblox.com/Game/PlaceLauncher.ashx";

/// `GET games.roblox.com/v1/games?universeIds=<id>` -> game name, rootPlaceId.
pub fn games_by_universe_url(universe_id: u64) -> String {
    format!("https://games.roblox.com/v1/games?universeIds={universe_id}")
}

/// `GET apis.roblox.com/universes/v1/places/<placeId>/universe` -> universeId of a placeId.
pub fn universe_from_place_url(place_id: u64) -> String {
    format!("https://apis.roblox.com/universes/v1/places/{place_id}/universe")
}

/// What an account is going to be launched into. Serializable: computed by `link_resolve`,
/// returned to the frontend for display, then passed back as-is to `launch`. Holds no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum JoinTarget {
    /// A random public server.
    PublicRandom { place_id: u64 },
    /// A specific server (JobId / DataModel.JobId).
    SpecificServer { place_id: u64, job_id: String },
    /// A private server, through its link code.
    PrivateServer { place_id: u64, link_code: String },
    /// Join a player.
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

    /// Short label for the UI.
    pub fn server_type(&self) -> &'static str {
        match self {
            JoinTarget::PublicRandom { .. } => "Public server (random)",
            JoinTarget::SpecificServer { .. } => "Specific server (JobId)",
            JoinTarget::PrivateServer { .. } => "Private server",
            JoinTarget::FollowUser { .. } => "Join a player",
        }
    }
}

/// The PlaceLauncher URL to embed (encoded) in the `roblox-player:` URI.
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

/// The `roblox-player:` URI passed to the client. `ticket` is a secret (a single-use login
/// token): never log the whole returned string.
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

/// Encodes everything but the unreserved characters (RFC 3986), like `encodeURIComponent`.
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

/// Is this host allowed for an outgoing request? (case-insensitive)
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
            "www.roblox.com.", // trailing dot (FQDN)
        ] {
            assert!(is_allowed_host(ok), "{ok} should be allowed");
        }
        for bad in [
            "roblox.com.evil.com",
            "evilroblox.com",
            "notroblox.com",
            "rbxcdn.com.attacker.net",
            "localhost",
            "example.com",
            "roblox.com.br", // a distinct domain, not a subdomain
        ] {
            assert!(!is_allowed_host(bad), "{bad} should not be allowed");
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
        // The nested URL is encoded: no raw "://" nor "&" left.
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
