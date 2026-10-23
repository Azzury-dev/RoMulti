//! Le cookie `.ROBLOSECURITY`, la donnée la plus sensible de l'app.
//!
//! `RobloxCookie` est conçu pour être difficile à faire fuiter par erreur :
//! - pas de `Serialize` : impossible de le renvoyer au frontend ou de l'écrire dans un JSON ;
//! - pas de `Display`, et `Debug` affiche `RobloxCookie(***)` : il ne peut pas finir dans un log ;
//! - pas de `Clone` : pas de copie accidentelle ;
//! - mémoire effacée (`zeroize`) quand il est libéré.
//!
//! La seule façon de lire la valeur est `expose()`, réservée à l'en-tête HTTP et au coffre.
//! Les garanties ci-dessus sont vérifiées à la compilation :
//!
//! ```
//! // Témoin : le chemin est valide et Debug est implémenté.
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

/// Un vrai cookie fait plusieurs centaines de caractères ; en dessous de ce seuil, il a
/// presque sûrement été copié en partie.
const MIN_LEN: usize = 32;
const MAX_LEN: usize = 8192;

pub struct RobloxCookie(Zeroizing<String>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CookieError {
    #[error("le cookie est vide")]
    Empty,
    #[error("le cookie est trop court ({0} caractères) : vérifiez qu'il a été copié en entier")]
    TooShort(usize),
    #[error("le cookie est trop long ({0} caractères)")]
    TooLong(usize),
    #[error(
        "le cookie contient des caractères inattendus (espaces, retours à la ligne, ; , \" \\ ou caractères non ASCII)"
    )]
    InvalidCharacters,
}

impl RobloxCookie {
    /// Accepte la valeur seule, ou la forme `.ROBLOSECURITY=valeur` copiée depuis les outils du
    /// navigateur, éventuellement entourée d'espaces, de guillemets ou suivie d'un `;`.
    /// L'appelant reste responsable d'effacer `input`.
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

    /// Valeur relue depuis le coffre : déjà normalisée, seulement revalidée.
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
        // Capacité exacte : pas de réallocation qui laisserait une copie non effacée.
        let mut owned = String::with_capacity(value.len());
        owned.push_str(value);
        Ok(Self(Zeroizing::new(owned)))
    }

    /// Valeur en clair. À n'utiliser que pour l'en-tête `Cookie` d'une requête et pour le coffre.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Caractères autorisés dans une valeur de cookie (RFC 6265) : ASCII visible sauf `" , ; \`.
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
                "entrée : {input:?}"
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
            "deux mots mais assez longs pour passer la limite",
            "avec;un-point-virgule-au-milieu-0123456789",
            "accentué-0123456789-0123456789-0123456789",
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
