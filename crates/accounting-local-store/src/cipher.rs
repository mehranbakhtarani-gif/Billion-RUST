//! AES-256-GCM envelope encryption for all local business payloads.
//! The 256-bit key is supplied by a platform keystore integration and is never persisted here.
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalCipherError { InvalidKey, InvalidEnvelope, AuthenticationFailed }

pub struct LocalPayloadCipher { key: Zeroizing<[u8; 32]> }

impl LocalPayloadCipher {
    pub fn new(key: [u8; 32]) -> Self { Self { key: Zeroizing::new(key) } }

    pub fn encrypt(&self, tenant_id: &str, device_id: &str, operation_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, LocalCipherError> {
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref()).map_err(|_| LocalCipherError::InvalidKey)?;
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let aad = associated_data(tenant_id, device_id, operation_id);
        let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: plaintext, aad: &aad })
            .map_err(|_| LocalCipherError::AuthenticationFailed)?;
        let mut envelope = Vec::with_capacity(1 + nonce_bytes.len() + ciphertext.len());
        envelope.push(1);
        envelope.extend_from_slice(&nonce_bytes);
        envelope.extend_from_slice(&ciphertext);
        Ok(envelope)
    }

    pub fn decrypt(&self, tenant_id: &str, device_id: &str, operation_id: &str, envelope: &[u8]) -> Result<Vec<u8>, LocalCipherError> {
        if envelope.len() < 1 + 12 + 16 || envelope[0] != 1 { return Err(LocalCipherError::InvalidEnvelope); }
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref()).map_err(|_| LocalCipherError::InvalidKey)?;
        let nonce = Nonce::from_slice(&envelope[1..13]);
        let aad = associated_data(tenant_id, device_id, operation_id);
        cipher.decrypt(nonce, Payload { msg: &envelope[13..], aad: &aad })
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
        assert_ne!(encrypted, b"accounting payload");
        assert_eq!(cipher.decrypt("tenant-a", "device-a", "op-a", &encrypted).unwrap(), b"accounting payload");
        assert_eq!(cipher.decrypt("tenant-b", "device-a", "op-a", &encrypted), Err(LocalCipherError::AuthenticationFailed));
        let mut tampered = encrypted.clone(); *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(cipher.decrypt("tenant-a", "device-a", "op-a", &tampered), Err(LocalCipherError::AuthenticationFailed));
    }
}
