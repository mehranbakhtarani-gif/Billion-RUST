//! PostgreSQL adapters for the application-owned accounting ports.
//! All operations establish transaction-local tenant scope before touching tenant data.

pub mod offline_grants;
pub mod sync_worker;
pub use sync_worker::{PgSyncValidationTenantScheduler, PgSyncValidationWorker, SyncValidationWorkerRun};
pub use offline_grants::{Ed25519OfflineGrantSignerAdapter, PgOfflineGrantRepository};

pub mod kms;
pub use kms::{KmsBackedTenantPayloadDecryptor, KmsKeyUnwrapper, PgTenantDataKeyUnwrapper, TenantDataKeyUnwrapper, TenantKeyUnwrapError};

pub mod oidc;
#[rustfmt::skip]
pub mod offline_auth;
pub use offline_auth::{Ed25519OfflineGrantIssuer, Ed25519OfflineGrantVerifier};
pub use oidc::{OidcBearerVerifier, OidcVerifierBuildError, OidcVerifierConfig};
use std::str::FromStr;

use accounting_application::{
    context::AuthenticatedContext,
    offline::{DeviceEnrollmentChallenge, DeviceEnrollmentRepository, DeviceEnrollmentRequest, EnrolledDevice, LocalOperationEnvelope, PulledRecord, SyncDisposition, SyncIngressRepository, SyncPullPage, SyncPushResult},
    sync_validation::{PendingSyncOperation, SyncTerminalDecision, SyncValidationContext, SyncValidationRepository},
    ports::{
        AccountingReadRepository, AccountingUnitOfWork, AuthorizationError, JournalPostingAuthorizer,
        JournalPostingTransaction, LedgerRecord, PartyDirectoryReadRepository, RepositoryError, IdempotencyClaim, IdempotencyError, TenantIdentityRepository,
    },
};
use accounting_domain::{
    account::{Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts},
    date::{FiscalPeriod, JalaliDate},
    journal::{JournalEntry, JournalLine, JournalStatus},
    ledger::LedgerEntryKind,
    money::{Currency, Money},
    PostingPolicy, validate_for_posting,
};
use async_trait::async_trait;
use sqlx::{postgres::PgRow, PgPool, Postgres, Row, Transaction};
use uuid::Uuid;
use rand_core::{OsRng, RngCore};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Clone)]
pub struct PgAccountingStore {
    pool: PgPool,
}

impl PgAccountingStore {
    pub fn new(pool: PgPool) -> Self { Self { pool } }
    pub fn pool(&self) -> &PgPool { &self.pool }
}

fn repository_error(code: &str, message: impl std::fmt::Debug) -> RepositoryError {
    RepositoryError::new(code, format!("{message:?}"))
}
fn database<T>(value: Result<T, sqlx::Error>) -> Result<T, RepositoryError> {
    value.map_err(|error| repository_error("database_error", error))
}
fn parse_uuid(value: &str, field: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(value).map_err(|_| repository_error("invalid_identifier", format!("{field} must be a UUID")))
}
fn parse_i128_numeric(value: &str, field: &str) -> Result<i128, RepositoryError> {
    value.parse::<i128>().map_err(|_| {
        repository_error(
            "invalid_money",
            format!("{field} amount is outside the i128 range"),
        )
    })
}

struct AuditEvent<'a> {
    tenant_id: Uuid,
    actor_id: Option<Uuid>,
    action_key: &'a str,
    aggregate_type: &'a str,
    aggregate_id: Uuid,
    correlation_id: Option<Uuid>,
    metadata: serde_json::Value,
}

async fn append_audit_event(
    tx: &mut Transaction<'static, Postgres>,
    event: AuditEvent<'_>,
) -> Result<(), RepositoryError> {
    database(sqlx::query(
        "INSERT INTO audit_events
         (tenant_id, id, actor_user_id, action_key, aggregate_type, aggregate_id, correlation_id, metadata)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"
    )
    .bind(event.tenant_id)
    .bind(Uuid::new_v4())
    .bind(event.actor_id)
    .bind(event.action_key)
    .bind(event.aggregate_type)
    .bind(event.aggregate_id)
    .bind(event.correlation_id)
    .bind(event.metadata)
    .execute(&mut **tx).await)?;
    Ok(())
}

fn date_from_key(value: i32) -> Result<JalaliDate, RepositoryError> {
    if value <= 0 { return Err(repository_error("invalid_date", "Jalali date key is not positive")); }
    JalaliDate::new((value / 10_000) as u16, ((value / 100) % 100) as u8, (value % 100) as u8)
        .map_err(|error| repository_error("invalid_date", error))
}
fn date_key(value: JalaliDate) -> i32 {
    i32::from(value.year) * 10_000 + i32::from(value.month) * 100 + i32::from(value.day)
}
fn map_account_enum(value: &str, field: &str) -> Result<(), RepositoryError> {
    let valid = match field {
        "level" => matches!(value, "group" | "general" | "subsidiary" | "detail"),
        "account_group" => matches!(value, "asset" | "liability" | "equity" | "revenue" | "expense"),
        "normal_side" => matches!(value, "debit" | "credit"),
        _ => false,
    };
    if valid { Ok(()) } else { Err(repository_error("invalid_account_data", format!("unknown {field}: {value}"))) }
}
fn account_from_row(row: &PgRow) -> Result<Account, RepositoryError> {
    let code: String = database(row.try_get("code"))?;
    let title: String = database(row.try_get("title"))?;
    let level: String = database(row.try_get("level"))?;
    let parent_code: Option<String> = database(row.try_get("parent_code"))?;
    let group: String = database(row.try_get("account_group"))?;
    let normal_side: String = database(row.try_get("normal_side"))?;
    let requires_party: bool = database(row.try_get("requires_party"))?;
    let active: bool = database(row.try_get("is_active"))?;
    map_account_enum(&level, "level")?;
    map_account_enum(&group, "account_group")?;
    map_account_enum(&normal_side, "normal_side")?;
    Ok(Account {
        code, title,
        level: match level.as_str() { "group" => AccountLevel::Group, "general" => AccountLevel::General, "subsidiary" => AccountLevel::Subsidiary, _ => AccountLevel::Detail },
        parent_code,
        group: match group.as_str() { "asset" => AccountGroup::Asset, "liability" => AccountGroup::Liability, "equity" => AccountGroup::Equity, "revenue" => AccountGroup::Revenue, _ => AccountGroup::Expense },
        normal_side: if normal_side == "debit" { AccountNormalSide::Debit } else { AccountNormalSide::Credit },
        requires_party, active,
    })
}

async fn begin_tenant_transaction(pool: &PgPool, tenant_id: &str) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let tenant = parse_uuid(tenant_id, "tenant_id")?;
    let mut tx = database(pool.begin().await)?;
    database(sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string()).execute(&mut *tx).await)?;
    Ok(tx)
}

async fn acquire_advisory_lock(
    tx: &mut Transaction<'static, Postgres>,
    scope: &str,
    tenant: Uuid,
    object: &str,
) -> Result<(), sqlx::Error> {
    let lock_key = format!("billion-rust:{scope}:{tenant}:{object}");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(lock_key)
        .fetch_one(&mut **tx)
        .await?;
    Ok(())
}

async fn load_chart(tx: &mut Transaction<'static, Postgres>, tenant: Uuid, lock_rows: bool) -> Result<ChartOfAccounts, RepositoryError> {
    if lock_rows {
        database(acquire_advisory_lock(tx, "chart", tenant, "all").await)?;
    }
    let statement = "SELECT a.code, a.title, a.level, p.code AS parent_code, a.account_group, a.normal_side, a.requires_party, a.is_active \
         FROM accounts a LEFT JOIN accounts p ON p.tenant_id = a.tenant_id AND p.id = a.parent_account_id \
         WHERE a.tenant_id = $1 ORDER BY a.code";
    let rows = database(sqlx::query(statement).bind(tenant).fetch_all(&mut **tx).await)?;
    let accounts = rows.iter().map(account_from_row).collect::<Result<Vec<_>, _>>()?;
    ChartOfAccounts::new(accounts).map_err(|error| repository_error("invalid_chart_of_accounts", error))
}
async fn load_journal(
    tx: &mut Transaction<'static, Postgres>,
    tenant: Uuid,
    journal_id: Uuid,
    for_update: bool,
) -> Result<Option<(JournalEntry, LedgerEntryKind)>, RepositoryError> {
    if for_update {
        database(acquire_advisory_lock(tx, "journal", tenant, &journal_id.to_string()).await)?;
    }
    let statement = "SELECT id::text AS id, document_number, jalali_date, description, status, entry_kind, currency, amount_scale \
         FROM journal_entries WHERE tenant_id = $1 AND id = $2";
    let Some(header) = database(sqlx::query(statement).bind(tenant).bind(journal_id).fetch_optional(&mut **tx).await)? else {
        return Ok(None);
    };
    let id: String = database(header.try_get("id"))?;
    let document_number: String = database(header.try_get("document_number"))?;
    let date: i32 = database(header.try_get("jalali_date"))?;
    let description: String = database(header.try_get("description"))?;
    let status: String = database(header.try_get("status"))?;
    let kind: String = database(header.try_get("entry_kind"))?;
    let currency: String = database(header.try_get("currency"))?;
    let scale: i16 = database(header.try_get("amount_scale"))?;
    let currency = Currency::from_str(&currency).map_err(|error| repository_error("invalid_currency", error))?;
    let scale = u8::try_from(scale).map_err(|_| repository_error("invalid_money_scale", "negative money scale"))?;
    if scale > Money::MAX_SCALE {
        return Err(repository_error("invalid_money_scale", format!("scale {scale} exceeds Domain maximum")));
    }
    let date = date_from_key(date)?;
    let status = match status.as_str() {
        "draft" => JournalStatus::Draft,
        "posted" => JournalStatus::Posted,
        _ => return Err(repository_error("invalid_journal_status", status)),
    };
    let kind = match kind.as_str() {
        "regular" => LedgerEntryKind::Regular,
        "opening" => LedgerEntryKind::Opening,
        "closing" => LedgerEntryKind::Closing,
        _ => return Err(repository_error("invalid_ledger_entry_kind", kind)),
    };
    let line_query = "SELECT a.code AS account_code, l.description, l.debit_minor_units::text AS debit_units, \
         l.credit_minor_units::text AS credit_units, l.party_id::text AS party_id, \
         l.cost_center_id::text AS cost_center_id, l.project_id::text AS project_id \
         FROM journal_lines l JOIN accounts a ON a.tenant_id = l.tenant_id AND a.id = l.account_id \
         WHERE l.tenant_id = $1 AND l.journal_id = $2 ORDER BY l.line_number";
    let rows = database(sqlx::query(line_query).bind(tenant).bind(journal_id).fetch_all(&mut **tx).await)?;
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let account_code: String = database(row.try_get("account_code"))?;
        let line_description: String = database(row.try_get("description"))?;
        let debit_text: String = database(row.try_get("debit_units"))?;
        let credit_text: String = database(row.try_get("credit_units"))?;
        let debit = parse_i128_numeric(&debit_text, "debit")?;
        let credit = parse_i128_numeric(&credit_text, "credit")?;
        let party_id: Option<String> = database(row.try_get("party_id"))?;
        let cost_center_id: Option<String> = database(row.try_get("cost_center_id"))?;
        let project_id: Option<String> = database(row.try_get("project_id"))?;
        lines.push(JournalLine {
            account_code, description: line_description,
            debit: Money::new(debit, currency, scale).map_err(|error| repository_error("invalid_money", error))?,
            credit: Money::new(credit, currency, scale).map_err(|error| repository_error("invalid_money", error))?,
            party_id, cost_center_id, project_id,
        });
    }
    Ok(Some((JournalEntry { id, document_number, date, description, status, lines }, kind)))
}

async fn has_posting_permission(
    tx: &mut Transaction<'static, Postgres>,
    tenant: Uuid,
    actor: Uuid,
    serialize_authorization_changes: bool,
) -> Result<bool, sqlx::Error> {
    if serialize_authorization_changes {
        acquire_advisory_lock(tx, "membership", tenant, &actor.to_string()).await?;
    }
    let membership = sqlx::query(
        "SELECT role_id FROM tenant_memberships \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active'"
    )
    .bind(tenant)
    .bind(actor)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(membership) = membership else {
        return Ok(false);
    };
    let role_id: Uuid = membership.try_get("role_id")?;

    if serialize_authorization_changes {
        acquire_advisory_lock(tx, "role-permissions", tenant, &role_id.to_string()).await?;
    }
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenant_role_permissions \
         WHERE tenant_id = $1 AND role_id = $2 AND permission_key = 'journal.post')"
    )
    .bind(tenant)
    .bind(role_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(allowed)
}

#[async_trait]
impl TenantIdentityRepository for PgAccountingStore {
    async fn resolve_active_membership(
        &self,
        identity_issuer: &str,
        identity_subject: &str,
        tenant_id: &str,
    ) -> Result<Option<AuthenticatedContext>, RepositoryError> {
        if identity_issuer.trim().is_empty() || identity_subject.trim().is_empty() {
            return Err(repository_error("invalid_identity", "verified identity issuer and subject are required"));
        }
        let tenant = parse_uuid(tenant_id, "tenant_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, tenant_id).await?;
        let row = database(sqlx::query(
            "SELECT u.id::text AS actor_id
             FROM app_users u
             JOIN tenant_memberships m ON m.user_id = u.id
             JOIN tenants t ON t.id = m.tenant_id
             WHERE u.identity_issuer = $1
               AND u.identity_subject = $2
               AND m.tenant_id = $3
               AND m.status = 'active'
               AND t.status = 'active'"
        )
        .bind(identity_issuer)
        .bind(identity_subject)
        .bind(tenant)
        .fetch_optional(&mut *tx)
        .await)?;
        database(tx.commit().await)?;
        let Some(row) = row else { return Ok(None); };
        let actor_id: String = database(row.try_get("actor_id"))?;
        let context = AuthenticatedContext::new(tenant.to_string(), actor_id)
            .map_err(|error| repository_error("invalid_authenticated_context", error))?;
        Ok(Some(context))
    }

    async fn has_permission(
        &self,
        context: &AuthenticatedContext,
        permission_key: &str,
    ) -> Result<bool, RepositoryError> {
        if permission_key.trim().is_empty() {
            return Err(repository_error("invalid_permission", "permission key is required"));
        }
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let allowed: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1
                FROM tenant_memberships m
                JOIN tenants t ON t.id = m.tenant_id
                JOIN tenant_role_permissions rp
                  ON rp.tenant_id = m.tenant_id AND rp.role_id = m.role_id
                WHERE m.tenant_id = $1
                  AND m.user_id = $2
                  AND m.status = 'active'
                  AND t.status = 'active'
                  AND rp.permission_key = $3
            )"
        )
        .bind(tenant)
        .bind(actor)
        .bind(permission_key)
        .fetch_one(&mut *tx)
        .await)?;
        database(tx.commit().await)?;
        Ok(allowed)
    }
}

#[async_trait]
impl AccountingReadRepository for PgAccountingStore {
    async fn load_chart_of_accounts(&self, context: &AuthenticatedContext) -> Result<ChartOfAccounts, RepositoryError> {
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let failed_dependency: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1
                FROM sync_operations o
                CROSS JOIN LATERAL jsonb_array_elements_text(o.dependencies) dependency(operation_id)
                JOIN sync_operation_decisions outcome
                  ON outcome.tenant_id=o.tenant_id
                 AND outcome.operation_id=dependency.operation_id::uuid
                WHERE o.tenant_id=$1 AND o.operation_id=$2
                  AND outcome.disposition IN ('conflict','rejected')
            )"
        ).bind(tenant).bind(parse_uuid(&operation.operation_id, "operation_id")?)
         .fetch_one(&mut *tx).await)?;
        if failed_dependency {
            return Err(repository_error("dependency_failed", "a prerequisite synchronization operation was not accepted"));
        }
        let chart = load_chart(&mut tx, tenant, false).await?;
        database(tx.commit().await)?;
        Ok(chart)
    }

    async fn load_ledger_records(
        &self, context: &AuthenticatedContext, through_date: JalaliDate, include_drafts: bool,
    ) -> Result<Vec<LedgerRecord>, RepositoryError> {
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let ids = database(sqlx::query(
            "SELECT id::text AS id FROM journal_entries WHERE tenant_id = $1 AND jalali_date <= $2 \
             AND ($3 OR status = 'posted') ORDER BY jalali_date, id"
        ).bind(tenant).bind(date_key(through_date)).bind(include_drafts).fetch_all(&mut *tx).await)?;
        let mut records = Vec::with_capacity(ids.len());
        for row in ids {
            let id: String = database(row.try_get("id"))?;
            let id = parse_uuid(&id, "journal_id")?;
            if let Some((journal, kind)) = load_journal(&mut tx, tenant, id, false).await? {
                records.push(LedgerRecord { journal, kind });
            }
        }
        database(tx.commit().await)?;
        Ok(records)
    }
}

#[async_trait]
impl PartyDirectoryReadRepository for PgAccountingStore {
    async fn load_known_party_ids(&self, context: &AuthenticatedContext) -> Result<Vec<String>, RepositoryError> {
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let rows = database(sqlx::query("SELECT id::text AS id FROM parties WHERE tenant_id = $1 AND is_active = TRUE ORDER BY id")
            .bind(tenant).fetch_all(&mut *tx).await)?;
        let ids = rows.iter().map(|row| database(row.try_get::<String, _>("id"))).collect::<Result<Vec<_>, _>>()?;
        database(tx.commit().await)?;
        Ok(ids)
    }
}

#[async_trait]
impl JournalPostingAuthorizer for PgAccountingStore {
    async fn authorize_posting(&self, context: &AuthenticatedContext, journal_id: &str) -> Result<(), AuthorizationError> {
        if journal_id.trim().is_empty() {
            return Err(AuthorizationError::new("invalid_journal_id", "journal ID is required"));
        }
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")
            .map_err(|_| AuthorizationError::new("invalid_context", "tenant context is invalid"))?;
        let actor = parse_uuid(context.actor_id(), "actor_id")
            .map_err(|_| AuthorizationError::new("invalid_context", "actor context is invalid"))?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await
            .map_err(|_| AuthorizationError::new("authorization_unavailable", "authorization could not be verified"))?;
        let allowed = has_posting_permission(&mut tx, tenant, actor, false).await.unwrap_or(false);
        tx.rollback().await.map_err(|_| AuthorizationError::new("authorization_unavailable", "authorization transaction failed"))?;
        if allowed { Ok(()) } else { Err(AuthorizationError::new("forbidden", "active tenant membership with journal.post permission is required")) }
    }
}

struct PgPostingTransaction {
    tx: Option<Transaction<'static, Postgres>>,
    tenant_id: Uuid,
    actor_id: Uuid,
}

impl PgPostingTransaction {
    fn tx(&mut self) -> Result<&mut Transaction<'static, Postgres>, RepositoryError> {
        self.tx.as_mut().ok_or_else(|| repository_error("transaction_closed", "transaction is already closed"))
    }
}

#[async_trait]
impl JournalPostingTransaction for PgPostingTransaction {
    async fn claim_idempotency(&mut self, operation_key: &str, idempotency_key: &str, request_hash: &[u8; 32]) -> Result<IdempotencyClaim, IdempotencyError> {
        let tenant = self.tenant_id;
        let actor = self.actor_id;
        let inserted = sqlx::query(
            "INSERT INTO command_idempotency (tenant_id, actor_user_id, operation_key, idempotency_key, request_hash) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (tenant_id, actor_user_id, operation_key, idempotency_key) DO NOTHING"
        ).bind(tenant).bind(actor).bind(operation_key).bind(idempotency_key).bind(request_hash.as_slice())
            .execute(&mut **self.tx().map_err(IdempotencyError::Repository)?).await
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?;
        if inserted.rows_affected() == 1 { return Ok(IdempotencyClaim::Acquired); }

        let row = sqlx::query(
            "SELECT request_hash, response_status, response_body, (completed_at IS NOT NULL) AS is_completed \
             FROM command_idempotency WHERE tenant_id = $1 AND actor_user_id = $2 \
             AND operation_key = $3 AND idempotency_key = $4 FOR UPDATE"
        ).bind(tenant).bind(actor).bind(operation_key).bind(idempotency_key)
            .fetch_optional(&mut **self.tx().map_err(IdempotencyError::Repository)?).await
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?
            .ok_or_else(|| IdempotencyError::Repository(RepositoryError::new("idempotency_record_missing", "conflicting idempotency row was not visible in tenant scope")))?;

        let stored_hash: Vec<u8> = row.try_get("request_hash")
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?;
        if stored_hash.as_slice() != request_hash {
            return Err(IdempotencyError::KeyConflict);
        }
        let completed: bool = row.try_get("is_completed")
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?;
        if !completed { return Err(IdempotencyError::InProgress); }
        let status: Option<i32> = row.try_get("response_status")
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?;
        let body: Option<serde_json::Value> = row.try_get("response_body")
            .map_err(|error| IdempotencyError::Repository(repository_error("database_error", error)))?;
        if status != Some(200) {
            return Err(IdempotencyError::Repository(RepositoryError::new("idempotency_response_invalid", "completed posting response has an unexpected status")));
        }
        let body = body.ok_or_else(|| IdempotencyError::Repository(RepositoryError::new("idempotency_response_missing", "completed posting response body is missing")))?;
        let result = serde_json::from_value(body)
            .map_err(|error| IdempotencyError::Repository(repository_error("idempotency_response_invalid", error)))?;
        Ok(IdempotencyClaim::Replay(result))
    }

    async fn complete_idempotency(&mut self, operation_key: &str, idempotency_key: &str, request_hash: &[u8; 32], result: &accounting_application::dto::JournalPostingResultDto) -> Result<(), RepositoryError> {
        let body = serde_json::to_value(result).map_err(|error| repository_error("idempotency_response_encode_failed", error))?;
        let tenant = self.tenant_id;
        let actor = self.actor_id;
        let updated = database(sqlx::query(
            "UPDATE command_idempotency SET response_status = 200, response_body = $6, completed_at = now() \
             WHERE tenant_id = $1 AND actor_user_id = $2 AND operation_key = $3 AND idempotency_key = $4 \
             AND request_hash = $5 AND completed_at IS NULL"
        ).bind(tenant).bind(actor).bind(operation_key).bind(idempotency_key).bind(request_hash.as_slice()).bind(body)
            .execute(&mut **self.tx()?).await)?;
        if updated.rows_affected() != 1 {
            return Err(repository_error("idempotency_completion_conflict", "idempotency claim was missing or already completed"));
        }
        Ok(())
    }

    async fn authorize_posting(&mut self, actor_id: &str, _journal_id: &str) -> Result<(), AuthorizationError> {
        let actor = parse_uuid(actor_id, "actor_id")
            .map_err(|_| AuthorizationError::new("invalid_context", "actor context is invalid"))?;
        if actor != self.actor_id {
            return Err(AuthorizationError::new("invalid_context", "actor does not match transaction context"));
        }
        let tenant_id = self.tenant_id;
        let allowed = has_posting_permission(
            self.tx().map_err(|_| AuthorizationError::new("authorization_unavailable", "transaction is unavailable"))?,
            tenant_id,
            actor,
            true,
        )
        .await
        .map_err(|_| AuthorizationError::new("authorization_unavailable", "authorization could not be verified"))?;
        if allowed { Ok(()) } else { Err(AuthorizationError::new("forbidden", "active tenant membership with journal.post permission is required")) }
    }

    async fn load_journal_for_update(&mut self, journal_id: &str) -> Result<Option<JournalEntry>, RepositoryError> {
        let id = parse_uuid(journal_id, "journal_id")?;
        let tenant = self.tenant_id;
        Ok(load_journal(self.tx()?, tenant, id, true).await?.map(|(journal, _)| journal))
    }

    async fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError> {
        let tenant = self.tenant_id;
        load_chart(self.tx()?, tenant, true).await
    }

    async fn load_fiscal_period(&mut self, fiscal_year: u16) -> Result<FiscalPeriod, RepositoryError> {
        let tenant = self.tenant_id;
        database(acquire_advisory_lock(self.tx()?, "fiscal-period", tenant, &fiscal_year.to_string()).await)?;
        let row = database(sqlx::query(
            "SELECT locked_through_jalali, ends_on_jalali, status FROM fiscal_periods \
             WHERE tenant_id = $1 AND fiscal_year = $2"
        ).bind(tenant).bind(i16::try_from(fiscal_year).map_err(|_| repository_error("invalid_fiscal_year", "fiscal year is out of range"))?)
            .fetch_optional(&mut **self.tx()?).await)?;
        let row = row.ok_or_else(|| repository_error("fiscal_period_not_found", "fiscal period does not exist"))?;
        let locked: Option<i32> = database(row.try_get("locked_through_jalali"))?;
        let ends: i32 = database(row.try_get("ends_on_jalali"))?;
        let status: String = database(row.try_get("status"))?;
        let locked = if status == "open" { locked } else { Some(ends) };
        let locked = locked.map(date_from_key).transpose()?;
        Ok(FiscalPeriod::new(fiscal_year, locked))
    }

    async fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError> {
        let journal_id = parse_uuid(&journal.id, "journal_id")?;
        let actor = self.actor_id;
        let tenant = self.tenant_id;
        let result = database(sqlx::query(
            "UPDATE journal_entries SET status = 'posted', posted_by = $3, posted_at = now(), \
             updated_at = now(), version = version + 1 WHERE tenant_id = $1 AND id = $2 AND status = 'draft'"
        ).bind(tenant).bind(journal_id).bind(actor).execute(&mut **self.tx()?).await)?;
        if result.rows_affected() != 1 {
            return Err(repository_error("journal_state_conflict", "journal was not in draft state at commit"));
        }
        database(sqlx::query(
            "INSERT INTO audit_events (tenant_id, id, actor_user_id, action_key, aggregate_type, aggregate_id) \
             VALUES ($1, $2, $3, 'journal.posted', 'journal', $4)"
        ).bind(tenant).bind(Uuid::new_v4()).bind(actor).bind(journal_id).execute(&mut **self.tx()?).await)?;
        Ok(())
    }

    async fn commit(mut self: Box<Self>) -> Result<(), RepositoryError> {
        let tx = self.tx.take().ok_or_else(|| repository_error("transaction_closed", "transaction is already closed"))?;
        database(tx.commit().await)
    }

    async fn rollback(mut self: Box<Self>) -> Result<(), RepositoryError> {
        let tx = self.tx.take().ok_or_else(|| repository_error("transaction_closed", "transaction is already closed"))?;
        database(tx.rollback().await)
    }
}

#[async_trait]
impl AccountingUnitOfWork for PgAccountingStore {
    async fn begin_transaction(&self, context: &AuthenticatedContext) -> Result<Box<dyn JournalPostingTransaction>, RepositoryError> {
        let tenant_id = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor_id = parse_uuid(context.actor_id(), "actor_id")?;
        let tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        Ok(Box::new(PgPostingTransaction { tx: Some(tx), tenant_id, actor_id }))
    }
}

#[async_trait]
impl SyncIngressRepository for PgAccountingStore {
    async fn receive_operation(
        &self,
        context: &AuthenticatedContext,
        operation: &LocalOperationEnvelope,
    ) -> Result<SyncPushResult, RepositoryError> {
        if operation.tenant_id != context.tenant_id()
            || operation.actor_id != context.actor_id()
            || operation.operation_id.trim().is_empty()
            || operation.aggregate_type.trim().is_empty()
            || operation.aggregate_id.trim().is_empty()
            || operation.aggregate_type.len() > 80
            || operation.aggregate_id.len() > 160
            || operation.schema_version != 1
            || operation.aggregate_revision == 0
            || operation.aggregate_revision > i64::MAX as u64
            || operation.device_sequence == 0
            || operation.device_sequence > i64::MAX as u64
            || operation.created_at_unix_ms > i64::MAX as u64
            || operation.encrypted_payload.is_empty()
            || operation.encrypted_payload.len() > 16 * 1024 * 1024
            || operation.dependencies.len() > 256
            || operation.device_signature.len() != 64 {
            return Err(repository_error("invalid_sync_operation", "operation envelope failed structural validation"));
        }
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let device = parse_uuid(&operation.device_id, "device_id")?;
        let operation_id = parse_uuid(&operation.operation_id, "operation_id")?;
        let mut dependency_ids = std::collections::BTreeSet::new();
        for dependency in &operation.dependencies {
            let dependency_id = parse_uuid(dependency, "dependency_id")?;
            if dependency_id == operation_id || !dependency_ids.insert(dependency_id) {
                return Err(repository_error("invalid_sync_dependency", "dependencies must be unique operation UUIDs and cannot include the operation itself"));
            }
        }

        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let permitted: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM tenant_memberships m
                JOIN tenants t ON t.id=m.tenant_id
                JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                  AND t.status='active' AND rp.permission_key='sync.push'
            )"
        ).bind(tenant).bind(actor).fetch_one(&mut *tx).await)?;
        if !permitted { return Err(repository_error("forbidden", "sync.push permission is required")); }

        let public_key: Vec<u8> = match database(sqlx::query_scalar(
            "SELECT signing_public_key FROM tenant_devices
             WHERE tenant_id=$1 AND device_id=$2 AND actor_user_id=$3 AND revoked_at IS NULL"
        ).bind(tenant).bind(device).bind(actor).fetch_optional(&mut *tx).await)? {
            Some(value) => value,
            None => return Err(repository_error("device_not_enrolled", "active enrolled device is required")),
        };
        let public_key: [u8; 32] = public_key.try_into()
            .map_err(|_| repository_error("invalid_device_key", "registered Ed25519 public key has invalid length"))?;
        let key = ed25519_dalek::VerifyingKey::from_bytes(&public_key)
            .map_err(|_| repository_error("invalid_device_key", "registered Ed25519 public key is invalid"))?;
        let signature = ed25519_dalek::Signature::from_slice(&operation.device_signature)
            .map_err(|_| repository_error("invalid_device_signature", "device signature is malformed"))?;
        let signing_bytes = operation.signing_bytes()
            .map_err(|_| repository_error("invalid_sync_operation", "operation could not be canonicalized"))?;
        key.verify_strict(&signing_bytes, &signature)
            .map_err(|_| repository_error("invalid_device_signature", "device signature verification failed"))?;

        if let Some(row) = database(sqlx::query(
            "SELECT o.payload_hash, o.server_sequence, o.device_id::text AS device_id,
                    o.actor_user_id::text AS actor_user_id, o.aggregate_type, o.aggregate_id,
                    o.aggregate_revision, o.device_sequence, o.schema_version,
                    floor(extract(epoch from o.created_at_device)*1000)::bigint AS created_at_device_ms,
                    o.encrypted_payload, o.device_signature, o.dependencies,
                    COALESCE(d.disposition, r.disposition) AS disposition,
                    COALESCE(d.response_body, r.response_body) AS response_body
             FROM sync_operations o
             LEFT JOIN sync_operation_results r ON r.tenant_id=o.tenant_id AND r.operation_id=o.operation_id
             LEFT JOIN sync_operation_decisions d ON d.tenant_id=o.tenant_id AND d.operation_id=o.operation_id
             WHERE o.tenant_id=$1 AND o.operation_id=$2"
        ).bind(tenant).bind(operation_id).fetch_optional(&mut *tx).await)? {
            let stored_hash: Vec<u8> = database(row.try_get("payload_hash"))?;
            let stored_dependencies: serde_json::Value = database(row.try_get("dependencies"))?;
            let expected_dependencies = serde_json::to_value(&operation.dependencies)
                .map_err(|_| repository_error("invalid_dependencies", "dependencies could not be serialized"))?;
            let same_envelope =
                stored_hash.as_slice() == operation.payload_hash.as_slice()
                && database(row.try_get::<String, _>("device_id"))? == device.to_string()
                && database(row.try_get::<String, _>("actor_user_id"))? == actor.to_string()
                && database(row.try_get::<String, _>("aggregate_type"))? == operation.aggregate_type
                && database(row.try_get::<String, _>("aggregate_id"))? == operation.aggregate_id
                && database(row.try_get::<i64, _>("aggregate_revision"))? == operation.aggregate_revision as i64
                && database(row.try_get::<i64, _>("device_sequence"))? == operation.device_sequence as i64
                && database(row.try_get::<i32, _>("schema_version"))? == operation.schema_version as i32
                && database(row.try_get::<i64, _>("created_at_device_ms"))? == operation.created_at_unix_ms as i64
                && database(row.try_get::<Vec<u8>, _>("encrypted_payload"))? == operation.encrypted_payload
                && database(row.try_get::<Vec<u8>, _>("device_signature"))? == operation.device_signature
                && stored_dependencies == expected_dependencies;
            if !same_envelope {
                database(tx.rollback().await)?;
                return Ok(SyncPushResult {
                    operation_id: operation.operation_id.clone(),
                    payload_hash: operation.payload_hash,
                    disposition: SyncDisposition::Conflict {
                        code: "operation_id_envelope_mismatch".into(),
                        message: "operation ID was previously used with a different envelope".into(),
                    },
                });
            }
            let disposition: Option<String> = database(row.try_get("disposition"))?;
            let body: Option<serde_json::Value> = database(row.try_get("response_body"))?;
            let result = match disposition.as_deref() {
                Some("pending_validation") => SyncDisposition::PendingValidation {
                    server_sequence: u64::try_from(database(row.try_get::<i64, _>("server_sequence"))?)
                        .map_err(|_| repository_error("invalid_sync_sequence", "server sequence is invalid"))?,
                },
                Some("accepted") => {
                    let value = body.unwrap_or(serde_json::Value::Null);
                    SyncDisposition::Accepted {
                        central_id: value.get("central_id").and_then(|v| v.as_str()).unwrap_or_default().to_owned(),
                        central_version: value.get("central_version").and_then(|v| v.as_u64()).unwrap_or_default(),
                    }
                }
                Some("conflict") | Some("rejected") => {
                    let value = body.unwrap_or(serde_json::Value::Null);
                    let code = value.get("code").and_then(|v| v.as_str()).unwrap_or("sync_rejected").to_owned();
                    let message = value.get("message").and_then(|v| v.as_str()).unwrap_or("operation requires review").to_owned();
                    if disposition.as_deref() == Some("conflict") {
                        SyncDisposition::Conflict { code, message }
                    } else {
                        SyncDisposition::Rejected { code, message }
                    }
                }
                _ => SyncDisposition::Retryable { code: "sync_result_unavailable".into() },
            };
            database(tx.commit().await)?;
            return Ok(SyncPushResult {
                operation_id: operation.operation_id.clone(),
                payload_hash: operation.payload_hash,
                disposition: result,
            });
        }

        let sequence_exists: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sync_operations WHERE tenant_id=$1 AND device_id=$2 AND device_sequence=$3)"
        ).bind(tenant).bind(device).bind(operation.device_sequence as i64)
         .fetch_one(&mut *tx).await)?;
        if sequence_exists {
            database(tx.rollback().await)?;
            return Ok(SyncPushResult {
                operation_id: operation.operation_id.clone(),
                payload_hash: operation.payload_hash,
                disposition: SyncDisposition::Conflict {
                    code: "device_sequence_reused".into(),
                    message: "device sequence is already assigned to another operation".into(),
                },
            });
        }

        let dependencies = serde_json::to_value(&operation.dependencies)
            .map_err(|_| repository_error("invalid_dependencies", "dependencies could not be serialized"))?;
        let sequence: Option<i64> = database(sqlx::query_scalar(
            "INSERT INTO sync_operations
             (tenant_id, operation_id, device_id, actor_user_id, aggregate_type, aggregate_id,
              aggregate_revision, device_sequence, schema_version, created_at_device,
              payload_hash, encrypted_payload, device_signature, dependencies)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,to_timestamp($10 / 1000.0),$11,$12,$13,$14)
             ON CONFLICT DO NOTHING
             RETURNING server_sequence"
        ).bind(tenant).bind(operation_id).bind(device).bind(actor)
         .bind(&operation.aggregate_type).bind(&operation.aggregate_id)
         .bind(operation.aggregate_revision as i64).bind(operation.device_sequence as i64)
         .bind(operation.schema_version as i32).bind(operation.created_at_unix_ms as f64)
         .bind(operation.payload_hash.as_slice()).bind(&operation.encrypted_payload)
         .bind(&operation.device_signature).bind(dependencies)
         .fetch_optional(&mut *tx).await)?;
        let sequence = match sequence {
            Some(value) => value,
            None => {
                let operation_raced: bool = database(sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM sync_operations WHERE tenant_id=$1 AND operation_id=$2)"
                ).bind(tenant).bind(operation_id).fetch_one(&mut *tx).await)?;
                database(tx.rollback().await)?;
                if operation_raced {
                    return Ok(SyncPushResult {
                        operation_id: operation.operation_id.clone(),
                        payload_hash: operation.payload_hash,
                        disposition: SyncDisposition::Retryable { code: "idempotency_race_retry".into() },
                    });
                }
                return Ok(SyncPushResult {
                    operation_id: operation.operation_id.clone(),
                    payload_hash: operation.payload_hash,
                    disposition: SyncDisposition::Conflict {
                        code: "device_sequence_reused".into(),
                        message: "device sequence is already assigned to another operation".into(),
                    },
                });
            }
        };
        database(sqlx::query(
            "INSERT INTO sync_operation_results
             (tenant_id, operation_id, disposition, response_code, response_body)
             VALUES ($1,$2,'pending_validation','awaiting_domain_validation',jsonb_build_object('server_sequence',$3::bigint))"
        ).bind(tenant).bind(operation_id).bind(sequence).execute(&mut *tx).await)?;
        database(sqlx::query(
            "INSERT INTO sync_validation_jobs (tenant_id, operation_id) VALUES ($1, $2)"
        ).bind(tenant).bind(operation_id).execute(&mut *tx).await)?;
        append_audit_event(
            &mut tx,
            AuditEvent {
                tenant_id: tenant,
                actor_id: Some(actor),
                action_key: "sync.operation_received",
                aggregate_type: "sync_operation",
                aggregate_id: operation_id,
                correlation_id: Some(operation_id),
                metadata: serde_json::json!({
                "device_id": device.to_string(),
                "aggregate_type": operation.aggregate_type,
                "aggregate_id": operation.aggregate_id,
                "aggregate_revision": operation.aggregate_revision,
                "server_sequence": sequence,
                "disposition": "pending_validation"
                }),
            },
        ).await?;
        database(tx.commit().await)?;

        Ok(SyncPushResult {
            operation_id: operation.operation_id.clone(),
            payload_hash: operation.payload_hash,
            disposition: SyncDisposition::PendingValidation {
                server_sequence: u64::try_from(sequence)
                    .map_err(|_| repository_error("invalid_sync_sequence", "server sequence is invalid"))?,
            },
        })
    }

    async fn pull_accepted(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<SyncPullPage, RepositoryError> {
        if limit == 0 || limit > 500 {
            return Err(repository_error("invalid_sync_limit", "sync pull limit must be between 1 and 500"));
        }
        let after = match cursor {
            Some(value) => value.parse::<i64>()
                .map_err(|_| repository_error("invalid_sync_cursor", "sync cursor must be a non-negative integer"))?,
            None => 0,
        };
        if after < 0 { return Err(repository_error("invalid_sync_cursor", "sync cursor cannot be negative")); }
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let device = parse_uuid(device_id, "device_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let permitted: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM tenant_memberships m
                JOIN tenants t ON t.id=m.tenant_id
                JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                  AND t.status='active' AND rp.permission_key='sync.pull'
            )"
        ).bind(tenant).bind(actor).fetch_one(&mut *tx).await)?;
        if !permitted { return Err(repository_error("forbidden", "sync.pull permission is required")); }
        let enrolled: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tenant_devices
             WHERE tenant_id=$1 AND device_id=$2 AND actor_user_id=$3 AND revoked_at IS NULL)"
        ).bind(tenant).bind(device).bind(actor).fetch_one(&mut *tx).await)?;
        if !enrolled { return Err(repository_error("device_not_enrolled", "active enrolled device is required")); }

        let rows = database(sqlx::query(
            "SELECT o.aggregate_type, o.aggregate_id, o.aggregate_revision,
                    o.payload_hash, o.encrypted_payload, d.accepted_sequence
             FROM sync_operations o
             JOIN sync_operation_decisions d ON d.tenant_id=o.tenant_id AND d.operation_id=o.operation_id
             WHERE o.tenant_id=$1 AND d.accepted_sequence>$2 AND d.disposition='accepted'
             ORDER BY d.accepted_sequence
             LIMIT $3"
        ).bind(tenant).bind(after).bind((limit + 1) as i64)
         .fetch_all(&mut *tx).await)?;
        let has_more = rows.len() > limit;
        let selected = rows.into_iter().take(limit).collect::<Vec<_>>();
        let mut records = Vec::with_capacity(selected.len());
        let mut next_cursor = after;
        for row in selected {
            let hash: Vec<u8> = database(row.try_get("payload_hash"))?;
            let payload_hash: [u8; 32] = hash.try_into()
                .map_err(|_| repository_error("invalid_sync_payload", "payload hash must contain 32 bytes"))?;
            let accepted_sequence: i64 = database(row.try_get("accepted_sequence"))?;
            next_cursor = accepted_sequence;
            records.push(PulledRecord {
                aggregate_type: database(row.try_get("aggregate_type"))?,
                aggregate_id: database(row.try_get("aggregate_id"))?,
                revision: u64::try_from(database(row.try_get::<i64, _>("aggregate_revision"))?)
                    .map_err(|_| repository_error("invalid_sync_revision", "aggregate revision is invalid"))?,
                payload_hash,
                encrypted_payload: database(row.try_get("encrypted_payload"))?,
                state: accounting_application::offline::LocalCommitState::ServerAccepted,
            });
        }
        database(tx.commit().await)?;
        Ok(SyncPullPage {
            records,
            next_cursor: Some(next_cursor.to_string()),
            has_more,
        })
    }
}

#[async_trait]
impl DeviceEnrollmentRepository for PgAccountingStore {
    async fn create_challenge(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<DeviceEnrollmentChallenge, RepositoryError> {
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let device = parse_uuid(device_id, "device_id")?;
        let mut nonce = vec![0u8; 32];
        OsRng.fill_bytes(&mut nonce);
        let challenge_id = Uuid::new_v4();
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let permitted: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM tenant_memberships m
                JOIN tenants t ON t.id=m.tenant_id
                JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                  AND t.status='active' AND rp.permission_key='device.enroll'
            )"
        ).bind(tenant).bind(actor).fetch_one(&mut *tx).await)?;
        if !permitted { return Err(repository_error("forbidden", "device.enroll permission is required")); }
        let existing: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tenant_devices WHERE tenant_id=$1 AND device_id=$2 AND revoked_at IS NULL)"
        ).bind(tenant).bind(device).fetch_one(&mut *tx).await)?;
        if existing { return Err(repository_error("device_already_enrolled", "device is already enrolled")); }
        let expires_at: i64 = database(sqlx::query_scalar(
            "INSERT INTO device_enrollment_challenges
             (tenant_id, challenge_id, actor_user_id, device_id, nonce, expires_at)
             VALUES ($1,$2,$3,$4,$5,now()+interval '5 minutes')
             RETURNING floor(extract(epoch from expires_at))::bigint"
        ).bind(tenant).bind(challenge_id).bind(actor).bind(device).bind(&nonce)
         .fetch_one(&mut *tx).await)?;
        append_audit_event(
            &mut tx,
            AuditEvent {
                tenant_id: tenant,
                actor_id: Some(actor),
                action_key: "device.enrollment_challenge_created",
                aggregate_type: "device",
                aggregate_id: device,
                correlation_id: Some(challenge_id),
                metadata: serde_json::json!({"challenge_id": challenge_id.to_string(), "expires_at_unix": expires_at}),
            },
        ).await?;
        database(tx.commit().await)?;
        Ok(DeviceEnrollmentChallenge {
            challenge_id: challenge_id.to_string(),
            tenant_id: tenant.to_string(),
            actor_id: actor.to_string(),
            device_id: device.to_string(),
            nonce,
            expires_at_unix: u64::try_from(expires_at)
                .map_err(|_| repository_error("invalid_challenge", "challenge expiry is invalid"))?,
        })
    }

    async fn complete_enrollment(
        &self,
        context: &AuthenticatedContext,
        request: &DeviceEnrollmentRequest,
    ) -> Result<EnrolledDevice, RepositoryError> {
        if request.label.trim().is_empty() || request.label.trim().len() > 120
            || request.signing_public_key.len() != 32 || request.proof_signature.len() != 64 {
            return Err(repository_error("invalid_device_enrollment", "device label, public key or proof is invalid"));
        }
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let device = parse_uuid(&request.device_id, "device_id")?;
        let challenge_id = parse_uuid(&request.challenge_id, "challenge_id")?;
        let public_bytes: [u8; 32] = request.signing_public_key.as_slice().try_into()
            .map_err(|_| repository_error("invalid_device_key", "Ed25519 public key must be 32 bytes"))?;
        let key = ed25519_dalek::VerifyingKey::from_bytes(&public_bytes)
            .map_err(|_| repository_error("invalid_device_key", "Ed25519 public key is invalid"))?;
        let signature = ed25519_dalek::Signature::from_slice(&request.proof_signature)
            .map_err(|_| repository_error("invalid_device_signature", "enrollment proof is malformed"))?;

        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let permitted: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM tenant_memberships m
                JOIN tenants t ON t.id=m.tenant_id
                JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                  AND t.status='active' AND rp.permission_key='device.enroll'
            )"
        ).bind(tenant).bind(actor).fetch_one(&mut *tx).await)?;
        if !permitted { return Err(repository_error("forbidden", "device.enroll permission is required")); }

        let challenge = database(sqlx::query(
            "SELECT nonce FROM device_enrollment_challenges
             WHERE tenant_id=$1 AND challenge_id=$2 AND actor_user_id=$3
               AND device_id=$4 AND consumed_at IS NULL AND expires_at > now()
             FOR UPDATE"
        ).bind(tenant).bind(challenge_id).bind(actor).bind(device)
         .fetch_optional(&mut *tx).await)?
         .ok_or_else(|| repository_error("invalid_enrollment_challenge", "challenge is missing, expired, consumed or misbound"))?;
        let nonce: Vec<u8> = database(challenge.try_get("nonce"))?;
        let signing_bytes = request.signing_bytes(context.tenant_id(), context.actor_id(), &nonce)
            .map_err(|_| repository_error("invalid_enrollment_proof", "enrollment claims could not be canonicalized"))?;
        key.verify_strict(&signing_bytes, &signature)
            .map_err(|_| repository_error("invalid_enrollment_proof", "device proof-of-possession failed"))?;

        database(sqlx::query(
            "INSERT INTO tenant_devices(tenant_id, device_id, actor_user_id, label, signing_public_key)
             VALUES ($1,$2,$3,$4,$5)"
        ).bind(tenant).bind(device).bind(actor).bind(request.label.trim())
         .bind(&request.signing_public_key).execute(&mut *tx).await)?;
        database(sqlx::query(
            "UPDATE device_enrollment_challenges SET consumed_at=now()
             WHERE tenant_id=$1 AND challenge_id=$2 AND consumed_at IS NULL"
        ).bind(tenant).bind(challenge_id).execute(&mut *tx).await)?;
        let enrolled_at: i64 = database(sqlx::query_scalar("SELECT floor(extract(epoch from now()))::bigint")
            .fetch_one(&mut *tx).await)?;
        append_audit_event(
            &mut tx,
            AuditEvent {
                tenant_id: tenant,
                actor_id: Some(actor),
                action_key: "device.enrolled",
                aggregate_type: "device",
                aggregate_id: device,
                correlation_id: Some(challenge_id),
                metadata: serde_json::json!({"label": request.label.trim(), "enrolled_at_unix": enrolled_at}),
            },
        ).await?;
        database(tx.commit().await)?;
        Ok(EnrolledDevice {
            device_id: device.to_string(),
            label: request.label.trim().to_owned(),
            enrolled_at_unix: u64::try_from(enrolled_at)
                .map_err(|_| repository_error("invalid_device_timestamp", "enrollment timestamp is invalid"))?,
        })
    }

    async fn revoke_device(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<(), RepositoryError> {
        let tenant = parse_uuid(context.tenant_id(), "tenant_id")?;
        let actor = parse_uuid(context.actor_id(), "actor_id")?;
        let device = parse_uuid(device_id, "device_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, context.tenant_id()).await?;
        let permitted: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM tenant_memberships m
                JOIN tenants t ON t.id=m.tenant_id
                JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
                WHERE m.tenant_id=$1 AND m.user_id=$2 AND m.status='active'
                  AND t.status='active' AND rp.permission_key='device.revoke'
            )"
        ).bind(tenant).bind(actor).fetch_one(&mut *tx).await)?;
        if !permitted { return Err(repository_error("forbidden", "device.revoke permission is required")); }
        let updated = database(sqlx::query(
            "UPDATE tenant_devices SET revoked_at=now()
             WHERE tenant_id=$1 AND device_id=$2 AND revoked_at IS NULL"
        ).bind(tenant).bind(device).execute(&mut *tx).await)?;
        if updated.rows_affected() != 1 {
            return Err(repository_error("device_not_found", "active enrolled device was not found"));
        }
        append_audit_event(
            &mut tx,
            AuditEvent {
                tenant_id: tenant,
                actor_id: Some(actor),
                action_key: "device.revoked",
                aggregate_type: "device",
                aggregate_id: device,
                correlation_id: None,
                metadata: serde_json::json!({"revoked": true}),
            },
        ).await?;
        database(tx.commit().await)
    }
}



/// Dedicated repository for the validation workload. Its pool must use a
/// separate PostgreSQL role from the public API runtime role.
#[derive(Clone)]
pub struct PgSyncValidationRepository {
    pool: PgPool,
}

impl PgSyncValidationRepository {
    pub fn new(validation_pool: PgPool) -> Self { Self { pool: validation_pool } }
    pub fn pool(&self) -> &PgPool { &self.pool }
}

async fn load_validation_period(
    tx: &mut Transaction<'static, Postgres>,
    tenant: Uuid,
    fiscal_year: u16,
) -> Result<FiscalPeriod, RepositoryError> {
    database(acquire_advisory_lock(tx, "fiscal-period", tenant, &fiscal_year.to_string()).await)?;
    let row = database(sqlx::query(
        "SELECT locked_through_jalali, ends_on_jalali, status
         FROM fiscal_periods WHERE tenant_id=$1 AND fiscal_year=$2"
    ).bind(tenant).bind(i16::try_from(fiscal_year)
        .map_err(|_| repository_error("invalid_fiscal_year", "fiscal year is out of range"))?)
     .fetch_optional(&mut **tx).await)?;
    let row = row.ok_or_else(|| repository_error("fiscal_period_not_found", "fiscal period does not exist"))?;
    let locked: Option<i32> = database(row.try_get("locked_through_jalali"))?;
    let ends: i32 = database(row.try_get("ends_on_jalali"))?;
    let status: String = database(row.try_get("status"))?;
    let locked = if status == "open" { locked } else { Some(ends) };
    Ok(FiscalPeriod::new(fiscal_year, locked.map(date_from_key).transpose()?))
}

async fn validation_authorization_is_current(
    tx: &mut Transaction<'static, Postgres>,
    tenant: Uuid,
    actor: Uuid,
    device: Uuid,
) -> Result<bool, RepositoryError> {
    database(sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1
            FROM tenants t
            JOIN tenant_memberships m ON m.tenant_id=t.id
            JOIN tenant_role_permissions rp ON rp.tenant_id=m.tenant_id AND rp.role_id=m.role_id
            JOIN tenant_devices d ON d.tenant_id=m.tenant_id AND d.actor_user_id=m.user_id
            WHERE t.id=$1 AND t.status='active'
              AND m.user_id=$2 AND m.status='active'
              AND rp.permission_key='journal.create_draft'
              AND d.device_id=$3 AND d.revoked_at IS NULL
        )"
    ).bind(tenant).bind(actor).bind(device).fetch_one(&mut **tx).await)
}

#[async_trait]
impl SyncValidationRepository for PgSyncValidationRepository {
    async fn claim_pending(
        &self,
        tenant_id: &str,
        worker_id: &str,
        limit: usize,
        lease_seconds: u32,
    ) -> Result<Vec<PendingSyncOperation>, RepositoryError> {
        if worker_id.trim().is_empty() || limit == 0 || limit > 100 || !(10..=900).contains(&lease_seconds) {
            return Err(repository_error("invalid_validation_claim", "worker claim parameters are invalid"));
        }
        let tenant = parse_uuid(tenant_id, "tenant_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, tenant_id).await?;
        let operation_ids: Vec<Uuid> = database(sqlx::query_scalar(
            "WITH selected AS (
                SELECT j.tenant_id, j.operation_id
                FROM sync_validation_jobs j
                JOIN sync_operations o ON o.tenant_id=j.tenant_id AND o.operation_id=j.operation_id
                WHERE j.tenant_id=$1 AND (
                    (j.state IN ('pending','retryable') AND j.available_at <= now())
                    OR (j.state='leased' AND j.lease_expires_at <= now())
                )
                AND NOT EXISTS (
                    SELECT 1
                    FROM jsonb_array_elements_text(o.dependencies) dependency(operation_id)
                    WHERE NOT EXISTS (
                        SELECT 1
                        FROM sync_operations prerequisite
                        JOIN sync_operation_decisions outcome
                          ON outcome.tenant_id=prerequisite.tenant_id
                         AND outcome.operation_id=prerequisite.operation_id
                        WHERE prerequisite.tenant_id=o.tenant_id
                          AND prerequisite.operation_id=dependency.operation_id::uuid
                    )
                )
                ORDER BY j.available_at, j.operation_id
                LIMIT $3
                FOR UPDATE OF j SKIP LOCKED
            )
            UPDATE sync_validation_jobs j
               SET state='leased', lease_owner=$2,
                   lease_expires_at=now() + ($4 * interval '1 second'),
                   attempts=attempts+1, updated_at=now()
              FROM selected s
             WHERE j.tenant_id=s.tenant_id AND j.operation_id=s.operation_id
            RETURNING j.operation_id"
        ).bind(tenant).bind(worker_id).bind(i64::try_from(limit).unwrap_or(100))
         .bind(i64::from(lease_seconds)).fetch_all(&mut *tx).await)?;
        let mut operations = Vec::with_capacity(operation_ids.len());
        for operation_id in operation_ids {
            let row = database(sqlx::query(
                "SELECT actor_user_id::text AS actor_id, device_id::text AS device_id,
                        operation_id::text AS operation_id, aggregate_type, aggregate_id,
                        aggregate_revision, schema_version, payload_hash, encrypted_payload
                 FROM sync_operations
                 WHERE tenant_id=$1 AND operation_id=$2"
            ).bind(tenant).bind(operation_id).fetch_one(&mut *tx).await)?;
            let aggregate_revision: i64 = database(row.try_get("aggregate_revision"))?;
            let schema_version: i32 = database(row.try_get("schema_version"))?;
            let payload_hash: Vec<u8> = database(row.try_get("payload_hash"))?;
            let payload_hash: [u8; 32] = payload_hash.try_into()
                .map_err(|_| repository_error("invalid_payload_hash", "stored payload hash is invalid"))?;
            operations.push(PendingSyncOperation {
                tenant_id: tenant.to_string(),
                actor_id: database(row.try_get("actor_id"))?,
                device_id: database(row.try_get("device_id"))?,
                operation_id: database(row.try_get("operation_id"))?,
                aggregate_type: database(row.try_get("aggregate_type"))?,
                aggregate_id: database(row.try_get("aggregate_id"))?,
                aggregate_revision: u64::try_from(aggregate_revision)
                    .map_err(|_| repository_error("invalid_sync_revision", "aggregate revision is invalid"))?,
                schema_version: u32::try_from(schema_version)
                    .map_err(|_| repository_error("invalid_sync_schema", "schema version is invalid"))?,
                payload_hash,
                encrypted_payload: database(row.try_get("encrypted_payload"))?,
            });
        }
        database(tx.commit().await)?;
        Ok(operations)
    }

    async fn load_authoritative_context(
        &self,
        operation: &PendingSyncOperation,
        fiscal_year: u16,
    ) -> Result<SyncValidationContext, RepositoryError> {
        let tenant = parse_uuid(&operation.tenant_id, "tenant_id")?;
        let actor = parse_uuid(&operation.actor_id, "actor_id")?;
        let device = parse_uuid(&operation.device_id, "device_id")?;
        let _journal_id = parse_uuid(&operation.aggregate_id, "aggregate_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, &operation.tenant_id).await?;
        if !validation_authorization_is_current(&mut tx, tenant, actor, device).await? {
            let active_device: bool = database(sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM tenant_devices WHERE tenant_id=$1 AND device_id=$2 AND actor_user_id=$3 AND revoked_at IS NULL)"
            ).bind(tenant).bind(device).bind(actor).fetch_one(&mut *tx).await)?;
            return Err(if active_device {
                repository_error("forbidden", "current journal.create_draft permission is required")
            } else {
                repository_error("device_revoked", "enrolled device is no longer active")
            });
        }
        let failed_dependency: bool = database(sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1
                FROM sync_operations o
                CROSS JOIN LATERAL jsonb_array_elements_text(o.dependencies) dependency(operation_id)
                JOIN sync_operation_decisions outcome
                  ON outcome.tenant_id=o.tenant_id
                 AND outcome.operation_id=dependency.operation_id::uuid
                WHERE o.tenant_id=$1 AND o.operation_id=$2
                  AND outcome.disposition IN ('conflict','rejected')
            )"
        ).bind(tenant).bind(parse_uuid(&operation.operation_id, "operation_id")?)
         .fetch_one(&mut *tx).await)?;
        if failed_dependency {
            return Err(repository_error("dependency_failed", "a prerequisite synchronization operation was not accepted"));
        }
        let chart = load_chart(&mut tx, tenant, false).await?;
        let fiscal_period = load_validation_period(&mut tx, tenant, fiscal_year).await?;
        let rows = database(sqlx::query(
            "SELECT id::text AS id FROM parties WHERE tenant_id=$1 AND is_active=TRUE"
        ).bind(tenant).fetch_all(&mut *tx).await)?;
        let mut known_party_ids = std::collections::BTreeSet::<String>::new();
        for row in rows {
            let party_id: String = database(row.try_get("id"))?;
            known_party_ids.insert(party_id);
        }
        database(tx.commit().await)?;
        Ok(SyncValidationContext {
            chart,
            fiscal_period,
            // Party dimensions marked required in the authoritative chart are enforced
            // server-side; the client cannot weaken this posting policy.
            posting_policy: PostingPolicy { require_party_dimensions: true, drafts_may_be_posted: true },
            known_party_ids,
        })
    }

    async fn defer_retry(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        error_code: &str,
    ) -> Result<(), RepositoryError> {
        let tenant = parse_uuid(&operation.tenant_id, "tenant_id")?;
        let operation_id = parse_uuid(&operation.operation_id, "operation_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, &operation.tenant_id).await?;
        let safe_code: String = error_code.chars().take(120).collect();
        let updated = database(sqlx::query(
            "UPDATE sync_validation_jobs
             SET state='retryable',
                 available_at=now() + (LEAST(900, (30 << LEAST(GREATEST(attempts - 1, 0), 5))) * interval '1 second'),
                 lease_owner=NULL, lease_expires_at=NULL,
                 last_error_code=$3, updated_at=now()
             WHERE tenant_id=$1 AND operation_id=$2
               AND state='leased' AND lease_owner=$4 AND lease_expires_at > now()"
        ).bind(tenant).bind(operation_id).bind(safe_code).bind(worker_id)
         .execute(&mut *tx).await)?;
        if updated.rows_affected() != 1 {
            return Err(repository_error("validation_lease_lost", "worker cannot defer a lease it no longer owns"));
        }
        database(tx.commit().await)
    }

    async fn finalize_operation(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        decision: SyncTerminalDecision,
    ) -> Result<SyncTerminalDecision, RepositoryError> {
        let tenant = parse_uuid(&operation.tenant_id, "tenant_id")?;
        let actor = parse_uuid(&operation.actor_id, "actor_id")?;
        let device = parse_uuid(&operation.device_id, "device_id")?;
        let operation_id = parse_uuid(&operation.operation_id, "operation_id")?;
        let mut tx = begin_tenant_transaction(&self.pool, &operation.tenant_id).await?;
        let lease = database(sqlx::query(
            "SELECT state, lease_owner, (lease_expires_at > now()) AS lease_valid
             FROM sync_validation_jobs
             WHERE tenant_id=$1 AND operation_id=$2
             FOR UPDATE"
        ).bind(tenant).bind(operation_id).fetch_optional(&mut *tx).await)?;
        let Some(lease) = lease else {
            return Err(repository_error("validation_job_not_found", "validation lease does not exist"));
        };
        let state: String = database(lease.try_get("state"))?;
        let lease_owner: Option<String> = database(lease.try_get("lease_owner"))?;
        let lease_valid: bool = database(lease.try_get("lease_valid"))?;
        if state != "leased" || lease_owner.as_deref() != Some(worker_id) || !lease_valid {
            return Err(repository_error("validation_lease_lost", "worker no longer owns a valid lease"));
        }

        let mut final_decision = decision;
        if let SyncTerminalDecision::AcceptedJournalDraft(journal) = final_decision.clone() {
            if operation.aggregate_revision != 1 || journal.id != operation.aggregate_id {
                final_decision = SyncTerminalDecision::Conflict { code: "aggregate_revision_conflict".into() };
            } else if !validation_authorization_is_current(&mut tx, tenant, actor, device).await? {
                final_decision = SyncTerminalDecision::Rejected { code: "sync_authorization_revoked".into() };
            } else {
                database(acquire_advisory_lock(&mut tx, "journal", tenant, &journal.id).await)?;
                let chart = load_chart(&mut tx, tenant, true).await?;
                let period = load_validation_period(&mut tx, tenant, journal.date.year).await?;
                let party_rows = database(sqlx::query(
                    "SELECT id::text AS id FROM parties WHERE tenant_id=$1 AND is_active=TRUE"
                ).bind(tenant).fetch_all(&mut *tx).await)?;
                let mut known_parties = std::collections::BTreeSet::<String>::new();
                for row in party_rows {
                    let party_id: String = database(row.try_get("id"))?;
                    known_parties.insert(party_id);
                }
                let unknown_party = journal.lines.iter().any(|line| line.party_id.as_ref()
                    .is_some_and(|id| !known_parties.contains(id)));
                let invalid_dimensions = journal.lines.iter().any(|line| {
                    line.cost_center_id.as_deref().is_some_and(|id| Uuid::parse_str(id).is_err())
                        || line.project_id.as_deref().is_some_and(|id| Uuid::parse_str(id).is_err())
                });
                let errors = validate_for_posting(
                    &journal, &chart, &period,
                    PostingPolicy { require_party_dimensions: true, drafts_may_be_posted: true },
                );
                if unknown_party || invalid_dimensions || !errors.is_empty() {
                    final_decision = SyncTerminalDecision::Rejected {
                        code: if unknown_party {
                            "unknown_party_reference"
                        } else if invalid_dimensions {
                            "invalid_dimension_identifier"
                        } else {
                            "journal_domain_validation_failed"
                        }.into(),
                    };
                } else {
                    let journal_id = parse_uuid(&journal.id, "journal_id")?;
                    database(acquire_advisory_lock(
                        &mut tx,
                        "document-number",
                        tenant,
                        &format!("{}:{}", journal.date.year, journal.document_number),
                    ).await)?;
                    let duplicate: bool = database(sqlx::query_scalar(
                        "SELECT EXISTS (
                            SELECT 1 FROM journal_entries
                            WHERE tenant_id=$1
                              AND (id=$2 OR (fiscal_year=$3 AND document_number=$4))
                        )"
                    ).bind(tenant).bind(journal_id)
                     .bind(i16::try_from(journal.date.year).map_err(|_| repository_error("invalid_fiscal_year", "fiscal year is invalid"))?)
                     .bind(&journal.document_number)
                     .fetch_one(&mut *tx).await)?;
                    if duplicate {
                        final_decision = SyncTerminalDecision::Conflict { code: "central_journal_or_document_exists".into() };
                    } else if let Some(first_line) = journal.lines.first() {
                        let currency = first_line.debit.currency();
                        let scale = first_line.debit.scale();
                        database(sqlx::query(
                            "INSERT INTO journal_entries
                             (tenant_id,id,fiscal_year,document_number,jalali_date,description,status,entry_kind,currency,amount_scale,created_by)
                             VALUES ($1,$2,$3,$4,$5,$6,'draft','regular',$7,$8,$9)"
                        ).bind(tenant).bind(journal_id)
                         .bind(i16::try_from(journal.date.year).map_err(|_| repository_error("invalid_fiscal_year", "fiscal year is invalid"))?)
                         .bind(&journal.document_number).bind(date_key(journal.date)).bind(&journal.description)
                         .bind(currency.code()).bind(i16::from(scale)).bind(actor)
                         .execute(&mut *tx).await)?;
                        for (index, line) in journal.lines.iter().enumerate() {
                            let account_id: Uuid = database(sqlx::query_scalar(
                                "SELECT id FROM accounts WHERE tenant_id=$1 AND code=$2 AND is_active=TRUE"
                            ).bind(tenant).bind(&line.account_code).fetch_one(&mut *tx).await)?;
                            let party_id = line.party_id.as_deref().map(|id| parse_uuid(id, "party_id")).transpose()?;
                            let cost_center_id = line.cost_center_id.as_deref().map(|id| parse_uuid(id, "cost_center_id")).transpose()?;
                            let project_id = line.project_id.as_deref().map(|id| parse_uuid(id, "project_id")).transpose()?;
                            database(sqlx::query(
                                "INSERT INTO journal_lines
                                 (tenant_id,journal_id,line_number,account_id,description,debit_minor_units,credit_minor_units,party_id,cost_center_id,project_id)
                                 VALUES ($1,$2,$3,$4,$5,$6::numeric,$7::numeric,$8,$9,$10)"
                            ).bind(tenant).bind(journal_id).bind(i32::try_from(index+1).unwrap_or(i32::MAX))
                             .bind(account_id).bind(&line.description)
                             .bind(line.debit.units().to_string()).bind(line.credit.units().to_string())
                             .bind(party_id).bind(cost_center_id).bind(project_id)
                             .execute(&mut *tx).await)?;
                        }
                    } else {
                        final_decision = SyncTerminalDecision::Rejected { code: "empty_journal".into() };
                    }
                }
            }
        }

        let (disposition, response_code, response_body, accepted_sequence) = match &final_decision {
            SyncTerminalDecision::AcceptedJournalDraft(journal) => {
                let sequence: i64 = database(sqlx::query_scalar("SELECT nextval('sync_accepted_sequence')")
                    .fetch_one(&mut *tx).await)?;
                ("accepted", "accepted_journal_draft", serde_json::json!({
                    "central_id": journal.id, "central_version": 1, "state": "draft"
                }), Some(sequence))
            }
            SyncTerminalDecision::Conflict { code } => {
                ("conflict", code.as_str(), serde_json::json!({"code": code}), None)
            }
            SyncTerminalDecision::Rejected { code } => {
                ("rejected", code.as_str(), serde_json::json!({"code": code}), None)
            }
        };
        database(sqlx::query(
            "INSERT INTO sync_operation_decisions
             (decision_id,tenant_id,operation_id,disposition,response_code,response_body,accepted_sequence)
             VALUES ($1,$2,$3,$4,$5,$6,$7)"
        ).bind(Uuid::new_v4()).bind(tenant).bind(operation_id).bind(disposition)
         .bind(response_code).bind(response_body.clone()).bind(accepted_sequence)
         .execute(&mut *tx).await)?;
        append_audit_event(
            &mut tx,
            AuditEvent {
                tenant_id: tenant,
                actor_id: Some(actor),
                action_key: match disposition {
                    "accepted" => "sync.operation_accepted",
                    "conflict" => "sync.operation_conflict",
                    _ => "sync.operation_rejected",
                },
                aggregate_type: "sync_operation",
                aggregate_id: operation_id,
                correlation_id: Some(operation_id),
                metadata: response_body,
            },
        ).await?;
        database(sqlx::query(
            "UPDATE sync_validation_jobs
             SET state='completed', lease_owner=NULL, lease_expires_at=NULL,
                 last_error_code=$3, updated_at=now()
             WHERE tenant_id=$1 AND operation_id=$2 AND lease_owner=$4"
        ).bind(tenant).bind(operation_id)
         .bind(if disposition == "accepted" { Option::<String>::None } else { Some(response_code.to_owned()) })
         .bind(worker_id).execute(&mut *tx).await)?;
        database(tx.commit().await)?;
        Ok(final_decision)
    }
}

#[cfg(test)]
mod numeric_boundary_tests {
    use super::parse_i128_numeric;

    #[test]
    fn parses_signed_i128_boundaries_from_postgres_numeric_text() {
        assert_eq!(
            parse_i128_numeric("170141183460469231731687303715884105727", "amount").unwrap(),
            i128::MAX
        );
        assert_eq!(
            parse_i128_numeric("-170141183460469231731687303715884105728", "amount").unwrap(),
            i128::MIN
        );
        assert_eq!(parse_i128_numeric("0", "amount").unwrap(), 0);
    }

    #[test]
    fn rejects_postgres_numeric_values_outside_i128_range() {
        assert!(parse_i128_numeric("170141183460469231731687303715884105728", "amount").is_err());
        assert!(parse_i128_numeric("-170141183460469231731687303715884105729", "amount").is_err());
    }
}
