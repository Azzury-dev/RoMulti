//! Parsing of the "Paste a link" field. A pure, tested function: it makes no request.
//!
//! Some links (share links, `share?code=`) do not carry the placeId directly: they are recognized
//! here as `ShareCode`, then resolved over the network in `roblox/api.rs`.

use url::Url;

use crate::roblox::endpoints::JoinTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedLink {
    /// Ready to launch.
    Target(JoinTarget),
    /// Share link to resolve through the sharelinks API to get placeId + linkCode.
    ShareCode(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("the field is empty")]
    Empty,
    #[error("link not recognized: paste a roblox.com link, a placeId, or a share link")]
    Unrecognized,
    #[error("this link carries no game id (placeId)")]
    NoPlaceId,
    #[error("this link points to a domain other than roblox.com")]
    WrongDomain,
}

pub fn parse(input: &str) -> Result<ParsedLink, ParseError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(ParseError::Empty);
    }

    let lower = input.to_ascii_lowercase();
    if lower.starts_with("roblox-player:") || lower.starts_with("roblox://") {
        return parse_deeplink(input);
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return parse_web_url(input);
    }

    if let Ok(place_id) = input.parse::<u64>() {
        return Ok(ParsedLink::Target(JoinTarget::PublicRandom { place_id }));
    }

    let tokens: Vec<&str> = input
        .split([' ', ',', '\t'])
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() == 2
        && let Ok(place_id) = tokens[0].parse::<u64>()
    {
        return Ok(ParsedLink::Target(JoinTarget::SpecificServer {
            place_id,
            job_id: tokens[1].to_string(),
        }));
    }

    Err(ParseError::Unrecognized)
}

fn parse_web_url(input: &str) -> Result<ParsedLink, ParseError> {
    let url = Url::parse(input).map_err(|_| ParseError::Unrecognized)?;
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    if host != "roblox.com" && !host.ends_with(".roblox.com") {
        return Err(ParseError::WrongDomain);
    }

    let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();

    // Share link: /share?code=...&type=Server
    if segments.first() == Some(&"share")
        && let Some(code) = query(&url, "code")
    {
        let is_server = query(&url, "type")
            .map(|t| t.eq_ignore_ascii_case("Server"))
            .unwrap_or(true);
        if is_server {
            return Ok(ParsedLink::ShareCode(code));
        }
    }

    // Game link: /games/<placeId>/...
    if let Some(place_id) = segments
        .iter()
        .position(|&s| s == "games")
        .and_then(|i| segments.get(i + 1))
        .and_then(|s| s.parse::<u64>().ok())
    {
        // Old private-server format.
        if let Some(link_code) = query(&url, "privateServerLinkCode") {
            return Ok(ParsedLink::Target(JoinTarget::PrivateServer {
                place_id,
                link_code,
            }));
        }
        if let Some(job_id) = query(&url, "gameInstanceId") {
            return Ok(ParsedLink::Target(JoinTarget::SpecificServer {
                place_id,
                job_id,
            }));
        }
        return Ok(ParsedLink::Target(JoinTarget::PublicRandom { place_id }));
    }

    Err(ParseError::NoPlaceId)
}

/// `roblox://...` or `roblox-player:...`. We read the `key=value` pairs after the scheme.
fn parse_deeplink(input: &str) -> Result<ParsedLink, ParseError> {
    // Share link as a deeplink: roblox://navigation/share_links?code=X&type=Server
    if let Some(code) = deeplink_param(input, "code") {
        let is_server = deeplink_param(input, "type")
            .map(|t| t.eq_ignore_ascii_case("Server"))
            .unwrap_or(true);
        if is_server {
            return Ok(ParsedLink::ShareCode(code));
        }
    }

    if let Some(user_id) = deeplink_param(input, "userId").and_then(|v| v.parse::<u64>().ok()) {
        return Ok(ParsedLink::Target(JoinTarget::FollowUser { user_id }));
    }

    let place_id = deeplink_param(input, "placeId")
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or(ParseError::NoPlaceId)?;

    if let Some(link_code) = deeplink_param(input, "linkCode") {
        return Ok(ParsedLink::Target(JoinTarget::PrivateServer {
            place_id,
            link_code,
        }));
    }
    if let Some(job_id) = deeplink_param(input, "gameInstanceId") {
        return Ok(ParsedLink::Target(JoinTarget::SpecificServer {
            place_id,
            job_id,
        }));
    }
    Ok(ParsedLink::Target(JoinTarget::PublicRandom { place_id }))
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty())
}

/// Value of a `key=value` pair in the part after `://` or `:`, separated by `&` or `+`.
fn deeplink_param(input: &str, key: &str) -> Option<String> {
    let body = input
        .split_once("://")
        .map(|(_, rest)| rest)
        .or_else(|| input.split_once(':').map(|(_, rest)| rest))
        .unwrap_or(input);
    let body = body.split_once('?').map(|(_, q)| q).unwrap_or(body);
    body.split(['&', '+'])
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(input: &str) -> JoinTarget {
        match parse(input).unwrap() {
            ParsedLink::Target(t) => t,
            other => panic!("expected a Target, got {other:?}"),
        }
    }

    #[test]
    fn bare_place_id() {
        assert_eq!(
            target("606849621"),
            JoinTarget::PublicRandom {
                place_id: 606849621
            }
        );
    }

    #[test]
    fn place_id_plus_job_id() {
        assert_eq!(
            target("606849621 5e9b... "),
            JoinTarget::SpecificServer {
                place_id: 606849621,
                job_id: "5e9b...".into()
            }
        );
        assert_eq!(
            target("606849621,abc-def"),
            JoinTarget::SpecificServer {
                place_id: 606849621,
                job_id: "abc-def".into()
            }
        );
    }

    #[test]
    fn public_game_url() {
        assert_eq!(
            target("https://www.roblox.com/games/606849621/Jailbreak"),
            JoinTarget::PublicRandom {
                place_id: 606849621
            }
        );
        assert_eq!(
            target("https://www.roblox.com/games/606849621/Jailbreak?foo=bar#anchor"),
            JoinTarget::PublicRandom {
                place_id: 606849621
            }
        );
    }

    #[test]
    fn old_private_server_link() {
        assert_eq!(
            target(
                "https://www.roblox.com/games/606849621/Jailbreak?privateServerLinkCode=12345ABCDE"
            ),
            JoinTarget::PrivateServer {
                place_id: 606849621,
                link_code: "12345ABCDE".into()
            }
        );
    }

    #[test]
    fn specific_server_from_url() {
        assert_eq!(
            target("https://www.roblox.com/games/606849621/x?gameInstanceId=job-123"),
            JoinTarget::SpecificServer {
                place_id: 606849621,
                job_id: "job-123".into()
            }
        );
    }

    #[test]
    fn new_share_link() {
        assert_eq!(
            parse("https://www.roblox.com/share?code=abcdef123&type=Server").unwrap(),
            ParsedLink::ShareCode("abcdef123".into())
        );
        assert_eq!(
            parse("https://www.roblox.com/share?code=abcdef123").unwrap(),
            ParsedLink::ShareCode("abcdef123".into())
        );
    }

    #[test]
    fn deeplinks() {
        assert_eq!(
            target("roblox://placeId=606849621"),
            JoinTarget::PublicRandom {
                place_id: 606849621
            }
        );
        assert_eq!(
            target("roblox://placeId=606849621&linkCode=XYZ"),
            JoinTarget::PrivateServer {
                place_id: 606849621,
                link_code: "XYZ".into()
            }
        );
        assert_eq!(
            target("roblox://userId=12345"),
            JoinTarget::FollowUser { user_id: 12345 }
        );
        assert_eq!(
            parse("roblox://navigation/share_links?code=shareABC&type=Server").unwrap(),
            ParsedLink::ShareCode("shareABC".into())
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse("   ").unwrap_err(), ParseError::Empty);
        assert_eq!(
            parse("https://evil.com/games/1/x").unwrap_err(),
            ParseError::WrongDomain
        );
        assert_eq!(
            parse("https://www.roblox.com/users/1/profile").unwrap_err(),
            ParseError::NoPlaceId
        );
        assert_eq!(parse("hello").unwrap_err(), ParseError::Unrecognized);
    }

    #[test]
    fn domain_check_is_not_fooled_by_suffix() {
        assert_eq!(
            parse("https://www.roblox.com.evil.com/games/1/x").unwrap_err(),
            ParseError::WrongDomain
        );
    }
}
