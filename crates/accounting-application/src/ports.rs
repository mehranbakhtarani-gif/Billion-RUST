use accounting_domain::{date::JalaliDate, journal::JournalEntry, ledger::LedgerEntryKind, ChartOfAccounts};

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
pub trait AccountingReadRepository {
    fn load_chart_of_accounts(&self) -> Result<ChartOfAccounts, RepositoryError>;
    fn load_ledger_records(&self, through_date: JalaliDate, include_drafts: bool) -> Result<Vec<LedgerRecord>, RepositoryError>;
}


/// Read-only access to the authoritative party catalogue. Implemented by Infrastructure.
pub trait PartyDirectoryReadRepository {
    fn load_known_party_ids(&self) -> Result<Vec<String>, RepositoryError>;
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
pub trait JournalPostingAuthorizer {
    fn authorize_posting(&self, actor_id: &str, journal_id: &str) -> Result<(), AuthorizationError>;
}

/// Transaction-scoped operations needed to validate and post a draft journal.
/// The infrastructure adapter must hold the journal row/aggregate lock until commit.
pub trait JournalPostingTransaction {
    fn load_journal_for_update(&mut self, journal_id: &str) -> Result<Option<JournalEntry>, RepositoryError>;
    fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError>;
    fn load_fiscal_period(&mut self, fiscal_year: u16) -> Result<accounting_domain::FiscalPeriod, RepositoryError>;
    fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError>;
}

/// Unit-of-work boundary. Implementations MUST commit all transaction writes on
/// Ok and roll back all writes on Err, including errors returned by the callback.
pub trait AccountingUnitOfWork {
    fn with_transaction<T, F>(&self, operation: F) -> Result<T, crate::queries::ApplicationError>
    where
        F: FnOnce(&mut dyn JournalPostingTransaction) -> Result<T, crate::queries::ApplicationError>;
}


impl<T: AccountingUnitOfWork + ?Sized> AccountingUnitOfWork for &T {
    fn with_transaction<R, F>(&self, operation: F) -> Result<R, crate::queries::ApplicationError>
    where
        F: FnOnce(&mut dyn JournalPostingTransaction) -> Result<R, crate::queries::ApplicationError>,
    {
        (**self).with_transaction(operation)
    }
}
