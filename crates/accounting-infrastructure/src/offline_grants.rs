//! PostgreSQL-backed offline grant claim derivation and Ed25519 signing adapter.
use std::collections::BTreeSet;

use async_trait::async_trait;
use sqlx::{postgres::PgPool, Row};
use uuid::Uuid;

use accounting_application::{
    context::AuthenticatedContext,
    offline_grants::{OfflineGrantClaims, OfflineGrantRepository, OfflineGrantSigner},
    offline_authorization::{OfflineAuthorizationError, OfflineAuthorizationGrant},
    ports::RepositoryError,
};

use crate::offline_auth::Ed25519OfflineGrantIssuer;

#[derive(Clone)]
pub struct PgOfflineGrantRepository {
    pool: PgPool,
}

impl PgOfflineGrantRepository {
    pub fn new(pool: PgPool) -> Self { Self { pool } }
}

#[async_trait]
impl OfflineGrantRepository for PgOfflineGrantRepository {
    async fn load_current_claims(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<Option<OfflineGrantClaims>, RepositoryError> {
        let tenant = Uuid::parse_str(context.tenant_id())
            .map_err(|_| RepositoryError::new("invalid_identifier", "tenant identifier is invalid"))?;
        let actor = Uuid::parse_str(context.actor_id())
            .map_err(|_| RepositoryError::new("invalid_identifier", "actor identifier is invalid"))?;
        let device = Uuid::parse_str(device_id)
            .map_err(|_| RepositoryError::new("invalid_identifier", "device identifier is invalid"))?;

        let mut tx = self.pool.begin().await
            .map_err(|_| RepositoryError::new("database_unavailable", "could not begin tenant grant transaction"))?;
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx).await
            .map_err(|_| RepositoryError::new("database_unavailable", "could not establish tenant scope"))?;

        let rows = sqlx::query(
            "SELECT rp.permission_key,
                    floor(extract(epoch from clock_timestamp()))::bigint AS issued_at_unix
             FROM tenants t
             JOIN tenant_memberships m ON m.tenant_id=t.id
             JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
             JOIN tenant_devices d ON d.tenant_id=m.tenant_id AND d.actor_user_id=m.user_id
             WHERE t.id=$1 AND t.status='active'
               AND m.user_id=$2 AND m.status='active'
               AND d.device_id=$3 AND d.revoked_at IS NULL
               AND rp.permission_key IN (
                   'offline.grant.issue','journal.create_draft','sync.push','sync.pull'
               )"
        ).bind(tenant).bind(actor).bind(device)
         .fetch_all(&mut *tx).await
         .map_err(|_| RepositoryError::new("database_unavailable", "could not load current grant permissions"))?;

        let mut current = BTreeSet::<String>::new();
        let mut issued_at_unix = None;
        for row in rows {
            let permission: String = row.try_get("permission_key")
                .map_err(|_| RepositoryError::new("database_unavailable", "grant permission row is invalid"))?;
            let issued_at: i64 = row.try_get("issued_at_unix")
                .map_err(|_| RepositoryError::new("database_unavailable", "database time is unavailable"))?;
            issued_at_unix = Some(u64::try_from(issued_at)
                .map_err(|_| RepositoryError::new("invalid_server_time", "database time is invalid"))?);
            current.insert(permission);
        }
        tx.commit().await
            .map_err(|_| RepositoryError::new("database_unavailable", "grant permission transaction failed"))?;

        if !current.contains("offline.grant.issue") || !current.contains("journal.create_draft") {
            return Ok(None);
        }
        let mut permissions = BTreeSet::new();
        let mut allowed_commands = BTreeSet::new();
        let mut data_scope = BTreeSet::new();
        permissions.insert("journal.local_commit".to_owned());
        allowed_commands.insert("journal.local_commit.v1".to_owned());
        data_scope.insert("journal".to_owned());

        if current.contains("sync.push") {
            permissions.insert("sync.push".to_owned());
            allowed_commands.insert("sync.push.v1".to_owned());
        }
        if current.contains("sync.pull") {
            permissions.insert("sync.pull".to_owned());
            allowed_commands.insert("sync.pull.v1".to_owned());
        }
        Ok(Some(OfflineGrantClaims {
            issued_at_unix: issued_at_unix
                .ok_or_else(|| RepositoryError::new("invalid_server_time", "database time was not returned"))?,
            permissions,
            allowed_commands,
            data_scope,
        }))
    }

    async fn record_issued(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        grant_id: &str,
        expires_at_unix: u64,
        claims: &OfflineGrantClaims,
    ) -> Result<(), RepositoryError> {
        let tenant = Uuid::parse_str(context.tenant_id())
            .map_err(|_| RepositoryError::new("invalid_identifier", "tenant identifier is invalid"))?;
        let actor = Uuid::parse_str(context.actor_id())
            .map_err(|_| RepositoryError::new("invalid_identifier", "actor identifier is invalid"))?;
        let device = Uuid::parse_str(device_id)
            .map_err(|_| RepositoryError::new("invalid_identifier", "device identifier is invalid"))?;
        let grant = Uuid::parse_str(grant_id)
            .map_err(|_| RepositoryError::new("invalid_identifier", "grant identifier is invalid"))?;
        let expires_at = i64::try_from(expires_at_unix)
            .map_err(|_| RepositoryError::new("invalid_server_time", "grant expiry is out of range"))?;

        let mut tx = self.pool.begin().await
            .map_err(|_| RepositoryError::new("database_unavailable", "could not begin grant audit transaction"))?;
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx).await
            .map_err(|_| RepositoryError::new("database_unavailable", "could not establish tenant scope"))?;
        let mut required_permissions = vec![
            "offline.grant.issue".to_owned(),
            "journal.create_draft".to_owned(),
        ];
        if claims.permissions.contains("sync.push") {
            required_permissions.push("sync.push".to_owned());
        }
        if claims.permissions.contains("sync.pull") {
            required_permissions.push("sync.pull".to_owned());
        }
        let authorized: bool = sqlx::query_scalar(
            "SELECT
                EXISTS (SELECT 1 FROM tenants WHERE id=$1 AND status='active')
                AND EXISTS (SELECT 1 FROM tenant_memberships
                            WHERE tenant_id=$1 AND user_id=$2 AND status='active')
                AND EXISTS (SELECT 1 FROM tenant_devices
                            WHERE tenant_id=$1 AND device_id=$3
                              AND actor_user_id=$2 AND revoked_at IS NULL)
                AND NOT EXISTS (
                    SELECT 1 FROM unnest($4::text[]) required(permission_key)
                    WHERE NOT EXISTS (
                        SELECT 1 FROM tenant_memberships m
                        JOIN tenant_role_permissions rp
                          ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                        WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                          AND rp.permission_key=required.permission_key
                    )
                )"
        ).bind(tenant).bind(actor).bind(device).bind(required_permissions)
         .fetch_one(&mut *tx).await
            .map_err(|_| RepositoryError::new("database_unavailable", "could not re-check offline grant authorization"))?;
        if !authorized {
            return Err(RepositoryError::new("forbidden", "offline grant permission or device enrollment was revoked"));
        }
        sqlx::query(
            "INSERT INTO audit_events
             (tenant_id,id,actor_user_id,action_key,aggregate_type,aggregate_id,correlation_id,metadata)
             VALUES ($1,$2,$3,'offline.grant.issued','offline_grant',$4,$5,$6)"
        ).bind(tenant).bind(Uuid::new_v4()).bind(actor).bind(device).bind(grant)
         .bind(serde_json::json!({
             "grant_id": grant_id,
             "device_id": device_id,
             "expires_at_unix": expires_at,
             "permissions": claims.permissions,
             "allowed_commands": claims.allowed_commands,
             "data_scope": claims.data_scope
         }))
         .execute(&mut *tx).await
         .map_err(|_| RepositoryError::new("database_unavailable", "could not audit offline grant issuance"))?;
        tx.commit().await
            .map_err(|_| RepositoryError::new("database_unavailable", "offline grant audit transaction failed"))?;
        Ok(())
    }
}

pub struct Ed25519OfflineGrantSignerAdapter {
    issuer: Ed25519OfflineGrantIssuer,
}

impl Ed25519OfflineGrantSignerAdapter {
    pub fn new(issuer: Ed25519OfflineGrantIssuer) -> Self { Self { issuer } }
}

impl OfflineGrantSigner for Ed25519OfflineGrantSignerAdapter {
    fn issue(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        claims: OfflineGrantClaims,
        requested_lifetime_seconds: u64,
    ) -> Result<OfflineAuthorizationGrant, OfflineAuthorizationError> {
        self.issuer.issue(
            context.tenant_id(),
            context.actor_id(),
            device_id,
            claims.issued_at_unix,
            requested_lifetime_seconds,
            claims.permissions,
            claims.allowed_commands,
            claims.data_scope,
        )
    }
}
