//! Strict verification for server-signed, device-bound offline capabilities.
use std::collections::{BTreeMap, BTreeSet};
use async_trait::async_trait;
use ed25519_dalek::{Signature, VerifyingKey};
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

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_grant(key_id: &str) -> (OfflineAuthorizationGrant, SigningKey) {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let mut grant = OfflineAuthorizationGrant {
            grant_id: "grant-1".into(),
            tenant_id: "tenant-1".into(),
            actor_id: "actor-1".into(),
            device_id: "device-1".into(),
            issued_at_unix: 100,
            not_before_unix: 100,
            expires_at_unix: 200,
            permissions: ["journal.local_commit".to_owned()].into_iter().collect(),
            allowed_commands: ["journal.local_commit.v1".to_owned()].into_iter().collect(),
            data_scope: ["accounting.read".to_owned()].into_iter().collect(),
            signing_key_id: key_id.into(),
            signature: Vec::new(),
        };
        grant.signature = signing.sign(&Ed25519OfflineGrantVerifier::canonical_claims(&grant).unwrap()).to_bytes().to_vec();
        (grant, signing)
    }

    #[tokio::test]
    async fn verifies_signature_scope_and_expiration() {
        let (grant, signing) = sample_grant("key-1");
        let verifier = Ed25519OfflineGrantVerifier::new(
            [("key-1".to_owned(), signing.verifying_key())].into_iter().collect()
        );
        let binding = OfflineGrantBinding {
            tenant_id: "tenant-1".into(), actor_id: "actor-1".into(), device_id: "device-1".into(),
        };
        let verified = verifier.verify(&grant, &binding, TrustedOfflineTime { unix_seconds: 150 }).await.unwrap();
        assert!(verified.permits("journal.local_commit", "journal.local_commit.v1"));
        assert_eq!(
            verifier.verify(&grant, &binding, TrustedOfflineTime { unix_seconds: 200 }).await,
            Err(OfflineAuthorizationError::Expired)
        );
    }

    #[tokio::test]
    async fn rejects_tampering_wrong_device_and_unknown_signing_key() {
        let (mut grant, signing) = sample_grant("key-1");
        let verifier = Ed25519OfflineGrantVerifier::new(
            [("key-1".to_owned(), signing.verifying_key())].into_iter().collect()
        );
        let binding = OfflineGrantBinding {
            tenant_id: "tenant-1".into(), actor_id: "actor-1".into(), device_id: "device-1".into(),
        };
        grant.permissions.insert("tenant.close_period".into());
        assert_eq!(
            verifier.verify(&grant, &binding, TrustedOfflineTime { unix_seconds: 150 }).await,
            Err(OfflineAuthorizationError::InvalidGrant)
        );
        let (grant, _) = sample_grant("unknown-key");
        assert_eq!(
            verifier.verify(&grant, &binding, TrustedOfflineTime { unix_seconds: 150 }).await,
            Err(OfflineAuthorizationError::VerifierUnavailable)
        );
        let wrong_device = OfflineGrantBinding { device_id: "other-device".into(), ..binding };
        let (grant, _) = sample_grant("key-1");
        assert_eq!(
            verifier.verify(&grant, &wrong_device, TrustedOfflineTime { unix_seconds: 150 }).await,
            Err(OfflineAuthorizationError::BindingMismatch)
        );
    }
}

/// Server-side issuer. Callers must obtain permission and data-scope claims from
/// current tenant membership; clients never choose their own grant privileges.
pub struct Ed25519OfflineGrantIssuer {
    key_id: String,
    signing_key: ed25519_dalek::SigningKey,
    max_lifetime_seconds: u64,
}

impl Ed25519OfflineGrantIssuer {
    pub fn new(
        key_id: impl Into<String>,
        signing_key: ed25519_dalek::SigningKey,
        max_lifetime_seconds: u64,
    ) -> Result<Self, OfflineAuthorizationError> {
        let key_id = key_id.into();
        if key_id.trim().is_empty() || max_lifetime_seconds == 0 || max_lifetime_seconds > 30 * 24 * 60 * 60 {
            return Err(OfflineAuthorizationError::InvalidGrant);
        }
        Ok(Self { key_id, signing_key, max_lifetime_seconds })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue(
        &self,
        tenant_id: &str,
        actor_id: &str,
        device_id: &str,
        now_unix: u64,
        requested_lifetime_seconds: u64,
        permissions: BTreeSet<String>,
        allowed_commands: BTreeSet<String>,
        data_scope: BTreeSet<String>,
    ) -> Result<OfflineAuthorizationGrant, OfflineAuthorizationError> {
        if tenant_id.trim().is_empty() || actor_id.trim().is_empty() || device_id.trim().is_empty()
            || requested_lifetime_seconds == 0 || requested_lifetime_seconds > self.max_lifetime_seconds
            || permissions.is_empty() || allowed_commands.is_empty() || data_scope.is_empty() {
            return Err(OfflineAuthorizationError::InvalidGrant);
        }
        let expires_at_unix = now_unix.checked_add(requested_lifetime_seconds)
            .ok_or(OfflineAuthorizationError::InvalidGrant)?;
        let mut grant = OfflineAuthorizationGrant {
            grant_id: uuid::Uuid::new_v4().to_string(),
            tenant_id: tenant_id.to_owned(),
            actor_id: actor_id.to_owned(),
            device_id: device_id.to_owned(),
            issued_at_unix: now_unix,
            not_before_unix: now_unix,
            expires_at_unix,
            permissions,
            allowed_commands,
            data_scope,
            signing_key_id: self.key_id.clone(),
            signature: Vec::new(),
        };
        use ed25519_dalek::Signer;
        grant.signature = self.signing_key.sign(
            &Ed25519OfflineGrantVerifier::canonical_claims(&grant)?
        ).to_bytes().to_vec();
        Ok(grant)
    }

    pub fn verifying_key(&self) -> VerifyingKey { self.signing_key.verifying_key() }
}

#[cfg(test)]
mod issuer_tests {
    use super::*;

    #[tokio::test]
    async fn issues_only_bounded_server_scoped_grants() {
        let signing = ed25519_dalek::SigningKey::from_bytes(&[13u8; 32]);
        let issuer = Ed25519OfflineGrantIssuer::new("active-key", signing, 86_400).unwrap();
        let grant = issuer.issue(
            "tenant", "actor", "device", 1_000, 3_600,
            ["journal.local_commit".to_owned()].into_iter().collect(),
            ["journal.local_commit.v1".to_owned()].into_iter().collect(),
            ["accounting.read".to_owned()].into_iter().collect(),
        ).unwrap();
        let verifier = Ed25519OfflineGrantVerifier::new(
            [("active-key".to_owned(), issuer.verifying_key())].into_iter().collect()
        );
        let binding = OfflineGrantBinding {
            tenant_id: "tenant".into(), actor_id: "actor".into(), device_id: "device".into(),
        };
        assert!(verifier.verify(&grant, &binding, TrustedOfflineTime { unix_seconds: 1_001 }).await.is_ok());
        assert!(issuer.issue(
            "tenant", "actor", "device", 1_000, 86_401,
            ["p".to_owned()].into_iter().collect(),
            ["c".to_owned()].into_iter().collect(),
            ["d".to_owned()].into_iter().collect(),
        ).is_err());
    }
}
