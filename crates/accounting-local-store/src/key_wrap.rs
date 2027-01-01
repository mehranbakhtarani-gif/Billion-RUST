//! Per-device wrapping of a tenant workspace data-encryption key.
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WrappedWorkspaceKey {
    pub version: u8,
    pub tenant_id: String,
    pub device_id: String,
    pub salt: Vec<u8>,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
    pub fingerprint: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyWrapError {
    InvalidPasscode,
    InvalidEnvelope,
    DerivationFailed,
    AuthenticationFailed,
    FingerprintMismatch,
}

pub struct WorkspaceDek(Zeroizing<[u8; 32]>);

impl WorkspaceDek {
    pub fn generate() -> Self {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        Self(Zeroizing::new(key))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self { Self(Zeroizing::new(bytes)) }

    pub fn expose_for_cipher(&self) -> &[u8; 32] { &self.0 }

    pub fn fingerprint(&self) -> Vec<u8> { Sha256::digest(self.0.as_ref()).to_vec() }
}

pub fn wrap_workspace_key(
    passcode: &str,
    tenant_id: &str,
    device_id: &str,
    dek: &WorkspaceDek,
) -> Result<WrappedWorkspaceKey, KeyWrapError> {
    let secret = normalize_passcode(passcode)?;
    let mut salt = vec![0u8; 16];
    let mut nonce = vec![0u8; 12];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);
    let kek = derive_kek(&secret, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(kek.as_ref()).map_err(|_| KeyWrapError::DerivationFailed)?;
    let aad = key_aad(tenant_id, device_id, 1);
    let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: dek.0.as_ref(), aad: &aad })
        .map_err(|_| KeyWrapError::AuthenticationFailed)?;
    Ok(WrappedWorkspaceKey {
        version: 1,
        tenant_id: tenant_id.into(),
        device_id: device_id.into(),
        salt,
        nonce,
        ciphertext,
        fingerprint: dek.fingerprint(),
    })
}

pub fn unwrap_workspace_key(
    passcode: &str,
    tenant_id: &str,
    device_id: &str,
    wrapped: &WrappedWorkspaceKey,
) -> Result<WorkspaceDek, KeyWrapError> {
    if wrapped.version != 1 || wrapped.tenant_id != tenant_id || wrapped.device_id != device_id
        || wrapped.salt.len() != 16 || wrapped.nonce.len() != 12
        || wrapped.ciphertext.len() != 48 || wrapped.fingerprint.len() != 32 {
        return Err(KeyWrapError::InvalidEnvelope);
    }
    let secret = normalize_passcode(passcode)?;
    let kek = derive_kek(&secret, &wrapped.salt)?;
    let cipher = Aes256Gcm::new_from_slice(kek.as_ref()).map_err(|_| KeyWrapError::DerivationFailed)?;
    let aad = key_aad(tenant_id, device_id, wrapped.version);
    let plaintext = cipher.decrypt(Nonce::from_slice(&wrapped.nonce), Payload {
        msg: &wrapped.ciphertext,
        aad: &aad,
    }).map_err(|_| KeyWrapError::AuthenticationFailed)?;
    let bytes: [u8; 32] = plaintext.try_into().map_err(|_| KeyWrapError::InvalidEnvelope)?;
    let dek = WorkspaceDek::from_bytes(bytes);
    if dek.fingerprint() != wrapped.fingerprint { return Err(KeyWrapError::FingerprintMismatch); }
    Ok(dek)
}

fn normalize_passcode(passcode: &str) -> Result<Zeroizing<Vec<u8>>, KeyWrapError> {
    let normalized: String = passcode.trim().chars().map(|c| match c {
        '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        value => value,
    }).collect();
    let length = normalized.chars().count();
    if !(4..=64).contains(&length) { return Err(KeyWrapError::InvalidPasscode); }
    Ok(Zeroizing::new(normalized.into_bytes()))
}

fn derive_kek(passcode: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, KeyWrapError> {
    let params = Params::new(19 * 1024, 2, 1, Some(32)).map_err(|_| KeyWrapError::DerivationFailed)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut output = Zeroizing::new([0u8; 32]);
    argon.hash_password_into(passcode, salt, output.as_mut())
        .map_err(|_| KeyWrapError::DerivationFailed)?;
    Ok(output)
}

fn key_aad(tenant_id: &str, device_id: &str, version: u8) -> Vec<u8> {
    let mut aad = Vec::with_capacity(tenant_id.len() + device_id.len() + 3);
    aad.extend_from_slice(tenant_id.as_bytes());
    aad.push(0);
    aad.extend_from_slice(device_id.as_bytes());
    aad.push(0);
    aad.push(version);
    aad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_key_is_wrapped_per_tenant_and_device() {
        let dek = WorkspaceDek::from_bytes([11; 32]);
        let wrapped = wrap_workspace_key("۱۲۳۴۵۶", "tenant-a", "device-a", &dek).unwrap();
        let unlocked = unwrap_workspace_key("123456", "tenant-a", "device-a", &wrapped).unwrap();
        assert_eq!(unlocked.fingerprint(), dek.fingerprint());
        assert!(matches!(
            unwrap_workspace_key("654321", "tenant-a", "device-a", &wrapped),
            Err(KeyWrapError::AuthenticationFailed)
        ));
        assert!(matches!(
            unwrap_workspace_key("123456", "tenant-b", "device-a", &wrapped),
            Err(KeyWrapError::InvalidEnvelope)
        ));
        assert!(matches!(
            unwrap_workspace_key("123456", "tenant-a", "device-b", &wrapped),
            Err(KeyWrapError::InvalidEnvelope)
        ));
    }

    #[test]
    fn wrapped_key_rejects_tampered_authenticated_fields_and_malformed_lengths() {
        let dek = WorkspaceDek::from_bytes([27; 32]);
        let original = wrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &dek).unwrap();

        let mut tampered_ciphertext = original.clone();
        tampered_ciphertext.ciphertext[0] ^= 0x80;
        assert_eq!(
            unwrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &tampered_ciphertext).err(),
            Some(KeyWrapError::AuthenticationFailed)
        );

        let mut tampered_salt = original.clone();
        tampered_salt.salt[0] ^= 0x01;
        assert_eq!(
            unwrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &tampered_salt).err(),
            Some(KeyWrapError::AuthenticationFailed)
        );

        let mut tampered_nonce = original.clone();
        tampered_nonce.nonce[0] ^= 0x01;
        assert_eq!(
            unwrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &tampered_nonce).err(),
            Some(KeyWrapError::AuthenticationFailed)
        );

        let mut tampered_fingerprint = original.clone();
        tampered_fingerprint.fingerprint[0] ^= 0x01;
        assert_eq!(
            unwrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &tampered_fingerprint).err(),
            Some(KeyWrapError::FingerprintMismatch)
        );

        let mut truncated = original;
        truncated.ciphertext.pop();
        assert_eq!(
            unwrap_workspace_key("stronger-passphrase", "tenant-a", "device-a", &truncated).err(),
            Some(KeyWrapError::InvalidEnvelope)
        );
    }
}
