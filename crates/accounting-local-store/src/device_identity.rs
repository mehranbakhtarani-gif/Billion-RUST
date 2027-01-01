//! Device-bound Ed25519 signatures for immutable local operations.
use ed25519_dalek::{Signer, SigningKey, Signature, VerifyingKey};
use rand_core::{OsRng, RngCore};
use serde::Serialize;
use sha2::{Digest, Sha256};

use accounting_application::offline::LocalOperationEnvelope;
use crate::cipher::LocalPayloadCipher;

const DEVICE_KEY_ENVELOPE_ID: &str = "device-signing-key-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceIdentityError {
    InvalidSecret,
    InvalidSignature,
    SerializationFailed,
    CipherFailed,
}

pub struct DeviceSigningIdentity {
    signing_key: SigningKey,
}

impl DeviceSigningIdentity {
    pub fn generate() -> Self {
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        Self::from_secret_bytes(secret)
    }

    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self { signing_key: SigningKey::from_bytes(&bytes) }
    }

    pub fn public_key_bytes(&self) -> [u8; 32] { self.signing_key.verifying_key().to_bytes() }

    pub fn sign_operation(&self, operation: &mut LocalOperationEnvelope) -> Result<(), DeviceIdentityError> {
        let bytes = signing_bytes(operation)?;
        operation.device_signature = self.signing_key.sign(&bytes).to_bytes().to_vec();
        Ok(())
    }

    pub fn verify_operation(
        public_key: &[u8; 32],
        operation: &LocalOperationEnvelope,
    ) -> Result<(), DeviceIdentityError> {
        if operation.device_signature.len() != 64 { return Err(DeviceIdentityError::InvalidSignature); }
        let key = VerifyingKey::from_bytes(public_key).map_err(|_| DeviceIdentityError::InvalidSecret)?;
        let signature = Signature::from_slice(&operation.device_signature)
            .map_err(|_| DeviceIdentityError::InvalidSignature)?;
        key.verify_strict(&signing_bytes(operation)?, &signature)
            .map_err(|_| DeviceIdentityError::InvalidSignature)
    }

    /// Encrypts the device private key with the workspace DEK. The resulting
    /// bytes may be persisted in the local vault; the plaintext key is never stored.
    pub fn seal_private_key(
        &self,
        cipher: &LocalPayloadCipher,
        tenant_id: &str,
        device_id: &str,
    ) -> Result<Vec<u8>, DeviceIdentityError> {
        cipher.encrypt(tenant_id, device_id, DEVICE_KEY_ENVELOPE_ID, &self.signing_key.to_bytes())
            .map_err(|_| DeviceIdentityError::CipherFailed)
    }

    pub fn open_private_key(
        cipher: &LocalPayloadCipher,
        tenant_id: &str,
        device_id: &str,
        sealed: &[u8],
    ) -> Result<Self, DeviceIdentityError> {
        let plaintext = cipher.decrypt(tenant_id, device_id, DEVICE_KEY_ENVELOPE_ID, sealed)
            .map_err(|_| DeviceIdentityError::CipherFailed)?;
        let bytes: [u8; 32] = plaintext.try_into().map_err(|_| DeviceIdentityError::InvalidSecret)?;
        Ok(Self::from_secret_bytes(bytes))
    }
}

#[derive(Serialize)]
struct SigningClaims<'a> {
    tenant_id: &'a str,
    actor_id: &'a str,
    device_id: &'a str,
    operation_id: &'a str,
    aggregate_type: &'a str,
    aggregate_id: &'a str,
    aggregate_revision: u64,
    device_sequence: u64,
    schema_version: u32,
    created_at_unix_ms: u64,
    payload_hash: &'a [u8; 32],
    encrypted_payload_sha256: Vec<u8>,
    dependencies: &'a [String],
}

fn signing_bytes(operation: &LocalOperationEnvelope) -> Result<Vec<u8>, DeviceIdentityError> {
    let encrypted_payload_sha256 = Sha256::digest(&operation.encrypted_payload).to_vec();
    serde_json::to_vec(&SigningClaims {
        tenant_id: &operation.tenant_id,
        actor_id: &operation.actor_id,
        device_id: &operation.device_id,
        operation_id: &operation.operation_id,
        aggregate_type: &operation.aggregate_type,
        aggregate_id: &operation.aggregate_id,
        aggregate_revision: operation.aggregate_revision,
        device_sequence: operation.device_sequence,
        schema_version: operation.schema_version,
        created_at_unix_ms: operation.created_at_unix_ms,
        payload_hash: &operation.payload_hash,
        encrypted_payload_sha256,
        dependencies: &operation.dependencies,
    }).map_err(|_| DeviceIdentityError::SerializationFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cipher::LocalPayloadCipher, key_wrap::WorkspaceDek};

    fn operation() -> LocalOperationEnvelope {
        LocalOperationEnvelope {
            tenant_id: "tenant".into(), actor_id: "actor".into(), device_id: "device".into(),
            operation_id: "op-1".into(), aggregate_type: "journal".into(), aggregate_id: "j-1".into(),
            aggregate_revision: 1, device_sequence: 1, schema_version: 1, created_at_unix_ms: 100,
            payload_hash: [3; 32], encrypted_payload: vec![8, 9, 10], device_signature: vec![],
            dependencies: vec![],
        }
    }

    #[test]
    fn signs_and_verifies_immutable_operation_envelopes() {
        let identity = DeviceSigningIdentity::generate();
        let mut op = operation();
        identity.sign_operation(&mut op).unwrap();
        assert!(DeviceSigningIdentity::verify_operation(&identity.public_key_bytes(), &op).is_ok());
        op.encrypted_payload[0] ^= 1;
        assert_eq!(
            DeviceSigningIdentity::verify_operation(&identity.public_key_bytes(), &op),
            Err(DeviceIdentityError::InvalidSignature)
        );
    }

    #[test]
    fn private_device_key_is_sealed_by_workspace_key() {
        let identity = DeviceSigningIdentity::generate();
        let dek = WorkspaceDek::from_bytes([19; 32]);
        let cipher = LocalPayloadCipher::new(*dek.expose_for_cipher());
        let sealed = identity.seal_private_key(&cipher, "tenant", "device").unwrap();
        let restored = DeviceSigningIdentity::open_private_key(&cipher, "tenant", "device", &sealed).unwrap();
        assert_eq!(identity.public_key_bytes(), restored.public_key_bytes());
    }
}
