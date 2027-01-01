//! Versioned AES-256-GCM envelope encryption for local accounting payloads.
//! The data key is supplied by the platform key lifecycle and is never persisted here.
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

const FORMAT_V1: u8 = 1;
const FORMAT_V2: u8 = 2;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const MAX_KEY_ID_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalCipherError { InvalidKey, InvalidEnvelope, AuthenticationFailed }

pub struct LocalPayloadCipher {
    key: Zeroizing<[u8; 32]>,
    key_id: String,
}

impl LocalPayloadCipher {
    /// Compatibility constructor. Production composition should supply the
    /// active tenant key identifier obtained from the server key-delivery flow.
    pub fn new(key: [u8; 32]) -> Self {
        Self::with_key_id(key, "tenant-dek-v1").expect("static key id is valid")
    }

    pub fn with_key_id(key: [u8; 32], key_id: impl Into<String>) -> Result<Self, LocalCipherError> {
        let key_id = key_id.into();
        if key_id.is_empty() || key_id.len() > MAX_KEY_ID_LEN
            || !key_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':')) {
            return Err(LocalCipherError::InvalidEnvelope);
        }
        Ok(Self { key: Zeroizing::new(key), key_id })
    }

    pub fn key_id(&self) -> &str { &self.key_id }

    pub fn encrypt(&self, tenant_id: &str, device_id: &str, operation_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, LocalCipherError> {
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref()).map_err(|_| LocalCipherError::InvalidKey)?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let aad = associated_data(tenant_id, device_id, operation_id);
        let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: plaintext, aad: &aad })
            .map_err(|_| LocalCipherError::AuthenticationFailed)?;
        let key_id = self.key_id.as_bytes();
        let mut envelope = Vec::with_capacity(3 + key_id.len() + NONCE_LEN + ciphertext.len());
        envelope.push(FORMAT_V2);
        envelope.extend_from_slice(&(key_id.len() as u16).to_be_bytes());
        envelope.extend_from_slice(key_id);
        envelope.extend_from_slice(&nonce_bytes);
        envelope.extend_from_slice(&ciphertext);
        Ok(envelope)
    }

    pub fn decrypt(&self, tenant_id: &str, device_id: &str, operation_id: &str, envelope: &[u8]) -> Result<Vec<u8>, LocalCipherError> {
        if envelope.first() == Some(&FORMAT_V1) {
            if envelope.len() < 1 + NONCE_LEN + TAG_LEN { return Err(LocalCipherError::InvalidEnvelope); }
            return self.decrypt_parts(tenant_id, device_id, operation_id, &envelope[1..13], &envelope[13..]);
        }
        if envelope.first() != Some(&FORMAT_V2) || envelope.len() < 3 + 1 + NONCE_LEN + TAG_LEN {
            return Err(LocalCipherError::InvalidEnvelope);
        }
        let key_id_len = u16::from_be_bytes([envelope[1], envelope[2]]) as usize;
        if key_id_len == 0 || key_id_len > MAX_KEY_ID_LEN {
            return Err(LocalCipherError::InvalidEnvelope);
        }
        let nonce_start = 3usize.checked_add(key_id_len).ok_or(LocalCipherError::InvalidEnvelope)?;
        let cipher_start = nonce_start.checked_add(NONCE_LEN).ok_or(LocalCipherError::InvalidEnvelope)?;
        if envelope.len() < cipher_start + TAG_LEN { return Err(LocalCipherError::InvalidEnvelope); }
        let key_id = std::str::from_utf8(&envelope[3..nonce_start]).map_err(|_| LocalCipherError::InvalidEnvelope)?;
        if key_id != self.key_id { return Err(LocalCipherError::InvalidEnvelope); }
        self.decrypt_parts(tenant_id, device_id, operation_id, &envelope[nonce_start..cipher_start], &envelope[cipher_start..])
    }

    fn decrypt_parts(&self, tenant_id: &str, device_id: &str, operation_id: &str, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, LocalCipherError> {
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref()).map_err(|_| LocalCipherError::InvalidKey)?;
        let aad = associated_data(tenant_id, device_id, operation_id);
        cipher.decrypt(Nonce::from_slice(nonce), Payload { msg: ciphertext, aad: &aad })
            .map_err(|_| LocalCipherError::AuthenticationFailed)
    }
}

fn associated_data(tenant: &str, device: &str, operation: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(tenant.len() + device.len() + operation.len() + 2);
    out.extend_from_slice(tenant.as_bytes()); out.push(0);
    out.extend_from_slice(device.as_bytes()); out.push(0);
    out.extend_from_slice(operation.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authenticated_encryption_round_trips_and_binds_identity() {
        let cipher = LocalPayloadCipher::new([42; 32]);
        let encrypted = cipher.encrypt("tenant-a", "device-a", "op-a", b"accounting payload").unwrap();
        assert_eq!(encrypted[0], FORMAT_V2);
        assert_ne!(encrypted, b"accounting payload");
        assert_eq!(cipher.decrypt("tenant-a", "device-a", "op-a", &encrypted).unwrap(), b"accounting payload");
        assert_eq!(cipher.decrypt("tenant-b", "device-a", "op-a", &encrypted), Err(LocalCipherError::AuthenticationFailed));
        let mut tampered = encrypted.clone(); *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(cipher.decrypt("tenant-a", "device-a", "op-a", &tampered), Err(LocalCipherError::AuthenticationFailed));
    }

    #[test]
    fn version_two_binds_the_key_identifier_and_supports_key_rotation() {
        let old = LocalPayloadCipher::with_key_id([1; 32], "tenant-key-2027-01").unwrap();
        let encrypted = old.encrypt("tenant", "device", "operation", b"payload").unwrap();
        assert_eq!(old.decrypt("tenant", "device", "operation", &encrypted).unwrap(), b"payload");
        let wrong_key = LocalPayloadCipher::with_key_id([1; 32], "tenant-key-2027-02").unwrap();
        assert_eq!(wrong_key.decrypt("tenant", "device", "operation", &encrypted), Err(LocalCipherError::InvalidEnvelope));
        assert!(LocalPayloadCipher::with_key_id([1; 32], "bad key id").is_err());
    }
}
