//! Chiffrement DPAPI (`CryptProtectData`), portée utilisateur Windows.
//!
//! Windows dérive la clé des identifiants de session de l'utilisateur : seul ce compte Windows,
//! sur cette machine, peut déchiffrer. Limite assumée (voir SECURITY.md) : n'importe quel
//! programme qui s'exécute sous ce même compte Windows peut aussi déchiffrer.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::HSTRING;
use zeroize::{Zeroize, Zeroizing};

/// Chiffre `plain`. `entropy` n'est pas un secret (il est dans le code source) : il évite
/// seulement qu'un appel DPAPI générique, sans entropie, déchiffre le blob.
pub fn protect(plain: &[u8], entropy: &[u8], description: &str) -> windows::core::Result<Vec<u8>> {
    let input = blob(plain);
    let entropy = blob(entropy);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY : les blobs d'entrée pointent vers des slices valides pendant l'appel (lecture
    // seule) ; Windows alloue la sortie, libérée par `take_output`.
    unsafe {
        CryptProtectData(
            &input,
            &HSTRING::from(description),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )?;
    }
    Ok(take_output(output).to_vec())
}

/// Déchiffre un blob produit par `protect`, avec la même entropie. Le résultat est effacé de la
/// mémoire quand il est libéré.
pub fn unprotect(encrypted: &[u8], entropy: &[u8]) -> windows::core::Result<Zeroizing<Vec<u8>>> {
    let input = blob(encrypted);
    let entropy = blob(entropy);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY : idem `protect`.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )?;
    }
    Ok(take_output(output))
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        // L'API prend un *mut mais n'écrit pas dans les blobs d'entrée.
        pbData: data.as_ptr() as *mut u8,
    }
}

/// Copie le buffer alloué par Windows, l'efface, puis le libère.
fn take_output(output: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    if output.pbData.is_null() {
        return Zeroizing::new(Vec::new());
    }
    // SAFETY : Windows garantit `cbData` octets valides à `pbData` jusqu'au LocalFree, appelé
    // une seule fois ici.
    unsafe {
        let data = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copy = Zeroizing::new(data.to_vec());
        data.zeroize();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTROPY: &[u8] = b"RoMulti test entropy";

    #[test]
    fn round_trip() {
        let secret = b"un secret de test";
        let encrypted = protect(secret, ENTROPY, "test").unwrap();
        assert_eq!(unprotect(&encrypted, ENTROPY).unwrap().as_slice(), secret);
    }

    #[test]
    fn ciphertext_does_not_contain_plaintext() {
        let secret = b"PLAINTEXT-MARKER-0123456789";
        let encrypted = protect(secret, ENTROPY, "test").unwrap();
        assert!(!encrypted.windows(secret.len()).any(|w| w == secret));
    }

    #[test]
    fn wrong_entropy_fails() {
        let encrypted = protect(b"x", ENTROPY, "test").unwrap();
        assert!(unprotect(&encrypted, b"autre entropie").is_err());
    }

    #[test]
    fn tampered_blob_fails() {
        let mut encrypted = protect(b"secret", ENTROPY, "test").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0xFF;
        assert!(unprotect(&encrypted, ENTROPY).is_err());
    }

    #[test]
    fn garbage_fails() {
        assert!(unprotect(b"pas un blob DPAPI", ENTROPY).is_err());
    }
}
