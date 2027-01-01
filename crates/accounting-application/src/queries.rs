use accounting_domain::{compute_trial_balance, date::JalaliDate, ledger::{ClosingEntryPolicy, DraftPolicy, LedgerEntry, LedgerError, TrialBalanceQuery}, money::Currency};
use crate::{dto::TrialBalanceReportDto, ports::{AccountingReadRepository, RepositoryError}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialBalanceRequest {
    pub date_from: JalaliDate, pub date_to: JalaliDate, pub currency: Currency, pub scale: u8,
    pub include_drafts: bool, pub include_closing_entries: bool,
}
impl TrialBalanceRequest {
    pub fn new(date_from: JalaliDate, date_to: JalaliDate, currency: Currency, scale: u8) -> Self {
        Self { date_from, date_to, currency, scale, include_drafts: false, include_closing_entries: false }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError { Repository(RepositoryError), InvalidRequest(LedgerError), Domain(LedgerError) }
impl From<RepositoryError> for ApplicationError { fn from(value: RepositoryError) -> Self { Self::Repository(value) } }

/// Read-only query use cases. This service is independent of database, transport and UI.
pub struct AccountingQueries<R> { repository: R }
impl<R: AccountingReadRepository> AccountingQueries<R> {
    pub fn new(repository: R) -> Self { Self { repository } }

    pub fn trial_balance(&self, request: TrialBalanceRequest) -> Result<TrialBalanceReportDto, ApplicationError> {
        let query = TrialBalanceQuery::new(request.date_from, request.date_to, request.currency, request.scale)
            .map_err(ApplicationError::InvalidRequest)?
            .with_drafts(if request.include_drafts { DraftPolicy::IncludeForPreview } else { DraftPolicy::Exclude })
            .with_closing_entries(if request.include_closing_entries { ClosingEntryPolicy::Include } else { ClosingEntryPolicy::Exclude });
        let chart = self.repository.load_chart_of_accounts()?;
        let records = self.repository.load_ledger_records(request.date_to, request.include_drafts)?;
        let entries: Vec<LedgerEntry<'_>> = records.iter()
            .map(|record| LedgerEntry { journal: &record.journal, kind: record.kind }).collect();
        let report = compute_trial_balance(&entries, &chart, query).map_err(ApplicationError::Domain)?;
        Ok(report.into())
    }
}
