#![forbid(unsafe_code)]

//! Narrow Argon2id KDF prototype.
//!
//! This crate deliberately does not generate salts, normalize passphrases, wrap
//! DEKs, or implement AES-GCM. The browser must obtain salts from WebCrypto and
//! keep AES-GCM/CryptoKey operations in the WebCrypto API.
//!
//! The parameter set mirrors the existing native implementation for an initial
//! parity/performance experiment only. It is not an accepted production policy.

use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

pub const SALT_LEN: usize = 16;
pub const OUTPUT_LEN: usize = 32;
pub const PROTOTYPE_MEMORY_KIB: u32 = 19 * 1024;
pub const PROTOTYPE_ITERATIONS: u32 = 2;
pub const PROTOTYPE_LANES: u32 = 1;
const MAX_PASSWORD_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KdfError {
    InvalidPasswordLength,
    InvalidSaltLength,
    InvalidParameters,
    DerivationFailed,
}

/// Derives a 256-bit Argon2id v1.3 key using the current prototype parameters.
///
/// Password bytes are opaque: no trimming, Unicode normalization, digit
/// substitution, or other implicit rewriting is performed here.
pub fn derive_kek(password: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; OUTPUT_LEN]>, KdfError> {
    if password.is_empty() || password.len() > MAX_PASSWORD_BYTES {
        return Err(KdfError::InvalidPasswordLength);
    }
    if salt.len() != SALT_LEN {
        return Err(KdfError::InvalidSaltLength);
    }

    let params = Params::new(
        PROTOTYPE_MEMORY_KIB,
        PROTOTYPE_ITERATIONS,
        PROTOTYPE_LANES,
        Some(OUTPUT_LEN),
    )
    .map_err(|_| KdfError::InvalidParameters)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut output = Zeroizing::new([0u8; OUTPUT_LEN]);
    argon2
        .hash_password_into(password, salt, &mut *output)
        .map_err(|_| KdfError::DerivationFailed)?;
    Ok(output)
}

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use super::{derive_kek, OUTPUT_LEN};
    use wasm_bindgen::prelude::*;

    /// The returned bytes must be imported into WebCrypto; clear the JS-side
    /// Uint8Array on a best-effort basis after key import.
    #[wasm_bindgen]
    pub fn derive_kek_bytes(
        password: Vec<u8>,
        salt: &[u8],
    ) -> Result<js_sys::Uint8Array, JsValue> {
        // wasm-bindgen copies the caller's password bytes into WASM memory.
        // Own and zeroize that copy before returning to JavaScript.
        let password = zeroize::Zeroizing::new(password);
        let key = derive_kek(&password, salt)
            .map_err(|_| JsValue::from_str("key_derivation_failed"))?;

        // Copy only into a JS-owned typed array; the Rust key buffer is then
        // zeroized by Zeroizing when this function returns.
        let output = js_sys::Uint8Array::new_with_length(OUTPUT_LEN as u32);
        output.copy_from(&key[..]);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Cross-checked against the reference libargon2 implementation:
    // Argon2id v=19, m=19456 KiB, t=2, p=1, output=32 bytes.
    #[test]
    fn derives_the_expected_argon2id_key() {
        let password = b"prototype passphrase";
        let salt: [u8; SALT_LEN] = core::array::from_fn(|index| index as u8);
        let expected = [
            0x00, 0x7d, 0xf8, 0xf5, 0x05, 0x70, 0xb7, 0x46,
            0xff, 0xdb, 0xf5, 0x01, 0xaf, 0x07, 0x13, 0x80,
            0x7f, 0x2c, 0xb3, 0xac, 0x51, 0xdc, 0xed, 0x5d,
            0xe4, 0xf0, 0x3f, 0xe6, 0x83, 0x4a, 0xaf, 0x87,
        ];

        let derived = derive_kek(password, &salt).unwrap();
        assert_eq!(&*derived, &expected);
    }

    #[test]
    fn rejects_invalid_input_lengths() {
        assert_eq!(derive_kek(b"", &[0u8; SALT_LEN]).err(), Some(KdfError::InvalidPasswordLength));
        assert_eq!(derive_kek(&[1u8; MAX_PASSWORD_BYTES + 1], &[0u8; SALT_LEN]).err(), Some(KdfError::InvalidPasswordLength));
        assert_eq!(derive_kek(b"passphrase", &[0u8; SALT_LEN - 1]).err(), Some(KdfError::InvalidSaltLength));
        assert_eq!(derive_kek(b"passphrase", &[0u8; SALT_LEN + 1]).err(), Some(KdfError::InvalidSaltLength));
    }
}
