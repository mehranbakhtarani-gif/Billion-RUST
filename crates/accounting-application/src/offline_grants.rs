//! Server-issued, device-bound offline capability grants.
//! Privileges are derived from current tenant membership; clients cannot choose claims.
use std::collections::BTreeSet;

use async_trait::async_trait;

use crate::{
    context::AuthenticatedContext,
    offline_authorization::{OfflineAuthorizationError, OfflineAuthorizationGrant},
    ports::RepositoryError,
};

const MAX_GRANT_LIFETIME_SECONDS: u64 = 30 * 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineGrantClaims {
    pub issued_at_unix: u64,
    pub permissions: BTreeSet<String>,
    pub allowed_commands: BTreeSet<String>,
    pub data_scope: BTreeSet<String>,
}

#[async_trait]
pub trait OfflineGrantRepository: Send + Sync {
    /// Returns None unless the actor has offline.grant.issue, is an active
    /// tenant member, and the target device is actively enrolled to that actor.
    /// Returned capabilities must be derived exclusively from current DB grants.
    async fn load_current_claims(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<Option<OfflineGrantClaims>, RepositoryError>;

    /// Re-checks current membership/device permission and appends the issuance
    /// audit event before the grant is returned to the caller.
    async fn record_issued(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        grant_id: &str,
        expires_at_unix: u64,
        claims: &OfflineGrantClaims,
    ) -> Result<(), RepositoryError>;
}

pub trait OfflineGrantSigner: Send + Sync {
    fn issue(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        claims: OfflineGrantClaims,
        requested_lifetime_seconds: u64,
    ) -> Result<OfflineAuthorizationGrant, OfflineAuthorizationError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineGrantCommandError {
    Forbidden,
    InvalidRequest,
    Repository(RepositoryError),
    Signing(OfflineAuthorizationError),
}

#[async_trait]
pub trait OfflineGrantService: Send + Sync {
    async fn issue(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        requested_lifetime_seconds: u64,
    ) -> Result<OfflineAuthorizationGrant, OfflineGrantCommandError>;
}

pub struct OfflineGrantCommands<R, S> {
    repository: R,
    signer: S,
}

impl<R, S> OfflineGrantCommands<R, S>
where
    R: OfflineGrantRepository,
    S: OfflineGrantSigner,
{
    pub fn new(repository: R, signer: S) -> Self { Self { repository, signer } }
}

#[async_trait]
impl<R, S> OfflineGrantService for OfflineGrantCommands<R, S>
where
    R: OfflineGrantRepository,
    S: OfflineGrantSigner,
{
    async fn issue(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        requested_lifetime_seconds: u64,
    ) -> Result<OfflineAuthorizationGrant, OfflineGrantCommandError> {
        if device_id.trim().is_empty()
            || requested_lifetime_seconds == 0
            || requested_lifetime_seconds > MAX_GRANT_LIFETIME_SECONDS {
            return Err(OfflineGrantCommandError::InvalidRequest);
        }
        let claims = self.repository.load_current_claims(context, device_id).await
            .map_err(OfflineGrantCommandError::Repository)?
            .ok_or(OfflineGrantCommandError::Forbidden)?;
        if !claims.permissions.contains("journal.local_commit")
            || !claims.allowed_commands.contains("journal.local_commit.v1")
            || !claims.data_scope.contains("journal") {
            return Err(OfflineGrantCommandError::Forbidden);
        }
        let grant = self.signer.issue(context, device_id, claims.clone(), requested_lifetime_seconds)
            .map_err(OfflineGrantCommandError::Signing)?;
        self.repository.record_issued(
            context, device_id, &grant.grant_id, grant.expires_at_unix, &claims,
        ).await.map_err(OfflineGrantCommandError::Repository)?;
        Ok(grant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use crate::context::AuthenticatedContext;

    struct FakeRepository(Option<OfflineGrantClaims>);
    #[async_trait]
    impl OfflineGrantRepository for FakeRepository {
        async fn load_current_claims(&self, _: &AuthenticatedContext, _: &str) -> Result<Option<OfflineGrantClaims>, RepositoryError> {
            Ok(self.0.clone())
        }
        async fn record_issued(&self, _: &AuthenticatedContext, _: &str, _: &str, _: u64, _: &OfflineGrantClaims) -> Result<(), RepositoryError> {
            Ok(())
        }
    }

    struct FakeSigner;
    impl OfflineGrantSigner for FakeSigner {
        fn issue(
            &self, context: &AuthenticatedContext, device_id: &str,
            claims: OfflineGrantClaims, lifetime: u64,
        ) -> Result<OfflineAuthorizationGrant, OfflineAuthorizationError> {
            Ok(OfflineAuthorizationGrant {
                grant_id: "grant-test".into(),
                tenant_id: context.tenant_id().into(),
                actor_id: context.actor_id().into(),
                device_id: device_id.into(),
                issued_at_unix: claims.issued_at_unix,
                not_before_unix: claims.issued_at_unix,
                expires_at_unix: claims.issued_at_unix + lifetime,
                permissions: claims.permissions,
                allowed_commands: claims.allowed_commands,
                data_scope: claims.data_scope,
                signing_key_id: "test".into(),
                signature: vec![1; 64],
            })
        }
    }

    fn claims() -> OfflineGrantClaims {
        OfflineGrantClaims {
            issued_at_unix: 1_000,
            permissions: ["journal.local_commit".into(), "sync.push".into(), "sync.pull".into()].into_iter().collect::<BTreeSet<_>>(),
            allowed_commands: ["journal.local_commit.v1".into(), "sync.push.v1".into(), "sync.pull.v1".into()].into_iter().collect(),
            data_scope: ["journal".into()].into_iter().collect(),
        }
    }

    #[tokio::test]
    async fn issues_only_server_derived_device_bound_grants() {
        let context = AuthenticatedContext::new("tenant-1", "actor-1").unwrap();
        let commands = OfflineGrantCommands::new(FakeRepository(Some(claims())), FakeSigner);
        let grant = commands.issue(&context, "device-1", 3_600).await.unwrap();
        assert_eq!(grant.tenant_id, "tenant-1");
        assert_eq!(grant.actor_id, "actor-1");
        assert_eq!(grant.device_id, "device-1");
        assert_eq!(grant.expires_at_unix, 4_600);
        assert!(grant.permissions.contains("journal.local_commit"));
    }

    #[tokio::test]
    async fn refuses_missing_capability_and_unbounded_lifetimes() {
        let context = AuthenticatedContext::new("tenant-1", "actor-1").unwrap();
        let denied = OfflineGrantCommands::new(FakeRepository(None), FakeSigner);
        assert_eq!(denied.issue(&context, "device-1", 3_600).await, Err(OfflineGrantCommandError::Forbidden));
        let commands = OfflineGrantCommands::new(FakeRepository(Some(claims())), FakeSigner);
        assert_eq!(commands.issue(&context, "device-1", MAX_GRANT_LIFETIME_SECONDS + 1).await, Err(OfflineGrantCommandError::InvalidRequest));
    }
}
