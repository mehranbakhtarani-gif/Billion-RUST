//! Offline journal commit use case. Domain validation runs before a durable
//! local transaction; the resulting state remains pending central validation.
use accounting_domain::{
    validate_for_posting, ChartOfAccounts, FiscalPeriod, JournalEntry, JournalStatus,
    PostingPolicy, ValidationError,
};
use serde::Serialize;

use crate::{
    context::AuthenticatedContext,
    offline::{
        LocalAccountingStore, LocalCommitState, LocalOperationEnvelope, LocalOperationSigner,
        LocalOutboxItem, LocalPayloadProtector, LocalStoreError,
    },
    offline_authorization::VerifiedOfflineAuthorization,
};

#[derive(Debug, Clone)]
pub struct LocalJournalCommitRequest {
    pub operation_id: String,
    pub device_id: String,
    pub aggregate_revision: u64,
    pub created_at_unix_ms: u64,
    pub dependencies: Vec<String>,
    pub journal: JournalEntry,
    pub chart: ChartOfAccounts,
    pub fiscal_period: FiscalPeriod,
    pub posting_policy: PostingPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalJournalCommitResult {
    pub operation_id: String,
    pub device_sequence: u64,
    pub state: LocalCommitState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalJournalCommitError {
    AuthorizationDenied,
    GrantExpired,
    ScopeMismatch,
    AlreadyPosted,
    InvalidRequest,
    DomainValidation(Vec<ValidationError>),
    PayloadProtection,
    DeviceSigning,
    LocalStorage(LocalStoreError),
}

#[derive(Serialize)]
struct JournalSnapshot<'a> {
    id: &'a str,
    document_number: &'a str,
    date: String,
    description: &'a str,
    status: &'static str,
    lines: Vec<JournalLineSnapshot<'a>>,
}

#[derive(Serialize)]
struct JournalLineSnapshot<'a> {
    account_code: &'a str,
    description: &'a str,
    debit_units: String,
    debit_currency: &'static str,
    debit_scale: u8,
    credit_units: String,
    credit_currency: &'static str,
    credit_scale: u8,
    party_id: &'a Option<String>,
    cost_center_id: &'a Option<String>,
    project_id: &'a Option<String>,
}

fn snapshot(journal: &JournalEntry) -> JournalSnapshot<'_> {
    JournalSnapshot {
        id: &journal.id,
        document_number: &journal.document_number,
        date: journal.date.format(),
        description: &journal.description,
        status: match journal.status {
            JournalStatus::Draft => "draft",
            JournalStatus::Posted => "posted",
        },
        lines: journal.lines.iter().map(|line| JournalLineSnapshot {
            account_code: &line.account_code,
            description: &line.description,
            debit_units: line.debit.units().to_string(),
            debit_currency: line.debit.currency().code(),
            debit_scale: line.debit.scale(),
            credit_units: line.credit.units().to_string(),
            credit_currency: line.credit.currency().code(),
            credit_scale: line.credit.scale(),
            party_id: &line.party_id,
            cost_center_id: &line.cost_center_id,
            project_id: &line.project_id,
        }).collect(),
    }
}

pub struct LocalJournalCommands<S, P, K> {
    store: S,
    protector: P,
    signer: K,
}

impl<S, P, K> LocalJournalCommands<S, P, K>
where
    S: LocalAccountingStore,
    P: LocalPayloadProtector,
    K: LocalOperationSigner,
{
    pub fn new(store: S, protector: P, signer: K) -> Self {
        Self { store, protector, signer }
    }

    pub async fn commit_local(
        &self,
        context: &AuthenticatedContext,
        authorization: &VerifiedOfflineAuthorization,
        trusted_now_unix: u64,
        request: LocalJournalCommitRequest,
    ) -> Result<LocalJournalCommitResult, LocalJournalCommitError> {
        if authorization.tenant_id != context.tenant_id()
            || authorization.actor_id != context.actor_id()
            || authorization.device_id != request.device_id {
            return Err(LocalJournalCommitError::ScopeMismatch);
        }
        if trusted_now_unix >= authorization.expires_at_unix {
            return Err(LocalJournalCommitError::GrantExpired);
        }
        if !authorization.permits("journal.local_commit", "journal.local_commit.v1")
            || !authorization.permits_data_scope("journal") {
            return Err(LocalJournalCommitError::AuthorizationDenied);
        }
        if request.operation_id.trim().is_empty()
            || request.device_id.trim().is_empty()
            || request.aggregate_revision == 0
            || request.dependencies.len() > 256
            || request.journal.id.trim().is_empty()
            || request.journal.status != JournalStatus::Draft {
            return Err(if request.journal.status == JournalStatus::Posted {
                LocalJournalCommitError::AlreadyPosted
            } else {
                LocalJournalCommitError::InvalidRequest
            });
        }

        let errors = validate_for_posting(
            &request.journal,
            &request.chart,
            &request.fiscal_period,
            request.posting_policy,
        );
        if !errors.is_empty() {
            return Err(LocalJournalCommitError::DomainValidation(errors));
        }

        let plaintext = serde_json::to_vec(&snapshot(&request.journal))
            .map_err(|_| LocalJournalCommitError::InvalidRequest)?;
        let encrypted_payload = self.protector.protect(
            context.tenant_id(),
            &request.device_id,
            &request.operation_id,
            &plaintext,
        ).map_err(|_| LocalJournalCommitError::PayloadProtection)?;
        let device_sequence = self.store.allocate_device_sequence(
            context.tenant_id(),
            &request.device_id,
        ).await.map_err(LocalJournalCommitError::LocalStorage)?;

        let mut envelope = LocalOperationEnvelope {
            tenant_id: context.tenant_id().to_owned(),
            actor_id: context.actor_id().to_owned(),
            device_id: request.device_id,
            operation_id: request.operation_id.clone(),
            aggregate_type: "journal".into(),
            aggregate_id: request.journal.id,
            aggregate_revision: request.aggregate_revision,
            device_sequence,
            schema_version: 1,
            created_at_unix_ms: request.created_at_unix_ms,
            payload_hash: LocalOperationEnvelope::hash_payload(&encrypted_payload),
            encrypted_payload,
            device_signature: Vec::new(),
            dependencies: request.dependencies,
        };
        self.signer.sign(&mut envelope).map_err(|_| LocalJournalCommitError::DeviceSigning)?;
        let item = LocalOutboxItem {
            envelope,
            state: LocalCommitState::CommittedPendingSync,
            attempts: 0,
            last_error_code: None,
        };
        self.store.commit_local_operation(&item).await
            .map_err(LocalJournalCommitError::LocalStorage)?;
        Ok(LocalJournalCommitResult {
            operation_id: request.operation_id,
            device_sequence,
            state: LocalCommitState::CommittedPendingSync,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting_domain::{Currency, JalaliDate, JournalLine, Money};

    #[test]
    fn snapshot_preserves_exact_integer_money_and_dimensions() {
        let journal = JournalEntry {
            id: "journal-1".into(),
            document_number: "LOCAL-1".into(),
            date: JalaliDate::new(1404, 1, 1).unwrap(),
            description: "offline".into(),
            status: JournalStatus::Draft,
            lines: vec![JournalLine {
                account_code: "1101".into(),
                description: "receivable".into(),
                debit: Money::new(i128::MAX, Currency::Irr, 0).unwrap(),
                credit: Money::zero(Currency::Irr),
                party_id: Some("party-1".into()),
                cost_center_id: Some("cc-1".into()),
                project_id: None,
            }],
        };
        let encoded = serde_json::to_vec(&snapshot(&journal)).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(value["lines"][0]["debit_units"], i128::MAX.to_string());
        assert_eq!(value["lines"][0]["party_id"], "party-1");
        assert_eq!(value["lines"][0]["cost_center_id"], "cc-1");
    }
}
