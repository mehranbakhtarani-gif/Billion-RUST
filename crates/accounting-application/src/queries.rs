use accounting_domain::{compute_trial_balance, date::JalaliDate, financial_statements::FinancialStatementError, ledger::{ClosingEntryPolicy, DraftPolicy, LedgerEntry, LedgerError, TrialBalanceQuery}, money::{Currency, Money}, subsidiary_reconciliation::SubsidiaryReconciliationError, validation::ValidationError};
use crate::{context::AuthenticatedContext, dto::TrialBalanceReportDto, ports::{AccountingReadRepository, AuthorizationError, RepositoryError}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialBalanceRequest {
    pub date_from: JalaliDate, pub date_to: JalaliDate, pub currency: Currency, pub scale: u8,
    pub include_drafts: bool, pub include_closing_entries: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialBalanceRequestError { InvalidDate, InvalidCurrency, InvalidScale }

impl TrialBalanceRequest {
    pub fn new(date_from: JalaliDate, date_to: JalaliDate, currency: Currency, scale: u8) -> Self {
        Self { date_from, date_to, currency, scale, include_drafts: false, include_closing_entries: false }
    }

    /// Parse transport-neutral primitive inputs into the authoritative application query.
    /// Domain value objects remain inside Application rather than leaking into HTTP handlers.
    pub fn from_strings(
        date_from: &str,
        date_to: &str,
        currency: &str,
        scale: Option<u8>,
    ) -> Result<Self, TrialBalanceRequestError> {
        let date_from = JalaliDate::parse(date_from).map_err(|_| TrialBalanceRequestError::InvalidDate)?;
        let date_to = JalaliDate::parse(date_to).map_err(|_| TrialBalanceRequestError::InvalidDate)?;
        let currency = currency.parse::<Currency>().map_err(|_| TrialBalanceRequestError::InvalidCurrency)?;
        let scale = scale.unwrap_or_else(|| currency.default_scale());
        if scale > Money::MAX_SCALE { return Err(TrialBalanceRequestError::InvalidScale); }
        Ok(Self::new(date_from, date_to, currency, scale))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError {
    Repository(RepositoryError),
    Authorization(AuthorizationError),
    InvalidRequest(LedgerError),
    Domain(LedgerError),
    FinancialStatements(FinancialStatementError),
    PartyAttribution(SubsidiaryReconciliationError),
    InvalidCommand { field: &'static str },
    JournalNotFound { journal_id: String },
    JournalAlreadyPosted { journal_id: String },
    PostingValidation(Vec<ValidationError>),
    IdempotencyKeyConflict,
    IdempotencyInProgress,
}
impl From<RepositoryError> for ApplicationError { fn from(value: RepositoryError) -> Self { Self::Repository(value) } }

/// Read-only query use cases. Context is constructed by authenticated server middleware.
pub struct AccountingQueries<R> { pub(crate) repository: R }
impl<R: AccountingReadRepository> AccountingQueries<R> {
    pub fn new(repository: R) -> Self { Self { repository } }

    pub async fn trial_balance(&self, context: &AuthenticatedContext, request: TrialBalanceRequest) -> Result<TrialBalanceReportDto, ApplicationError> {
        let query = TrialBalanceQuery::new(request.date_from, request.date_to, request.currency, request.scale)
            .map_err(ApplicationError::InvalidRequest)?
            .with_drafts(if request.include_drafts { DraftPolicy::IncludeForPreview } else { DraftPolicy::Exclude })
            .with_closing_entries(if request.include_closing_entries { ClosingEntryPolicy::Include } else { ClosingEntryPolicy::Exclude });
        let chart = self.repository.load_chart_of_accounts(context).await?;
        let records = self.repository.load_ledger_records(context, request.date_to, request.include_drafts).await?;
        let entries: Vec<LedgerEntry<'_>> = records.iter()
            .map(|record| LedgerEntry { journal: &record.journal, kind: record.kind }).collect();
        let report = compute_trial_balance(&entries, &chart, query).map_err(ApplicationError::Domain)?;
        Ok(report.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting_domain::{
        account::{Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts},
        journal::{JournalEntry, JournalLine, JournalStatus},
        ledger::LedgerEntryKind,
        money::Money,
    };
    use crate::{context::AuthenticatedContext, ports::LedgerRecord};

    struct MemoryReadRepository { chart: ChartOfAccounts, records: Vec<LedgerRecord> }

    #[async_trait::async_trait]
    impl AccountingReadRepository for MemoryReadRepository {
        async fn load_chart_of_accounts(&self, _context: &AuthenticatedContext) -> Result<ChartOfAccounts, RepositoryError> {
            Ok(self.chart.clone())
        }
        async fn load_ledger_records(&self, _context: &AuthenticatedContext, through_date: JalaliDate, include_drafts: bool) -> Result<Vec<LedgerRecord>, RepositoryError> {
            Ok(self.records.iter().filter(|record| record.journal.date <= through_date && (include_drafts || record.journal.status == JournalStatus::Posted)).cloned().collect())
        }
    }

    fn date(value: &str) -> JalaliDate { JalaliDate::parse(value).unwrap() }
    fn chart() -> ChartOfAccounts {
        ChartOfAccounts::new(vec![
            Account { code: "1".into(), title: "Assets".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: false, active: true },
            Account { code: "11".into(), title: "Bank".into(), level: AccountLevel::General, parent_code: Some("1".into()), group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: false, active: true },
            Account { code: "4".into(), title: "Income".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Revenue, normal_side: AccountNormalSide::Credit, requires_party: false, active: true },
        ]).unwrap()
    }
    fn journal(id: &str, status: JournalStatus, amount: i128) -> JournalEntry {
        JournalEntry {
            id: id.into(), document_number: id.into(), date: date("1404/09/10"), description: String::new(), status,
            lines: vec![
                JournalLine { account_code: "11".into(), description: String::new(), debit: Money::new(amount, Currency::Irr, 0).unwrap(), credit: Money::new(0, Currency::Irr, 0).unwrap(), party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "4".into(), description: String::new(), debit: Money::new(0, Currency::Irr, 0).unwrap(), credit: Money::new(amount, Currency::Irr, 0).unwrap(), party_id: None, cost_center_id: None, project_id: None },
            ],
        }
    }

    #[tokio::test]
    async fn trial_balance_query_returns_application_dto_and_excludes_drafts_by_default() {
        let repository = MemoryReadRepository {
            chart: chart(),
            records: vec![
                LedgerRecord { journal: journal("posted", JournalStatus::Posted, 100), kind: LedgerEntryKind::Regular },
                LedgerRecord { journal: journal("draft", JournalStatus::Draft, 50), kind: LedgerEntryKind::Regular },
            ],
        };
        let queries = AccountingQueries::new(repository);
        let context = AuthenticatedContext::new("tenant-test", "actor-test").unwrap();
        let request = TrialBalanceRequest::new(date("1404/09/01"), date("1404/09/30"), Currency::Irr, 0);
        let report = queries.trial_balance(&context, request).await.unwrap();
        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.total_turnover_debit.minor_units, 100);
        assert_eq!(report.total_turnover_credit.minor_units, 100);
        assert_eq!(report.date_from, "1404/09/01");
        assert_eq!(report.currency, "IRR");
    }
}
