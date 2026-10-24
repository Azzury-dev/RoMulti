//! Construction de l'URI de lancement. La logique réseau (ticket) est dans `roblox/`, la création
//! du process dans `win/process.rs` ; ce module assemble les morceaux non secrets.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::roblox::endpoints::{JoinTarget, place_launcher_url, player_uri};

/// Assemble l'URI `roblox-player:` finale. `ticket` est secret : ne pas journaliser le résultat.
pub fn build_launch_uri(ticket: &str, target: &JoinTarget, locale: &str) -> String {
    let browser_tracker_id = browser_tracker_id();
    let launch_time = now_ms();
    let launcher_url = place_launcher_url(target, browser_tracker_id);
    player_uri(
        ticket,
        &launcher_url,
        browser_tracker_id,
        launch_time,
        locale,
    )
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Identifiant de suivi plausible (16 chiffres). Non sensible ; pas besoin d'aléa cryptographique.
fn browser_tracker_id() -> u64 {
    let nanos = now_ms() as u64;
    1_000_000_000_000_000 + (nanos.wrapping_mul(2_654_435_761) % 9_000_000_000_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_is_well_formed_and_hides_nothing_unexpected() {
        let target = JoinTarget::PrivateServer {
            place_id: 123,
            link_code: "CODE".into(),
        };
        let uri = build_launch_uri("TICKET", &target, "fr_fr");
        assert!(uri.starts_with("roblox-player:1+launchmode:play+gameinfo:TICKET+"));
        assert!(uri.contains("robloxLocale:fr_fr"));
        assert!(uri.contains("placelauncherurl:https%3A%2F%2Fwww.roblox.com"));
    }

    #[test]
    fn browser_tracker_id_has_16_digits() {
        let id = browser_tracker_id();
        assert_eq!(id.to_string().len(), 16);
    }
}
