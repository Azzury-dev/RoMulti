//! The `.ROBLOSECURITY` cookie, the most sensitive piece of data in the app.
//!
//! `RobloxCookie` is designed to be hard to leak by accident:
//! - no `Serialize`: it cannot be sent to the frontend or written into JSON;
//! - no `Display`, and `Debug` prints `RobloxCookie(***)`: it cannot end up in a log;
//! - no `Clone`: no accidental copy;
//! - memory wiped (`zeroize`) when it is dropped.
//!
//! The only way to read the value is `expose()`, reserved for the HTTP header and the vault.
//! The guarantees above are checked at compile time:
//!
//! ```
//! // Control: the path is valid and Debug is implemented.
//! fn assert_debug<T: std::fmt::Debug>() {}
//! assert_debug::<romulti_lib::accounts::secret::RobloxCookie>();
//! ```
//! ```compile_fail
//! fn assert_serialize<T: serde::Serialize>() {}
//! assert_serialize::<romulti_lib::accounts::secret::RobloxCookie>();
//! ```
//! ```compile_fail
//! fn assert_display<T: std::fmt::Display>() {}
//! assert_display::<romulti_lib::accounts::secret::RobloxCookie>();
//! ```
//! ```compile_fail
//! fn assert_clone<T: Clone>() {}
//! assert_clone::<romulti_lib::accounts::secret::RobloxCookie>();
//! ```

use std::fmt;

use zeroize::Zeroizing;

/// A real cookie is several hundred characters long; below this threshold it was almost certainly
/// copied only partially.
const MIN_LEN: usize = 32;
const MAX_LEN: usize = 8192;

pub struct RobloxCookie(Zeroizing<String>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CookieError {
    #[error("the cookie is empty")]
    Empty,
    #[error("the cookie is too short ({0} characters): check that it was copied in full")]
    TooShort(usize),
    #[error("the cookie is too long ({0} characters)")]
    TooLong(usize),
    #[error(
        "the cookie contains unexpected characters (spaces, line breaks, ; , \" \\ or non-ASCII characters)"
    )]
    InvalidCharacters,
}

impl RobloxCookie {
    /// Accepts the bare value, or the `.ROBLOSECURITY=value` form copied from the browser
    /// developer tools, optionally surrounded by spaces or quotes, or followed by a `;`.
    /// Wiping `input` remains the caller's responsibility.
    pub fn parse(input: &str) -> Result<Self, CookieError> {
        let mut value = input.trim();
        if value
            .get(..".ROBLOSECURITY=".len())
            .is_some_and(|p| p.eq_ignore_ascii_case(".ROBLOSECURITY="))
        {
            value = value[".ROBLOSECURITY=".len()..].trim();
        }
        value = value.trim_end_matches(';').trim_matches('"').trim();
        Self::validated(value)
    }

    /// A value read back from the vault: already normalized, only revalidated.
    pub(crate) fn from_vault(value: &str) -> Result<Self, CookieError> {
        Self::validated(value)
    }

    fn validated(value: &str) -> Result<Self, CookieError> {
        let len = value.chars().count();
        if len == 0 {
            return Err(CookieError::Empty);
        }
        if !value.bytes().all(is_cookie_byte) {
            return Err(CookieError::InvalidCharacters);
        }
        if len < MIN_LEN {
            return Err(CookieError::TooShort(len));
        }
        if len > MAX_LEN {
            return Err(CookieError::TooLong(len));
        }
        // Exact capacity: no reallocation that would leave an un-wiped copy behind.
        let mut owned = String::with_capacity(value.len());
        owned.push_str(value);
        Ok(Self(Zeroizing::new(owned)))
    }

    /// The plaintext value. Use it only for a request's `Cookie` header and for the vault.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Characters allowed in a cookie value (RFC 6265): visible ASCII except `" , ; \`.
fn is_cookie_byte(b: u8) -> bool {
    b.is_ascii_graphic() && !matches!(b, b'"' | b',' | b';' | b'\\')
}

impl fmt::Debug for RobloxCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RobloxCookie(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_LOOKING: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|_CAEaAhAB0123456789ABCDEF";

    #[test]
    fn accepts_a_bare_value() {
        assert_eq!(
            RobloxCookie::parse(REAL_LOOKING).unwrap().expose(),
            REAL_LOOKING
        );
    }

    #[test]
    fn strips_name_quotes_spaces_and_semicolon() {
        for input in [
            format!(".ROBLOSECURITY={REAL_LOOKING}"),
            format!("  .roblosecurity={REAL_LOOKING};  "),
            format!("\"{REAL_LOOKING}\""),
            format!("\n{REAL_LOOKING}\r\n"),
        ] {
            assert_eq!(
                RobloxCookie::parse(&input).unwrap().expose(),
                REAL_LOOKING,
                "input: {input:?}"
            );
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(RobloxCookie::parse("   ").unwrap_err(), CookieError::Empty);
        assert_eq!(
            RobloxCookie::parse(".ROBLOSECURITY=").unwrap_err(),
            CookieError::Empty
        );
        assert_eq!(
            RobloxCookie::parse("abc").unwrap_err(),
            CookieError::TooShort(3)
        );
        assert_eq!(
            RobloxCookie::parse(&"a".repeat(MAX_LEN + 1)).unwrap_err(),
            CookieError::TooLong(MAX_LEN + 1)
        );
        for bad in [
            "two words but long enough to pass the length limit",
            "with;a-semicolon-in-the-middle-0123456789",
            "accented-é-0123456789-0123456789-0123456789",
        ] {
            assert_eq!(
                RobloxCookie::parse(bad).unwrap_err(),
                CookieError::InvalidCharacters
            );
        }
    }

    #[test]
    fn debug_never_shows_the_value() {
        let cookie = RobloxCookie::parse(REAL_LOOKING).unwrap();
        let shown = format!("{cookie:?} {:?}", Some(&cookie));
        assert!(!shown.contains("WARNING"));
        assert!(shown.contains("RobloxCookie(***)"));
    }

    #[test]
    fn errors_never_echo_the_input() {
        let input = "secret-value-with space-0123456789-0123456789";
        let message = RobloxCookie::parse(input).unwrap_err().to_string();
        assert!(!message.contains("secret-value"));
    }
}
