//! Server-side validation of offline accounting operations.
//! A device signature authenticates the sender; it never substitutes for
//! decrypting the payload and re-running authoritative Domain invariants.
use std::collections::BTreeSet;

use accounting_domain::{
    validate_for_posting, ChartOfAccounts, Currency, FiscalPeriod, JournalEntry,
    JournalLine, JournalStatus, Money, PostingPolicy, ValidationError,
};
use async_trait::async_trait;
use serde::Deserialize;

use crate::{offline::LocalOperationEnvelope, ports::RepositoryError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSyncOperation {
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
    pub operation_id: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub aggregate_revision: u64,
    pub schema_version: u32,
    pub payload_hash: [u8; 32],
    pub encrypted_payload: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SyncValidationContext {
    pub chart: ChartOfAccounts,
    pub fiscal_period: FiscalPeriod,
    pub posting_policy: PostingPolicy,
    pub known_party_ids: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadDecryptionError {
    InvalidEnvelope,
    AuthenticationFailed,
    KeyUnavailable,
    KeyRevoked,
    ProviderUnavailable,
}

/// Infrastructure implementation must obtain a tenant-scoped DEK from the
/// configured KMS/HSM. It must not accept a key supplied by the operation.
#[async_trait]
pub trait TenantPayloadDecryptor: Send + Sync {
    async fn decrypt(
        &self,
        tenant_id: &str,
        device_id: &str,
        operation_id: &str,
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, PayloadDecryptionError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncTerminalDecision {
    AcceptedJournalDraft(JournalEntry),
    Conflict { code: String },
    Rejected { code: String },
}

/// Repository owns leasing and a single DB transaction for central draft
/// persistence + immutable terminal decision + audit event. It must reject
/// duplicate decisions and never mark a journal posted here.
#[async_trait]
pub trait SyncValidationRepository: Send + Sync {
    async fn claim_pending(
        &self,
        tenant_id: &str,
        worker_id: &str,
        limit: usize,
        lease_seconds: u32,
    ) -> Result<Vec<PendingSyncOperation>, RepositoryError>;

    async fn load_authoritative_context(
        &self,
        operation: &PendingSyncOperation,
        fiscal_year: u16,
    ) -> Result<SyncValidationContext, RepositoryError>;

    async fn defer_retry(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        error_code: &str,
    ) -> Result<(), RepositoryError>;

    async fn finalize_operation(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        decision: SyncTerminalDecision,
    ) -> Result<SyncTerminalDecision, RepositoryError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncValidationSummary {
    pub claimed: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub conflicts: usize,
    pub retryable: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncValidationError {
    InvalidBatch,
    Repository(RepositoryError),
}

impl From<RepositoryError> for SyncValidationError {
    fn from(value: RepositoryError) -> Self { Self::Repository(value) }
}

impl std::fmt::Display for SyncValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBatch => formatter.write_str("sync validation batch is invalid"),
            Self::Repository(error) => write!(formatter, "sync validation repository error: {error}"),
        }
    }
}

impl std::error::Error for SyncValidationError {}


pub struct SyncValidationService<R, D> {
    repository: R,
    decryptor: D,
}

impl<R, D> SyncValidationService<R, D>
where
    R: SyncValidationRepository,
    D: TenantPayloadDecryptor,
{
    pub fn new(repository: R, decryptor: D) -> Self { Self { repository, decryptor } }

    pub async fn process_batch(
        &self,
        tenant_id: &str,
        worker_id: &str,
        limit: usize,
        lease_seconds: u32,
    ) -> Result<SyncValidationSummary, SyncValidationError> {
        if worker_id.trim().is_empty() || limit == 0 || limit > 100 || !(10..=900).contains(&lease_seconds) {
            return Err(SyncValidationError::InvalidBatch);
        }
        if tenant_id.trim().is_empty() {
            return Err(SyncValidationError::InvalidBatch);
        }
        let operations = self.repository.claim_pending(tenant_id, worker_id, limit, lease_seconds).await?;
        let mut summary = SyncValidationSummary { claimed: operations.len(), ..Default::default() };
        for operation in operations {
            if operation.tenant_id != tenant_id {
                return Err(SyncValidationError::InvalidBatch);
            }
            match self.validate_one(&operation).await {
                Ok(decision) => {
                    let final_decision = self.repository.finalize_operation(worker_id, &operation, decision).await?;
                    match final_decision {
                        SyncTerminalDecision::AcceptedJournalDraft(_) => summary.accepted += 1,
                        SyncTerminalDecision::Conflict { .. } => summary.conflicts += 1,
                        SyncTerminalDecision::Rejected { .. } => summary.rejected += 1,
                    }
                }
                Err(ValidationAttemptError::Retryable(code)) => {
                    self.repository.defer_retry(worker_id, &operation, &code).await?;
                    summary.retryable += 1;
                }
                Err(ValidationAttemptError::Rejected(code)) => {
                    let final_decision = self.repository.finalize_operation(
                        worker_id,
                        &operation,
                        SyncTerminalDecision::Rejected { code },
                    ).await?;
                    match final_decision {
                        SyncTerminalDecision::AcceptedJournalDraft(_) => summary.accepted += 1,
                        SyncTerminalDecision::Conflict { .. } => summary.conflicts += 1,
                        SyncTerminalDecision::Rejected { .. } => summary.rejected += 1,
                    }
                }
            }
        }
        Ok(summary)
    }

    async fn validate_one(
        &self,
        operation: &PendingSyncOperation,
    ) -> Result<SyncTerminalDecision, ValidationAttemptError> {
        if operation.aggregate_type != "journal"
            || operation.schema_version != 1
            || operation.aggregate_revision == 0
            || operation.encrypted_payload.is_empty()
        {
            return Err(ValidationAttemptError::Rejected("unsupported_operation_envelope".into()));
        }
        if LocalOperationEnvelope::hash_payload(&operation.encrypted_payload) != operation.payload_hash {
            return Err(ValidationAttemptError::Rejected("payload_hash_mismatch".into()));
        }
        if operation.tenant_id.trim().is_empty()
            || operation.actor_id.trim().is_empty()
            || operation.device_id.trim().is_empty()
            || operation.operation_id.trim().is_empty() {
            return Err(ValidationAttemptError::Rejected("invalid_operation_scope".into()));
        }

        let plaintext = self.decryptor.decrypt(
            &operation.tenant_id,
            &operation.device_id,
            &operation.operation_id,
            &operation.encrypted_payload,
        ).await.map_err(|error| match error {
            PayloadDecryptionError::KeyUnavailable =>
                ValidationAttemptError::Retryable("tenant_key_unavailable".into()),
            PayloadDecryptionError::ProviderUnavailable =>
                ValidationAttemptError::Retryable("kms_provider_unavailable".into()),
            PayloadDecryptionError::KeyRevoked =>
                ValidationAttemptError::Rejected("tenant_key_revoked".into()),
            PayloadDecryptionError::InvalidEnvelope =>
                ValidationAttemptError::Rejected("invalid_encrypted_payload".into()),
            PayloadDecryptionError::AuthenticationFailed =>
                ValidationAttemptError::Rejected("payload_authentication_failed".into()),
        })?;

        let snapshot: JournalSnapshot = serde_json::from_slice(&plaintext)
            .map_err(|_| ValidationAttemptError::Rejected("invalid_journal_payload".into()))?;
        if snapshot.id != operation.aggregate_id || snapshot.status != "draft" {
            return Err(ValidationAttemptError::Rejected("journal_identity_or_state_mismatch".into()));
        }
        if snapshot.lines.is_empty() || snapshot.lines.len() > 10_000
            || snapshot.document_number.trim().is_empty() || snapshot.document_number.len() > 512
            || snapshot.description.len() > 16_384 {
            return Err(ValidationAttemptError::Rejected("journal_payload_limits_exceeded".into()));
        }
        let journal = snapshot.into_domain()
            .map_err(|code| ValidationAttemptError::Rejected(code.into()))?;
        let authoritative = self.repository.load_authoritative_context(operation, journal.date.year).await
            .map_err(|error| {
                match error.code.as_str() {
                    "forbidden" | "device_revoked" =>
                        ValidationAttemptError::Rejected("sync_authorization_revoked".into()),
                    "invalid_identifier" =>
                        ValidationAttemptError::Rejected("invalid_journal_identifier".into()),
                    "dependency_failed" =>
                        ValidationAttemptError::Rejected("sync_dependency_not_accepted".into()),
                    code => ValidationAttemptError::Retryable(code.to_owned()),
                }
            })?;
        for line in &journal.lines {
            if let Some(party_id) = &line.party_id {
                if !authoritative.known_party_ids.contains(party_id) {
                    return Err(ValidationAttemptError::Rejected("unknown_party_reference".into()));
                }
            }
        }
        let errors = validate_for_posting(
            &journal,
            &authoritative.chart,
            &authoritative.fiscal_period,
            authoritative.posting_policy,
        );
        if !errors.is_empty() {
            return Err(ValidationAttemptError::Rejected(validation_code(&errors).into()));
        }
        // The central sync path accepts a draft only. Posting remains a separate
        // online command with its own current authorization and idempotency key.
        Ok(SyncTerminalDecision::AcceptedJournalDraft(journal))
    }
}

#[derive(Debug)]
enum ValidationAttemptError {
    Retryable(String),
    Rejected(String),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalSnapshot {
    id: String,
    document_number: String,
    date: String,
    description: String,
    status: String,
    lines: Vec<JournalLineSnapshot>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalLineSnapshot {
    account_code: String,
    description: String,
    debit_units: String,
    debit_currency: String,
    debit_scale: u8,
    credit_units: String,
    credit_currency: String,
    credit_scale: u8,
    party_id: Option<String>,
    cost_center_id: Option<String>,
    project_id: Option<String>,
}

impl JournalSnapshot {
    fn into_domain(self) -> Result<JournalEntry, &'static str> {
        let date = accounting_domain::JalaliDate::parse(&self.date)
            .map_err(|_| "invalid_journal_date")?;
        let mut lines = Vec::with_capacity(self.lines.len());
        for line in self.lines {
            let debit_currency = line.debit_currency.parse::<Currency>()
                .map_err(|_| "invalid_debit_currency")?;
            let credit_currency = line.credit_currency.parse::<Currency>()
                .map_err(|_| "invalid_credit_currency")?;
            let debit_units = line.debit_units.parse::<i128>()
                .map_err(|_| "invalid_debit_amount")?;
            let credit_units = line.credit_units.parse::<i128>()
                .map_err(|_| "invalid_credit_amount")?;
            let debit = Money::new(debit_units, debit_currency, line.debit_scale)
                .map_err(|_| "invalid_debit_money")?;
            let credit = Money::new(credit_units, credit_currency, line.credit_scale)
                .map_err(|_| "invalid_credit_money")?;
            lines.push(JournalLine {
                account_code: line.account_code,
                description: line.description,
                debit,
                credit,
                party_id: line.party_id,
                cost_center_id: line.cost_center_id,
                project_id: line.project_id,
            });
        }
        Ok(JournalEntry {
            id: self.id,
            document_number: self.document_number,
            date,
            description: self.description,
            status: JournalStatus::Draft,
            lines,
        })
    }
}

fn validation_code(errors: &[ValidationError]) -> &'static str {
    if errors.iter().any(|e| matches!(e, ValidationError::LockedPeriod)) {
        "fiscal_period_locked"
    } else if errors.iter().any(|e| matches!(e, ValidationError::DateOutsideFiscalYear)) {
        "journal_outside_fiscal_period"
    } else if errors.iter().any(|e| matches!(e, ValidationError::UnknownOrInactiveAccount { .. })) {
        "unknown_or_inactive_account"
    } else if errors.iter().any(|e| matches!(e, ValidationError::Unbalanced { .. })) {
        "journal_unbalanced"
    } else {
        "journal_domain_validation_failed"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting_domain::{
        Account, AccountGroup, AccountLevel, AccountNormalSide,
    };
    use std::{collections::BTreeSet, sync::{Arc, Mutex}};

    #[derive(Clone)]
    struct FakeDecryptor(Vec<u8>);
    #[async_trait]
    impl TenantPayloadDecryptor for FakeDecryptor {
        async fn decrypt(&self, _: &str, _: &str, _: &str, _: &[u8]) -> Result<Vec<u8>, PayloadDecryptionError> {
            Ok(self.0.clone())
        }
    }

    #[derive(Clone)]
    struct FakeRepository {
        decision: Arc<Mutex<Option<SyncTerminalDecision>>>,
    }
    #[async_trait]
    impl SyncValidationRepository for FakeRepository {
        async fn claim_pending(&self, _: &str, _: &str, _: usize, _: u32) -> Result<Vec<PendingSyncOperation>, RepositoryError> {
            Ok(vec![PendingSyncOperation {
                tenant_id: "00000000-0000-0000-0000-000000000001".into(),
                actor_id: "00000000-0000-0000-0000-000000000002".into(),
                device_id: "00000000-0000-0000-0000-000000000003".into(),
                operation_id: "00000000-0000-0000-0000-000000000004".into(),
                aggregate_type: "journal".into(), aggregate_id: "journal-1".into(),
                aggregate_revision: 1, schema_version: 1,
                payload_hash: LocalOperationEnvelope::hash_payload(&[1]),
                encrypted_payload: vec![1],
            }])
        }
        async fn load_authoritative_context(&self, _: &PendingSyncOperation, _: u16) -> Result<SyncValidationContext, RepositoryError> {
            let chart = ChartOfAccounts::new(vec![
                Account { code:"1".into(), title:"Assets".into(), level:AccountLevel::Group, parent_code:None, group:AccountGroup::Asset, normal_side:AccountNormalSide::Debit, requires_party:false, active:true },
                Account { code:"11".into(), title:"Bank".into(), level:AccountLevel::General, parent_code:Some("1".into()), group:AccountGroup::Asset, normal_side:AccountNormalSide::Debit, requires_party:false, active:true },
                Account { code:"2".into(), title:"Income".into(), level:AccountLevel::Group, parent_code:None, group:AccountGroup::Revenue, normal_side:AccountNormalSide::Credit, requires_party:false, active:true },
            ]).unwrap();
            Ok(SyncValidationContext {
                chart, fiscal_period: FiscalPeriod::new(1404, None),
                posting_policy: PostingPolicy::default(),
                known_party_ids: BTreeSet::new(),
            })
        }
        async fn defer_retry(&self, _: &str, _: &PendingSyncOperation, _: &str) -> Result<(), RepositoryError> {
            Ok(())
        }
        async fn finalize_operation(&self, _: &str, _: &PendingSyncOperation, decision: SyncTerminalDecision) -> Result<SyncTerminalDecision, RepositoryError> {
            *self.decision.lock().unwrap() = Some(decision.clone());
            Ok(decision)
        }
    }

    fn snapshot(id: &str, credit: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "id": id, "document_number": "OFF-1", "date": "1404/01/01",
            "description": "offline", "status": "draft",
            "lines": [
                {"account_code":"11","description":"bank","debit_units":"1000","debit_currency":"IRR","debit_scale":0,"credit_units":"0","credit_currency":"IRR","credit_scale":0,"party_id":null,"cost_center_id":null,"project_id":null},
                {"account_code":"2","description":"income","debit_units":"0","debit_currency":"IRR","debit_scale":0,"credit_units":credit,"credit_currency":"IRR","credit_scale":0,"party_id":null,"cost_center_id":null,"project_id":null}
            ]
        })).unwrap()
    }

    #[tokio::test]
    async fn accepts_only_a_valid_draft_after_decryption_and_domain_validation() {
        let repo = FakeRepository { decision: Arc::new(Mutex::new(None)) };
        let service = SyncValidationService::new(repo.clone(), FakeDecryptor(snapshot("journal-1", "1000")));
        let result = service.process_batch("00000000-0000-0000-0000-000000000001", "worker-a", 10, 60).await.unwrap();
        assert_eq!(result.accepted, 1);
        assert!(matches!(repo.decision.lock().unwrap().as_ref(), Some(SyncTerminalDecision::AcceptedJournalDraft(_))));
    }

    #[tokio::test]
    async fn rejects_tampered_aggregate_identity_and_unbalanced_journals() {
        for payload in [snapshot("other-journal", "1000"), snapshot("journal-1", "900")] {
            let repo = FakeRepository { decision: Arc::new(Mutex::new(None)) };
            let service = SyncValidationService::new(repo.clone(), FakeDecryptor(payload));
            let result = service.process_batch("00000000-0000-0000-0000-000000000001", "worker-a", 10, 60).await.unwrap();
            assert_eq!(result.rejected, 1);
            assert!(matches!(repo.decision.lock().unwrap().as_ref(), Some(SyncTerminalDecision::Rejected { .. })));
        }
    }
}
