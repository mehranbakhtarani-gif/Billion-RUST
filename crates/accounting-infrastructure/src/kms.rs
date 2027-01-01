//! KMS/HSM boundary for server-side offline payload validation.
//!
//! This module intentionally defines a provider port, not a fake cloud KMS.
//! Deployment must supply a concrete workload-identity-backed implementation.
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use async_trait::async_trait;
use zeroize::Zeroizing;

use accounting_application::{
    PayloadDecryptionError, TenantPayloadDecryptor,
};

const FORMAT_V2: u8 = 2;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const MAX_KEY_ID_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TenantKeyUnwrapError {
    KeyNotFound,
    KeyRevoked,
    ProviderUnavailable,
    AccessDenied,
}

/// Implement with a KMS/HSM workload identity. The implementation must scope
/// unwrap permission to the validation worker and tenant key metadata, audit
/// every unwrap, and return a zeroizing key buffer.
#[async_trait]
pub trait TenantDataKeyUnwrapper: Send + Sync {
    async fn unwrap_tenant_data_key(
        &self,
        tenant_id: &str,
        key_id: &str,
    ) -> Result<Zeroizing<[u8; 32]>, TenantKeyUnwrapError>;
}


/// Provider-specific KMS/HSM adapter contract. Implementations must use the
/// supplied tenant/key ID as authenticated encryption context and audit unwraps.
#[async_trait]
pub trait KmsKeyUnwrapper: Send + Sync {
    async fn unwrap_wrapped_key(
        &self,
        tenant_id: &str,
        key_id: &str,
        kms_key_reference: &str,
        wrapped_data_key: &[u8],
    ) -> Result<Zeroizing<[u8; 32]>, TenantKeyUnwrapError>;
}

/// Reads only KMS-wrapped tenant key metadata under the validation worker's
/// RLS-scoped database role, then delegates the cryptographic unwrap to a KMS adapter.
#[derive(Clone)]
pub struct PgTenantDataKeyUnwrapper<K> {
    pool: sqlx::PgPool,
    kms: K,
}

impl<K> PgTenantDataKeyUnwrapper<K> {
    pub fn new(pool: sqlx::PgPool, kms: K) -> Self { Self { pool, kms } }
}

#[async_trait]
impl<K> TenantDataKeyUnwrapper for PgTenantDataKeyUnwrapper<K>
where
    K: KmsKeyUnwrapper,
{
    async fn unwrap_tenant_data_key(
        &self,
        tenant_id: &str,
        key_id: &str,
    ) -> Result<Zeroizing<[u8; 32]>, TenantKeyUnwrapError> {
        let tenant = uuid::Uuid::parse_str(tenant_id)
            .map_err(|_| TenantKeyUnwrapError::AccessDenied)?;
        let mut tx = self.pool.begin().await
            .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx).await
            .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        let row = sqlx::query(
            "SELECT kms_key_reference, wrapped_data_key, status
             FROM tenant_data_keys
             WHERE tenant_id=$1 AND key_id=$2"
        ).bind(tenant).bind(key_id)
         .fetch_optional(&mut *tx).await
         .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        let Some(row) = row else {
            tx.rollback().await.map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
            return Err(TenantKeyUnwrapError::KeyNotFound);
        };
        use sqlx::Row;
        let kms_key_reference: String = row.try_get("kms_key_reference")
            .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        let wrapped_data_key: Vec<u8> = row.try_get("wrapped_data_key")
            .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        let status: String = row.try_get("status")
            .map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        tx.commit().await.map_err(|_| TenantKeyUnwrapError::ProviderUnavailable)?;
        if status == "revoked" {
            return Err(TenantKeyUnwrapError::KeyRevoked);
        }
        if status != "active" && status != "retiring" {
            return Err(TenantKeyUnwrapError::KeyNotFound);
        }
        self.kms.unwrap_wrapped_key(
            tenant_id, key_id, &kms_key_reference, &wrapped_data_key,
        ).await
    }
}

pub struct KmsBackedTenantPayloadDecryptor<K> {
    keys: K,
}

impl<K> KmsBackedTenantPayloadDecryptor<K> {
    pub fn new(keys: K) -> Self { Self { keys } }
}

#[async_trait]
impl<K> TenantPayloadDecryptor for KmsBackedTenantPayloadDecryptor<K>
where
    K: TenantDataKeyUnwrapper,
{
    async fn decrypt(
        &self,
        tenant_id: &str,
        device_id: &str,
        operation_id: &str,
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, PayloadDecryptionError> {
        let (key_id, nonce, encrypted) = parse_envelope(ciphertext)?;
        let key = self.keys.unwrap_tenant_data_key(tenant_id, key_id).await
            .map_err(|error| match error {
                TenantKeyUnwrapError::KeyNotFound => PayloadDecryptionError::KeyUnavailable,
                TenantKeyUnwrapError::KeyRevoked => PayloadDecryptionError::KeyRevoked,
                TenantKeyUnwrapError::ProviderUnavailable | TenantKeyUnwrapError::AccessDenied =>
                    PayloadDecryptionError::ProviderUnavailable,
            })?;
        let cipher = Aes256Gcm::new_from_slice(key.as_ref())
            .map_err(|_| PayloadDecryptionError::ProviderUnavailable)?;
        let aad = associated_data(tenant_id, device_id, operation_id);
        cipher.decrypt(
            Nonce::from_slice(nonce),
            Payload { msg: encrypted, aad: &aad },
        ).map_err(|_| PayloadDecryptionError::AuthenticationFailed)
    }
}

fn parse_envelope(bytes: &[u8]) -> Result<(&str, &[u8], &[u8]), PayloadDecryptionError> {
    if bytes.len() < 3 + 1 + NONCE_LEN + TAG_LEN || bytes[0] != FORMAT_V2 {
        return Err(PayloadDecryptionError::InvalidEnvelope);
    }
    let key_id_len = u16::from_be_bytes([bytes[1], bytes[2]]) as usize;
    if key_id_len == 0 || key_id_len > MAX_KEY_ID_LEN {
        return Err(PayloadDecryptionError::InvalidEnvelope);
    }
    let nonce_start = 3usize.checked_add(key_id_len)
        .ok_or(PayloadDecryptionError::InvalidEnvelope)?;
    let cipher_start = nonce_start.checked_add(NONCE_LEN)
        .ok_or(PayloadDecryptionError::InvalidEnvelope)?;
    if bytes.len() < cipher_start + TAG_LEN {
        return Err(PayloadDecryptionError::InvalidEnvelope);
    }
    let key_id = std::str::from_utf8(&bytes[3..nonce_start])
        .map_err(|_| PayloadDecryptionError::InvalidEnvelope)?;
    if !key_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':')) {
        return Err(PayloadDecryptionError::InvalidEnvelope);
    }
    Ok((key_id, &bytes[nonce_start..cipher_start], &bytes[cipher_start..]))
}

fn associated_data(tenant: &str, device: &str, operation: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(tenant.len() + device.len() + operation.len() + 2);
    out.extend_from_slice(tenant.as_bytes());
    out.push(0);
    out.extend_from_slice(device.as_bytes());
    out.push(0);
    out.extend_from_slice(operation.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::aead::Aead;
    use rand_core::{OsRng, RngCore};

    struct TestKeys;
    #[async_trait]
    impl TenantDataKeyUnwrapper for TestKeys {
        async fn unwrap_tenant_data_key(
            &self, _: &str, key_id: &str,
        ) -> Result<Zeroizing<[u8; 32]>, TenantKeyUnwrapError> {
            if key_id != "test-tenant-key" { return Err(TenantKeyUnwrapError::KeyNotFound); }
            Ok(Zeroizing::new([7u8; 32]))
        }
    }

    fn envelope(tenant: &str, device: &str, operation: &str, plaintext: &[u8]) -> Vec<u8> {
        let cipher = Aes256Gcm::new_from_slice(&[7u8; 32]).unwrap();
        let mut nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let aad = associated_data(tenant, device, operation);
        let encrypted = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plaintext, aad: &aad }).unwrap();
        let key_id = b"test-tenant-key";
        let mut out = vec![FORMAT_V2];
        out.extend_from_slice(&(key_id.len() as u16).to_be_bytes());
        out.extend_from_slice(key_id);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&encrypted);
        out
    }

    #[tokio::test]
    async fn unwraps_only_the_named_tenant_key_and_authenticates_context() {
        let decryptor = KmsBackedTenantPayloadDecryptor::new(TestKeys);
        let encrypted = envelope("tenant-a", "device-a", "op-a", b"journal");
        assert_eq!(decryptor.decrypt("tenant-a", "device-a", "op-a", &encrypted).await.unwrap(), b"journal");
        assert_eq!(decryptor.decrypt("tenant-b", "device-a", "op-a", &encrypted).await, Err(PayloadDecryptionError::AuthenticationFailed));
        let mut corrupt = encrypted.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert_eq!(decryptor.decrypt("tenant-a", "device-a", "op-a", &corrupt).await, Err(PayloadDecryptionError::AuthenticationFailed));
    }

    #[tokio::test]
    async fn rejects_legacy_or_malformed_envelopes_fail_closed() {
        let decryptor = KmsBackedTenantPayloadDecryptor::new(TestKeys);
        assert_eq!(decryptor.decrypt("tenant", "device", "op", &[1, 0, 0]).await, Err(PayloadDecryptionError::InvalidEnvelope));
    }
}
