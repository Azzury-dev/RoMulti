//! Format du coffre une fois déchiffré. Écrit à la main plutôt qu'avec serde, pour contrôler
//! chaque copie du secret en mémoire (pas de `String` intermédiaire jamais effacée).
//!
//! ```text
//! RoMulti-vault 1
//! <uuid du compte> <cookie>
//! <uuid du compte> <cookie>
//! ```
//!
//! Un cookie validé ne contient ni espace ni retour à la ligne, donc le format est sans ambiguïté.

use std::collections::HashSet;

use uuid::Uuid;
use zeroize::Zeroizing;

use super::secret::RobloxCookie;

const HEADER: &str = "RoMulti-vault 1";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VaultFormatError {
    #[error("en-tête inconnu")]
    BadHeader,
    #[error("ligne {0} illisible")]
    BadLine(usize),
    #[error("identifiant de compte en double (ligne {0})")]
    DuplicateId(usize),
}

pub fn encode(entries: &[(Uuid, RobloxCookie)]) -> Zeroizing<Vec<u8>> {
    // Taille exacte calculée d'avance : aucune réallocation ne laisse de copie non effacée.
    let size = HEADER.len()
        + 1
        + entries
            .iter()
            .map(|(_, c)| 36 + 1 + c.expose().len() + 1)
            .sum::<usize>();
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    out.extend_from_slice(HEADER.as_bytes());
    out.push(b'\n');
    for (id, cookie) in entries {
        out.extend_from_slice(id.hyphenated().to_string().as_bytes());
        out.push(b' ');
        out.extend_from_slice(cookie.expose().as_bytes());
        out.push(b'\n');
    }
    out
}

/// Les erreurs ne contiennent jamais le contenu d'une ligne, seulement son numéro.
pub fn decode(bytes: &[u8]) -> Result<Vec<(Uuid, RobloxCookie)>, VaultFormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| VaultFormatError::BadHeader)?;
    let mut lines = text.split('\n');
    if lines.next() != Some(HEADER) {
        return Err(VaultFormatError::BadHeader);
    }

    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for (index, line) in lines.enumerate() {
        let line_number = index + 2;
        if line.is_empty() {
            continue;
        }
        let (id, value) = line
            .split_once(' ')
            .ok_or(VaultFormatError::BadLine(line_number))?;
        let id = Uuid::parse_str(id).map_err(|_| VaultFormatError::BadLine(line_number))?;
        let cookie =
            RobloxCookie::from_vault(value).map_err(|_| VaultFormatError::BadLine(line_number))?;
        if !seen.insert(id) {
            return Err(VaultFormatError::DuplicateId(line_number));
        }
        entries.push((id, cookie));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(n: u8) -> RobloxCookie {
        RobloxCookie::parse(&format!("_|TEST-COOKIE-{n}|_0123456789abcdef0123456789")).unwrap()
    }

    #[test]
    fn round_trip() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let encoded = encode(&[(a, cookie(1)), (b, cookie(2))]);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].0, a);
        assert_eq!(decoded[0].1.expose(), cookie(1).expose());
        assert_eq!(decoded[1].0, b);
        assert_eq!(decoded[1].1.expose(), cookie(2).expose());
    }

    #[test]
    fn encoded_size_is_exact() {
        let encoded = encode(&[(Uuid::new_v4(), cookie(1))]);
        assert_eq!(encoded.len(), encoded.capacity());
    }

    #[test]
    fn empty_vault() {
        assert!(decode(&encode(&[])).unwrap().is_empty());
    }

    #[test]
    fn rejects_unknown_header() {
        assert_eq!(
            decode(b"autre chose\n").unwrap_err(),
            VaultFormatError::BadHeader
        );
        assert_eq!(
            decode(&[0xFF, 0xFE]).unwrap_err(),
            VaultFormatError::BadHeader
        );
    }

    #[test]
    fn rejects_bad_lines_without_echoing_them() {
        let id = Uuid::new_v4();
        let cases = [
            format!("{HEADER}\nsans-espace\n"),
            format!("{HEADER}\npas-un-uuid _|TEST-COOKIE|_0123456789abcdef0123456789\n"),
            format!("{HEADER}\n{id} trop-court\n"),
        ];
        for case in cases {
            let error = decode(case.as_bytes()).unwrap_err();
            assert_eq!(error, VaultFormatError::BadLine(2));
            assert!(!error.to_string().contains("TEST-COOKIE"));
        }
    }

    #[test]
    fn rejects_duplicate_ids() {
        let id = Uuid::new_v4();
        let mut bytes = encode(&[(id, cookie(1))]).to_vec();
        bytes.extend_from_slice(format!("{id} {}\n", cookie(2).expose()).as_bytes());
        assert_eq!(
            decode(&bytes).unwrap_err(),
            VaultFormatError::DuplicateId(3)
        );
    }
}
