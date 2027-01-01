use accounting_domain::{
    compute_financial_statements, compute_trial_balance,
    financial_statements::FinancialStatementMapping,
    ledger::{ClosingEntryPolicy, DraftPolicy, LedgerEntry, TrialBalanceQuery},
};
use crate::{
    context::AuthenticatedContext,
    dto::FinancialStatementsReportDto,
    ports::AccountingReadRepository,
    queries::{ApplicationError, TrialBalanceRequest},
};

/// GL-derived statements. The current domain uses one snapshot for both balance sheet and P&L.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancialStatementsRequest {
    pub trial_balance: TrialBalanceRequest,
    pub mapping: FinancialStatementMapping,
}

impl<R: AccountingReadRepository> crate::queries::AccountingQueries<R> {
    pub async fn financial_statements(
        &self,
        context: &AuthenticatedContext,
        request: FinancialStatementsRequest,
    ) -> Result<FinancialStatementsReportDto, ApplicationError> {
        let q = TrialBalanceQuery::new(
            request.trial_balance.date_from, request.trial_balance.date_to,
            request.trial_balance.currency, request.trial_balance.scale,
        ).map_err(ApplicationError::InvalidRequest)?
            .with_drafts(if request.trial_balance.include_drafts { DraftPolicy::IncludeForPreview } else { DraftPolicy::Exclude })
            .with_closing_entries(if request.trial_balance.include_closing_entries { ClosingEntryPolicy::Include } else { ClosingEntryPolicy::Exclude });
        let chart = self.repository.load_chart_of_accounts(context).await?;
        let records = self.repository.load_ledger_records(context, request.trial_balance.date_to, request.trial_balance.include_drafts).await?;
        let entries: Vec<LedgerEntry<'_>> = records.iter().map(|r| LedgerEntry { journal: &r.journal, kind: r.kind }).collect();
        let tb = compute_trial_balance(&entries, &chart, q).map_err(ApplicationError::Domain)?;
        let drafts = if request.trial_balance.include_drafts { DraftPolicy::IncludeForPreview } else { DraftPolicy::Exclude };
        let report = compute_financial_statements(&tb, None, &entries, &chart, &request.mapping, drafts)
            .map_err(ApplicationError::FinancialStatements)?;
        Ok(report.into())
    }
}
