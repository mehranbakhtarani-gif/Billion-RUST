//! Offline authorization contracts shared by local and server-side use cases.
//!
//! A grant is a signed capability, not a cached bearer token. Cryptographic
//! verification, device-key binding and rollback-resistant time evaluation are
//! Infrastructure responsibilities.

use async_trait::async_trait;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineAuthorizationGrant {
    pub grant_id: String,
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
    pub issued_at_unix: u64,
    pub not_before_unix: u64,
    pub expires_at_unix: u64,
    pub permissions: BTreeSet<String>,
    pub allowed_commands: BTreeSet<String>,
    pub data_scope: BTreeSet<String>,
    pub signing_key_id: String,
    /// Opaque signature bytes. The Application layer never interprets them.
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineGrantBinding {
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
}

/// Time supplied by a trusted Infrastructure clock policy. Implementations
/// must detect wall-clock rollback using a persisted server-time/monotonic
/// anchor where the platform supports it; callers must not pass raw UI time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustedOfflineTime {
    pub unix_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedOfflineAuthorization {
    pub grant_id: String,
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
    pub expires_at_unix: u64,
    pub permissions: BTreeSet<String>,
    pub allowed_commands: BTreeSet<String>,
    pub data_scope: BTreeSet<String>,
}

impl VerifiedOfflineAuthorization {
    pub fn permits(&self, permission: &str, command: &str) -> bool {
        self.permissions.contains(permission) && self.allowed_commands.contains(command)
    }

    pub fn permits_data_scope(&self, scope: &str) -> bool {
        self.data_scope.contains(scope) || self.data_scope.contains("*")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineAuthorizationError {
    InvalidGrant,
    BindingMismatch,
    NotYetValid,
    Expired,
    ClockUntrusted,
    VerifierUnavailable,
}

/// Infrastructure verifies the server signature, key status, exact tenant /
/// actor / device binding, validity interval and anti-clock-rollback policy.
/// No bearer or refresh token is stored in this capability.
#[async_trait]
pub trait OfflineAuthorizationVerifier: Send + Sync {
    async fn verify(
        &self,
        grant: &OfflineAuthorizationGrant,
        binding: &OfflineGrantBinding,
        trusted_time: TrustedOfflineTime,
    ) -> Result<VerifiedOfflineAuthorization, OfflineAuthorizationError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_requires_both_permission_and_command() {
        let verified = VerifiedOfflineAuthorization {
            grant_id: "grant-1".into(),
            tenant_id: "tenant-1".into(),
            actor_id: "actor-1".into(),
            device_id: "device-1".into(),
            expires_at_unix: 2_000,
            permissions: ["journal.create_draft".to_owned()].into_iter().collect(),
            allowed_commands: ["journal.local_commit.v1".to_owned()].into_iter().collect(),
            data_scope: ["accounting.read".to_owned()].into_iter().collect(),
        };

        assert!(verified.permits("journal.create_draft", "journal.local_commit.v1"));
        assert!(!verified.permits("journal.post", "journal.local_commit.v1"));
        assert!(!verified.permits("journal.create_draft", "tenant.close_period.v1"));
        assert!(verified.permits_data_scope("accounting.read"));
        assert!(!verified.permits_data_scope("payroll.write"));
    }

    #[test]
    fn grant_binding_is_explicitly_device_and_tenant_scoped() {
        let binding = OfflineGrantBinding {
            tenant_id: "tenant-a".into(),
            actor_id: "actor-a".into(),
            device_id: "device-a".into(),
        };
        assert_eq!(binding.tenant_id, "tenant-a");
        assert_eq!(binding.device_id, "device-a");
    }
}
