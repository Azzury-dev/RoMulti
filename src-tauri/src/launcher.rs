//! Builds the launch URI. The network logic (ticket) lives in `roblox/`, the process creation in
//! `win/process.rs`; this module assembles the non-secret pieces.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::roblox::endpoints::{JoinTarget, place_launcher_url, player_uri};

/// Assembles the final `roblox-player:` URI. `ticket` is a secret: never log the result.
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

/// A plausible tracking id (16 digits). Not sensitive; no cryptographic randomness needed.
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
