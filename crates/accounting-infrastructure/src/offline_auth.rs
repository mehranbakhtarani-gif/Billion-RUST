//! Strict verification for server-signed, device-bound offline capabilities.
use std::collections::{BTreeMap, BTreeSet};
use async_trait::async_trait;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use accounting_application::offline_authorization::{
    OfflineAuthorizationError, OfflineAuthorizationGrant, OfflineAuthorizationVerifier,
    OfflineGrantBinding, TrustedOfflineTime, VerifiedOfflineAuthorization,
};

#[derive(Clone)]
pub struct Ed25519OfflineGrantVerifier {
    keys: BTreeMap<String, VerifyingKey>,
}

impl Ed25519OfflineGrantVerifier {
    pub fn new(keys: BTreeMap<String, VerifyingKey>) -> Self { Self { keys } }

    pub fn key_from_bytes(bytes: [u8; 32]) -> Result<VerifyingKey, OfflineAuthorizationError> {
        VerifyingKey::from_bytes(&bytes).map_err(|_| OfflineAuthorizationError::InvalidGrant)
    }

    fn canonical_claims(grant: &OfflineAuthorizationGrant) -> Result<Vec<u8>, OfflineAuthorizationError> {
        #[derive(serde::Serialize)]
        struct Claims<'a> {
            grant_id: &'a str,
            tenant_id: &'a str,
            actor_id: &'a str,
            device_id: &'a str,
            issued_at_unix: u64,
            not_before_unix: u64,
            expires_at_unix: u64,
            permissions: &'a BTreeSet<String>,
            allowed_commands: &'a BTreeSet<String>,
            data_scope: &'a BTreeSet<String>,
            signing_key_id: &'a str,
        }
        serde_json::to_vec(&Claims {
            grant_id: &grant.grant_id, tenant_id: &grant.tenant_id, actor_id: &grant.actor_id,
            device_id: &grant.device_id, issued_at_unix: grant.issued_at_unix,
            not_before_unix: grant.not_before_unix, expires_at_unix: grant.expires_at_unix,
            permissions: &grant.permissions, allowed_commands: &grant.allowed_commands,
            data_scope: &grant.data_scope, signing_key_id: &grant.signing_key_id,
        }).map_err(|_| OfflineAuthorizationError::InvalidGrant)
    }
}

#[async_trait]
impl OfflineAuthorizationVerifier for Ed25519OfflineGrantVerifier {
    async fn verify(
        &self,
        grant: &OfflineAuthorizationGrant,
        binding: &OfflineGrantBinding,
        trusted_time: TrustedOfflineTime,
    ) -> Result<VerifiedOfflineAuthorization, OfflineAuthorizationError> {
        if grant.grant_id.trim().is_empty() || grant.tenant_id.trim().is_empty()
            || grant.actor_id.trim().is_empty() || grant.device_id.trim().is_empty()
            || grant.issued_at_unix > grant.not_before_unix
            || grant.not_before_unix >= grant.expires_at_unix
            || grant.permissions.is_empty() || grant.allowed_commands.is_empty()
            || grant.data_scope.is_empty() {
            return Err(OfflineAuthorizationError::InvalidGrant);
        }
        if grant.tenant_id != binding.tenant_id || grant.actor_id != binding.actor_id
            || grant.device_id != binding.device_id {
            return Err(OfflineAuthorizationError::BindingMismatch);
        }
        if trusted_time.unix_seconds < grant.not_before_unix {
            return Err(OfflineAuthorizationError::NotYetValid);
        }
        if trusted_time.unix_seconds >= grant.expires_at_unix {
            return Err(OfflineAuthorizationError::Expired);
        }
        let key = self.keys.get(&grant.signing_key_id)
            .ok_or(OfflineAuthorizationError::VerifierUnavailable)?;
        let signature = Signature::from_slice(&grant.signature)
            .map_err(|_| OfflineAuthorizationError::InvalidGrant)?;
        key.verify_strict(&Self::canonical_claims(grant)?, &signature)
            .map_err(|_| OfflineAuthorizationError::InvalidGrant)?;

        Ok(VerifiedOfflineAuthorization {
            grant_id: grant.grant_id.clone(), tenant_id: grant.tenant_id.clone(),
            actor_id: grant.actor_id.clone(), device_id: grant.device_id.clone(),
            expires_at_unix: grant.expires_at_unix, permissions: grant.permissions.clone(),
            allowed_commands: grant.allowed_commands.clone(), data_scope: grant.data_scope.clone(),
        })
    }
}
