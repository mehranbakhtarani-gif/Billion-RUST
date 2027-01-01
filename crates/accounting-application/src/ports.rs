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
