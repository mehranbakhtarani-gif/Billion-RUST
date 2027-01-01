use accounting_domain::{
    reconcile_subsidiary_control_accounts,
    ledger::{ClosingEntryPolicy, DraftPolicy, LedgerEntry, TrialBalanceQuery},
    subsidiary_reconciliation::SubsidiaryControlMapping,
};
use crate::{
    context::AuthenticatedContext,
    dto::PartyAttributionReportDto,
    ports::{AccountingReadRepository, PartyDirectoryReadRepository},
    queries::{ApplicationError, TrialBalanceRequest},
};

/// GL party attribution; this is not an independent invoice/subledger reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyAttributionRequest {
    pub trial_balance: TrialBalanceRequest,
    pub mapping: SubsidiaryControlMapping,
}

impl<R: AccountingReadRepository + PartyDirectoryReadRepository> crate::queries::AccountingQueries<R> {
    pub async fn party_attribution(
        &self,
        context: &AuthenticatedContext,
        request: PartyAttributionRequest,
    ) -> Result<PartyAttributionReportDto, ApplicationError> {
        let q = TrialBalanceQuery::new(
            request.trial_balance.date_from, request.trial_balance.date_to,
            request.trial_balance.currency, request.trial_balance.scale,
        ).map_err(ApplicationError::InvalidRequest)?
            .with_drafts(if request.trial_balance.include_drafts { DraftPolicy::IncludeForPreview } else { DraftPolicy::Exclude })
            .with_closing_entries(if request.trial_balance.include_closing_entries { ClosingEntryPolicy::Include } else { ClosingEntryPolicy::Exclude });
        let chart = self.repository.load_chart_of_accounts(context).await?;
        let records = self.repository.load_ledger_records(context, request.trial_balance.date_to, request.trial_balance.include_drafts).await?;
        let known_party_ids = self.repository.load_known_party_ids(context).await?;
        let entries: Vec<LedgerEntry<'_>> = records.iter().map(|r| LedgerEntry { journal: &r.journal, kind: r.kind }).collect();
        let report = reconcile_subsidiary_control_accounts(&entries, &chart, &known_party_ids, q, &request.mapping)
            .map_err(ApplicationError::PartyAttribution)?;
        Ok(report.into())
    }
}
