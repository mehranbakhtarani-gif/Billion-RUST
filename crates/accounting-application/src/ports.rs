use accounting_domain::{date::JalaliDate, journal::JournalEntry, ledger::LedgerEntryKind, ChartOfAccounts};
use async_trait::async_trait;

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

/// Read port owned by Application and implemented by Infrastructure.
/// Implementations must return complete ledger history through the requested date,
/// including opening snapshots required for an inclusive reporting period.
#[async_trait]
pub trait AccountingReadRepository: Send + Sync {
    async fn load_chart_of_accounts(&self) -> Result<ChartOfAccounts, RepositoryError>;
    async fn load_ledger_records(&self, through_date: JalaliDate, include_drafts: bool) -> Result<Vec<LedgerRecord>, RepositoryError>;
}

/// Read-only access to the authoritative party catalogue. Implemented by Infrastructure.
#[async_trait]
pub trait PartyDirectoryReadRepository: Send + Sync {
    async fn load_known_party_ids(&self) -> Result<Vec<String>, RepositoryError>;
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

/// Authorization is mandatory for journal posting; implementations consult the
/// authoritative identity/permission source and must not trust UI-supplied roles.
#[async_trait]
pub trait JournalPostingAuthorizer: Send + Sync {
    async fn authorize_posting(&self, actor_id: &str, journal_id: &str) -> Result<(), AuthorizationError>;
}

/// Transaction-scoped operations needed to validate and post a draft journal.
/// The adapter must keep the database transaction open and the journal locked
/// until commit. Dropping an uncommitted transaction must roll it back.
#[async_trait]
pub trait JournalPostingTransaction: Send {
    async fn load_journal_for_update(&mut self, journal_id: &str) -> Result<Option<JournalEntry>, RepositoryError>;
    async fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError>;
    async fn load_fiscal_period(&mut self, fiscal_year: u16) -> Result<accounting_domain::FiscalPeriod, RepositoryError>;
    async fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError>;
    async fn commit(self: Box<Self>) -> Result<(), RepositoryError>;
    async fn rollback(self: Box<Self>) -> Result<(), RepositoryError>;
}

/// Unit-of-work boundary. A transaction is explicitly committed only after all
/// domain validation and writes succeed; callers must roll back on every error.
#[async_trait]
pub trait AccountingUnitOfWork: Send + Sync {
    async fn begin_transaction(&self) -> Result<Box<dyn JournalPostingTransaction>, RepositoryError>;
}
