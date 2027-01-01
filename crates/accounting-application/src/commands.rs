use accounting_domain::{
    validate_for_posting,
    date::FiscalPeriod,
    journal::JournalStatus,
    validation::PostingPolicy,
};
use sha2::{Digest, Sha256};
use crate::{
    context::AuthenticatedContext,
    dto::JournalPostingResultDto,
    ports::{AccountingUnitOfWork, IdempotencyClaim, IdempotencyError, JournalPostingAuthorizer},
    queries::ApplicationError,
};

const POST_OPERATION: &str = "journal.post.v1";

fn posting_request_hash(journal_id: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(POST_OPERATION.as_bytes());
    hasher.update([0]);
    hasher.update((journal_id.len() as u64).to_be_bytes());
    hasher.update(journal_id.as_bytes());
    hasher.finalize().into()
}

fn map_idempotency_error(error: IdempotencyError) -> ApplicationError {
    match error {
        IdempotencyError::KeyConflict => ApplicationError::IdempotencyKeyConflict,
        IdempotencyError::InProgress => ApplicationError::IdempotencyInProgress,
        IdempotencyError::Repository(error) => ApplicationError::Repository(error),
    }
}

/// Commands that change journal state. Tenant and actor context is created by
/// authenticated server middleware, not accepted as raw UI permission claims.
pub struct JournalCommands<U, A> {
    unit_of_work: U,
    authorizer: A,
    posting_policy: PostingPolicy,
}

impl<U, A> JournalCommands<U, A>
where
    U: AccountingUnitOfWork,
    A: JournalPostingAuthorizer,
{
    pub fn new(unit_of_work: U, authorizer: A, posting_policy: PostingPolicy) -> Self {
        Self { unit_of_work, authorizer, posting_policy }
    }

    /// Validate and post a draft atomically. A repeated key with the same
    /// semantic request replays the original response; a different request conflicts.
    pub async fn post_draft(
        &self,
        context: &AuthenticatedContext,
        journal_id: &str,
        idempotency_key: &str,
    ) -> Result<JournalPostingResultDto, ApplicationError> {
        if journal_id.trim().is_empty() {
            return Err(ApplicationError::InvalidCommand { field: "journal_id" });
        }
        if idempotency_key.trim().is_empty() || idempotency_key.len() > 128 {
            return Err(ApplicationError::InvalidCommand { field: "idempotency_key" });
        }
        self.authorizer.authorize_posting(context, journal_id).await
            .map_err(ApplicationError::Authorization)?;

        let request_hash = posting_request_hash(journal_id);
        let mut tx = self.unit_of_work.begin_transaction(context).await?;
        let outcome = async {
            // Authorization is rechecked before exposing even a stored replay.
            tx.authorize_posting(context.actor_id(), journal_id).await
                .map_err(ApplicationError::Authorization)?;

            match tx.claim_idempotency(POST_OPERATION, idempotency_key, &request_hash).await
                .map_err(map_idempotency_error)? {
                IdempotencyClaim::Replay(result) => return Ok(result),
                IdempotencyClaim::Acquired => {}
            }

            let mut journal = tx.load_journal_for_update(journal_id).await?
                .ok_or_else(|| ApplicationError::JournalNotFound { journal_id: journal_id.to_owned() })?;
            if journal.status == JournalStatus::Posted {
                return Err(ApplicationError::JournalAlreadyPosted { journal_id: journal_id.to_owned() });
            }

            let chart = tx.load_chart_of_accounts().await?;
            let period: FiscalPeriod = tx.load_fiscal_period(journal.date.year).await?;
            let errors = validate_for_posting(&journal, &chart, &period, self.posting_policy);
            if !errors.is_empty() { return Err(ApplicationError::PostingValidation(errors)); }

            journal.status = JournalStatus::Posted;
            tx.save_posted_journal(&journal).await?;
            let result = JournalPostingResultDto {
                journal_id: journal.id,
                document_number: journal.document_number,
                date: journal.date.format(),
                status: "posted".to_owned(),
                line_count: journal.lines.len(),
            };
            tx.complete_idempotency(POST_OPERATION, idempotency_key, &request_hash, &result).await?;
            Ok(result)
        }.await;

        match outcome {
            Ok(result) => { tx.commit().await?; Ok(result) }
            Err(error) => { tx.rollback().await?; Err(error) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::{Arc, Mutex}};
    use accounting_domain::{
        account::{Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts},
        date::JalaliDate,
        journal::{JournalEntry, JournalLine},
        money::{Currency, Money},
        validation::ValidationError,
    };
    use crate::{
        context::AuthenticatedContext,
        ports::{AccountingUnitOfWork, AuthorizationError, IdempotencyClaim, IdempotencyError, JournalPostingAuthorizer, JournalPostingTransaction, RepositoryError},
    };

    struct AllowPosting;
    #[async_trait::async_trait]
    impl JournalPostingAuthorizer for AllowPosting {
        async fn authorize_posting(&self, _context: &AuthenticatedContext, _journal_id: &str) -> Result<(), AuthorizationError> { Ok(()) }
    }
    struct DenyPosting;
    #[async_trait::async_trait]
    impl JournalPostingAuthorizer for DenyPosting {
        async fn authorize_posting(&self, _context: &AuthenticatedContext, _journal_id: &str) -> Result<(), AuthorizationError> {
            Err(AuthorizationError::new("forbidden", "posting is not permitted"))
        }
    }

    type MemoryIdempotencyRecords = HashMap<String, ([u8; 32], Option<JournalPostingResultDto>)>;
    type MemoryIdempotencyStore = Arc<Mutex<MemoryIdempotencyRecords>>;

    #[derive(Clone)]
    struct MemoryUnitOfWork { journal: Arc<Mutex<JournalEntry>>, idempotency: MemoryIdempotencyStore, chart: ChartOfAccounts, period: FiscalPeriod }
    struct MemoryTransaction { journal: JournalEntry, store: Arc<Mutex<JournalEntry>>, idempotency: MemoryIdempotencyRecords, idempotency_store: MemoryIdempotencyStore, chart: ChartOfAccounts, period: FiscalPeriod }

    #[async_trait::async_trait]
    impl JournalPostingTransaction for MemoryTransaction {
        async fn claim_idempotency(&mut self, _operation: &str, key: &str, request_hash: &[u8; 32]) -> Result<IdempotencyClaim, IdempotencyError> {
            if let Some((existing_hash, response)) = self.idempotency.get(key) {
                if existing_hash != request_hash { return Err(IdempotencyError::KeyConflict); }
                return response.clone().map(IdempotencyClaim::Replay).ok_or(IdempotencyError::InProgress);
            }
            self.idempotency.insert(key.to_owned(), (*request_hash, None));
            Ok(IdempotencyClaim::Acquired)
        }
        async fn complete_idempotency(&mut self, _operation: &str, key: &str, request_hash: &[u8; 32], result: &JournalPostingResultDto) -> Result<(), RepositoryError> {
            let Some((stored_hash, response)) = self.idempotency.get_mut(key) else { return Err(RepositoryError::new("idempotency_claim_missing", "claim does not exist")); };
            if stored_hash != request_hash || response.is_some() { return Err(RepositoryError::new("idempotency_claim_invalid", "claim cannot be completed")); }
            *response = Some(result.clone());
            Ok(())
        }
        async fn authorize_posting(&mut self, _actor_id: &str, _journal_id: &str) -> Result<(), crate::ports::AuthorizationError> { Ok(()) }
        async fn load_journal_for_update(&mut self, id: &str) -> Result<Option<JournalEntry>, RepositoryError> {
            Ok((self.journal.id == id).then(|| self.journal.clone()))
        }
        async fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError> { Ok(self.chart.clone()) }
        async fn load_fiscal_period(&mut self, year: u16) -> Result<FiscalPeriod, RepositoryError> {
            if self.period.year != year { return Err(RepositoryError::new("period_not_found", "fiscal period not found")); }
            Ok(self.period)
        }
        async fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError> {
            if journal.status != JournalStatus::Posted { return Err(RepositoryError::new("invalid_status", "only posted journals can be persisted here")); }
            self.journal = journal.clone(); Ok(())
        }
        async fn commit(self: Box<Self>) -> Result<(), RepositoryError> {
            *self.store.lock().expect("memory store mutex poisoned") = self.journal.clone();
            *self.idempotency_store.lock().expect("memory idempotency mutex poisoned") = self.idempotency.clone(); Ok(())
        }
        async fn rollback(self: Box<Self>) -> Result<(), RepositoryError> { Ok(()) }
    }

    #[async_trait::async_trait]
    impl AccountingUnitOfWork for MemoryUnitOfWork {
        async fn begin_transaction(&self, _context: &AuthenticatedContext) -> Result<Box<dyn JournalPostingTransaction>, RepositoryError> {
            let journal = self.journal.lock().expect("memory store mutex poisoned").clone();
            let idempotency = self.idempotency.lock().expect("memory idempotency mutex poisoned").clone();
            Ok(Box::new(MemoryTransaction { journal, store: Arc::clone(&self.journal), idempotency, idempotency_store: Arc::clone(&self.idempotency), chart: self.chart.clone(), period: self.period }))
        }
    }

    fn fixture_chart() -> ChartOfAccounts {
        ChartOfAccounts::new(vec![
            Account { code: "1".into(), title: "Assets".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: false, active: true },
            Account { code: "11".into(), title: "Bank".into(), level: AccountLevel::General, parent_code: Some("1".into()), group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: false, active: true },
            Account { code: "4".into(), title: "Revenue".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Revenue, normal_side: AccountNormalSide::Credit, requires_party: false, active: true },
        ]).unwrap()
    }
    fn fixture_journal() -> JournalEntry {
        let amount = Money::new(1_000, Currency::Irr, 0).unwrap();
        let zero = Money::zero(Currency::Irr);
        JournalEntry {
            id: "journal-1".into(), document_number: "DOC-1".into(),
            date: JalaliDate::new(1404, 9, 10).unwrap(),
            description: "isolated unit-test fixture".into(), status: JournalStatus::Draft,
            lines: vec![
                JournalLine { account_code: "11".into(), description: String::new(), debit: amount, credit: zero, party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "4".into(), description: String::new(), debit: zero, credit: amount, party_id: None, cost_center_id: None, project_id: None },
            ],
        }
    }
    fn memory_uow(journal: JournalEntry) -> MemoryUnitOfWork {
        MemoryUnitOfWork { journal: Arc::new(Mutex::new(journal)), idempotency: Arc::new(Mutex::new(HashMap::new())), chart: fixture_chart(), period: FiscalPeriod::new(1404, None) }
    }
    fn context() -> AuthenticatedContext { AuthenticatedContext::new("tenant-test", "actor-test").unwrap() }
    fn command(uow: MemoryUnitOfWork, auth: impl JournalPostingAuthorizer) -> JournalCommands<MemoryUnitOfWork, impl JournalPostingAuthorizer> {
        JournalCommands::new(uow, auth, PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true })
    }

    #[tokio::test]
    async fn posts_valid_draft_and_returns_application_dto() {
        let uow = memory_uow(fixture_journal()); let command = command(uow.clone(), AllowPosting);
        let result = command.post_draft(&context(), "journal-1", "test-key-1").await.unwrap();
        assert_eq!(result.status, "posted"); assert_eq!(result.line_count, 2);
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Posted);
        let replay = command.post_draft(&context(), "journal-1", "test-key-1").await.unwrap();
        assert_eq!(replay, result, "same key and request replays the original response");
        assert!(matches!(command.post_draft(&context(), "journal-other", "test-key-1").await, Err(ApplicationError::IdempotencyKeyConflict)));
    }
    #[tokio::test]
    async fn invalid_journal_rolls_back_without_mutating_draft() {
        let mut journal = fixture_journal(); journal.lines[1].credit = Money::new(900, Currency::Irr, 0).unwrap();
        let uow = memory_uow(journal); let command = command(uow.clone(), AllowPosting);
        let result = command.post_draft(&context(), "journal-1", "test-key-1").await;
        assert!(matches!(result, Err(ApplicationError::PostingValidation(errors)) if errors.iter().any(|e| matches!(e, ValidationError::Unbalanced { .. }))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }
    #[tokio::test]
    async fn authorization_failure_does_not_open_or_change_journal() {
        let uow = memory_uow(fixture_journal()); let command = command(uow.clone(), DenyPosting);
        assert!(matches!(command.post_draft(&context(), "journal-1", "test-key-1").await, Err(ApplicationError::Authorization(_))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }
    #[tokio::test]
    async fn locked_fiscal_period_rejects_posting_and_rolls_back() {
        let uow = MemoryUnitOfWork { journal: Arc::new(Mutex::new(fixture_journal())), idempotency: Arc::new(Mutex::new(HashMap::new())), chart: fixture_chart(), period: FiscalPeriod::new(1404, Some(JalaliDate::new(1404, 9, 10).unwrap())) };
        let command = command(uow.clone(), AllowPosting);
        let result = command.post_draft(&context(), "journal-1", "test-key-1").await;
        assert!(matches!(result, Err(ApplicationError::PostingValidation(errors)) if errors.iter().any(|e| matches!(e, ValidationError::LockedPeriod))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }
    #[tokio::test]
    async fn already_posted_journal_cannot_be_posted_twice() {
        let mut journal = fixture_journal(); journal.status = JournalStatus::Posted;
        let command = command(memory_uow(journal), AllowPosting);
        assert!(matches!(command.post_draft(&context(), "journal-1", "test-key-1").await, Err(ApplicationError::JournalAlreadyPosted { .. })));
    }
}
