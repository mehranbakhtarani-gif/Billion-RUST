use accounting_domain::{date::JalaliDate, journal::JournalEntry, ledger::LedgerEntryKind, ChartOfAccounts};
use async_trait::async_trait;
use crate::context::AuthenticatedContext;

/// Identity returned only after an external bearer credential has been cryptographically verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedIdentity { issuer: String, subject: String }

impl VerifiedIdentity {
    pub fn new(issuer: impl Into<String>, subject: impl Into<String>) -> Result<Self, AuthenticationError> {
        let issuer = issuer.into();
        let subject = subject.into();
        if issuer.trim().is_empty() || subject.trim().is_empty() {
            return Err(AuthenticationError::InvalidCredential);
        }
        Ok(Self { issuer, subject })
    }
    pub fn issuer(&self) -> &str { &self.issuer }
    pub fn subject(&self) -> &str { &self.subject }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticationError { InvalidCredential, VerifierUnavailable }

/// Application-owned port for verifying an external bearer credential.
/// Implementations belong to Infrastructure and must fail closed.
#[async_trait]
pub trait BearerIdentityVerifier: Send + Sync {
    async fn authenticate_bearer(&self, token: &str) -> Result<VerifiedIdentity, AuthenticationError>;
}

/// Storage-neutral record returned by an Infrastructure adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRecord {
    pub journal: JournalEntry,
    pub kind: LedgerEntryKind,
}

/// Stable, infrastructure-neutral repository failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryError {
    pub code: String,
    pub message: String,
}

impl RepositoryError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

impl std::fmt::Display for RepositoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RepositoryError {}

/// Read port owned by Application and implemented by Infrastructure.
/// Every call is explicitly scoped to a verified tenant context. Implementations
/// must return complete ledger history through the requested date.
#[async_trait]
pub trait AccountingReadRepository: Send + Sync {
    async fn load_chart_of_accounts(&self, context: &AuthenticatedContext) -> Result<ChartOfAccounts, RepositoryError>;
    async fn load_ledger_records(&self, context: &AuthenticatedContext, through_date: JalaliDate, include_drafts: bool) -> Result<Vec<LedgerRecord>, RepositoryError>;
}

/// Read-only access to the tenant's authoritative party catalogue.
#[async_trait]
pub trait PartyDirectoryReadRepository: Send + Sync {
    async fn load_known_party_ids(&self, context: &AuthenticatedContext) -> Result<Vec<String>, RepositoryError>;
}

/// Server-side identity-to-tenant resolution and permission lookup.
/// Identity values must already have been cryptographically verified by the API adapter.
#[async_trait]
pub trait TenantIdentityRepository: Send + Sync {
    /// Resolve an active local user and active tenant membership. Returns None for
    /// unknown identity, unknown tenant, suspended tenant or inactive membership.
    async fn resolve_active_membership(
        &self,
        identity_issuer: &str,
        identity_subject: &str,
        tenant_id: &str,
    ) -> Result<Option<AuthenticatedContext>, RepositoryError>;

    /// Read the current permission mapping; never use long-lived token role claims.
    async fn has_permission(
        &self,
        context: &AuthenticatedContext,
        permission_key: &str,
    ) -> Result<bool, RepositoryError>;
}

/// Failure returned by an application-owned authorization policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationError {
    pub code: String,
    pub message: String,
}
impl AuthorizationError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

/// Authorization consults the server-side identity and tenant membership;
/// no role or permission claim from Presentation is accepted.
#[async_trait]
pub trait JournalPostingAuthorizer: Send + Sync {
    async fn authorize_posting(&self, context: &AuthenticatedContext, journal_id: &str) -> Result<(), AuthorizationError>;
}

/// Transaction-scoped operations. The transaction is opened for one verified
/// tenant/actor context and must keep the database transaction and journal lock
/// until commit. Dropping an uncommitted adapter transaction must roll it back.
#[async_trait]
pub trait JournalPostingTransaction: Send {
    /// Claim or replay a command key inside the posting transaction.
    async fn claim_idempotency(&mut self, operation_key: &str, idempotency_key: &str, request_hash: &[u8; 32]) -> Result<IdempotencyClaim, IdempotencyError>;
    /// Persist the stable response before the transaction commits.
    async fn complete_idempotency(&mut self, operation_key: &str, idempotency_key: &str, request_hash: &[u8; 32], result: &crate::dto::JournalPostingResultDto) -> Result<(), RepositoryError>;
    /// Re-check active membership and permission inside the same transaction as posting.
    /// This closes the authorization-revocation race between preflight and commit.
    async fn authorize_posting(&mut self, actor_id: &str, journal_id: &str) -> Result<(), AuthorizationError>;
    async fn load_journal_for_update(&mut self, journal_id: &str) -> Result<Option<JournalEntry>, RepositoryError>;
    async fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError>;
    async fn load_fiscal_period(&mut self, fiscal_year: u16) -> Result<accounting_domain::FiscalPeriod, RepositoryError>;
    async fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError>;
    async fn commit(self: Box<Self>) -> Result<(), RepositoryError>;
    async fn rollback(self: Box<Self>) -> Result<(), RepositoryError>;
}

/// Unit-of-work boundary. Implementations bind tenant and actor context to the
/// transaction and set transaction-local database security context.
#[async_trait]
pub trait AccountingUnitOfWork: Send + Sync {
    async fn begin_transaction(&self, context: &AuthenticatedContext) -> Result<Box<dyn JournalPostingTransaction>, RepositoryError>;
}

/// Result of claiming a tenant/actor/operation-scoped idempotency key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdempotencyClaim {
    Acquired,
    Replay(crate::dto::JournalPostingResultDto),
}

/// A key can only be replayed for the exact same versioned semantic request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdempotencyError {
    KeyConflict,
    InProgress,
    Repository(RepositoryError),
}
impl From<RepositoryError> for IdempotencyError {
    fn from(value: RepositoryError) -> Self { Self::Repository(value) }
}
