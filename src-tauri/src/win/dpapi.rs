//! DPAPI encryption (`CryptProtectData`), Windows user scope.
//!
//! Windows derives the key from the user's logon credentials: only that Windows account, on that
//! machine, can decrypt. Accepted limitation (see SECURITY.md): any program running under that
//! same Windows account can decrypt it too.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::HSTRING;
use zeroize::{Zeroize, Zeroizing};

/// Encrypts `plain`. `entropy` is not a secret (it is in the source code): it only prevents a
/// generic DPAPI call, made without entropy, from decrypting the blob.
pub fn protect(plain: &[u8], entropy: &[u8], description: &str) -> windows::core::Result<Vec<u8>> {
    let input = blob(plain);
    let entropy = blob(entropy);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blobs point to valid slices for the duration of the call (read only);
    // Windows allocates the output, freed by `take_output`.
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

/// Decrypts a blob produced by `protect`, with the same entropy. The result is wiped from memory
/// when it is dropped.
pub fn unprotect(encrypted: &[u8], entropy: &[u8]) -> windows::core::Result<Zeroizing<Vec<u8>>> {
    let input = blob(encrypted);
    let entropy = blob(entropy);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: same as `protect`.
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
        // The API takes a *mut but does not write into the input blobs.
        pbData: data.as_ptr() as *mut u8,
    }
}

/// Copies the buffer Windows allocated, wipes it, then frees it.
fn take_output(output: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    if output.pbData.is_null() {
        return Zeroizing::new(Vec::new());
    }
    // SAFETY: Windows guarantees `cbData` valid bytes at `pbData` until the LocalFree, which is
    // called exactly once here.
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
        let secret = b"a test secret";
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
        assert!(unprotect(&encrypted, b"other entropy").is_err());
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
        assert!(unprotect(b"not a DPAPI blob", ENTROPY).is_err());
    }
}
