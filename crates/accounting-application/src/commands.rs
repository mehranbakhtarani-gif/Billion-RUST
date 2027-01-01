use accounting_domain::{
    validate_for_posting,
    date::FiscalPeriod,
    journal::JournalStatus,
    validation::PostingPolicy,
};
use crate::{
    dto::JournalPostingResultDto,
    ports::{AccountingUnitOfWork, JournalPostingAuthorizer},
    queries::ApplicationError,
};

/// Commands that change journal state. Posting is deliberately separate from
/// draft creation/editing and requires an explicit authorization adapter.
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

    /// Validate and post an existing draft journal in one atomic unit of work.
    /// The transaction adapter must lock and reload authoritative state.
    pub async fn post_draft(
        &self,
        actor_id: &str,
        journal_id: &str,
    ) -> Result<JournalPostingResultDto, ApplicationError> {
        if actor_id.trim().is_empty() {
            return Err(ApplicationError::InvalidCommand { field: "actor_id" });
        }
        if journal_id.trim().is_empty() {
            return Err(ApplicationError::InvalidCommand { field: "journal_id" });
        }

        self.authorizer.authorize_posting(actor_id, journal_id).await
            .map_err(ApplicationError::Authorization)?;

        let mut tx = self.unit_of_work.begin_transaction().await?;
        let outcome = async {
            let mut journal = tx.load_journal_for_update(journal_id).await?
                .ok_or_else(|| ApplicationError::JournalNotFound { journal_id: journal_id.to_owned() })?;

            if journal.status == JournalStatus::Posted {
                return Err(ApplicationError::JournalAlreadyPosted { journal_id: journal_id.to_owned() });
            }

            let chart = tx.load_chart_of_accounts().await?;
            let period: FiscalPeriod = tx.load_fiscal_period(journal.date.year).await?;
            let errors = validate_for_posting(&journal, &chart, &period, self.posting_policy);
            if !errors.is_empty() {
                return Err(ApplicationError::PostingValidation(errors));
            }

            journal.status = JournalStatus::Posted;
            tx.save_posted_journal(&journal).await?;

            Ok(JournalPostingResultDto {
                journal_id: journal.id,
                document_number: journal.document_number,
                date: journal.date.format(),
                status: "posted".to_owned(),
                line_count: journal.lines.len(),
            })
        }.await;

        match outcome {
            Ok(result) => {
                tx.commit().await?;
                Ok(result)
            }
            Err(error) => {
                tx.rollback().await?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use accounting_domain::{
        account::{Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts},
        date::JalaliDate,
        journal::{JournalEntry, JournalLine},
        money::{Currency, Money},
        validation::ValidationError,
    };
    use crate::ports::{
        AccountingUnitOfWork, AuthorizationError, JournalPostingAuthorizer,
        JournalPostingTransaction, RepositoryError,
    };

    struct AllowPosting;
    #[async_trait::async_trait]
    impl JournalPostingAuthorizer for AllowPosting {
        async fn authorize_posting(&self, _actor_id: &str, _journal_id: &str) -> Result<(), AuthorizationError> {
            Ok(())
        }
    }

    struct DenyPosting;
    #[async_trait::async_trait]
    impl JournalPostingAuthorizer for DenyPosting {
        async fn authorize_posting(&self, _actor_id: &str, _journal_id: &str) -> Result<(), AuthorizationError> {
            Err(AuthorizationError::new("forbidden", "posting is not permitted"))
        }
    }

    struct MemoryUnitOfWork {
        journal: Arc<Mutex<JournalEntry>>,
        chart: ChartOfAccounts,
        period: FiscalPeriod,
    }

    struct MemoryTransaction {
        journal: JournalEntry,
        store: Arc<Mutex<JournalEntry>>,
        chart: ChartOfAccounts,
        period: FiscalPeriod,
        finished: bool,
    }

    #[async_trait::async_trait]
    impl JournalPostingTransaction for MemoryTransaction {
        async fn load_journal_for_update(&mut self, id: &str) -> Result<Option<JournalEntry>, RepositoryError> {
            Ok((self.journal.id == id).then(|| self.journal.clone()))
        }
        async fn load_chart_of_accounts(&mut self) -> Result<ChartOfAccounts, RepositoryError> {
            Ok(self.chart.clone())
        }
        async fn load_fiscal_period(&mut self, year: u16) -> Result<FiscalPeriod, RepositoryError> {
            if self.period.year != year {
                return Err(RepositoryError::new("period_not_found", "fiscal period not found"));
            }
            Ok(self.period)
        }
        async fn save_posted_journal(&mut self, journal: &JournalEntry) -> Result<(), RepositoryError> {
            if journal.status != JournalStatus::Posted {
                return Err(RepositoryError::new("invalid_status", "only posted journals can be persisted here"));
            }
            self.journal = journal.clone();
            Ok(())
        }
        async fn commit(mut self: Box<Self>) -> Result<(), RepositoryError> {
            *self.store.lock().expect("memory store mutex poisoned") = self.journal.clone();
            self.finished = true;
            Ok(())
        }
        async fn rollback(mut self: Box<Self>) -> Result<(), RepositoryError> {
            self.finished = true;
            Ok(())
        }
    }

    #[async_trait::async_trait]
    impl AccountingUnitOfWork for MemoryUnitOfWork {
        async fn begin_transaction(&self) -> Result<Box<dyn JournalPostingTransaction>, RepositoryError> {
            let journal = self.journal.lock().expect("memory store mutex poisoned").clone();
            Ok(Box::new(MemoryTransaction {
                journal, store: Arc::clone(&self.journal), chart: self.chart.clone(),
                period: self.period, finished: false,
            }))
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
            id: "journal-1".into(),
            document_number: "DOC-1".into(),
            date: JalaliDate::new(1404, 9, 10).unwrap(),
            description: "isolated unit-test fixture".into(),
            status: JournalStatus::Draft,
            lines: vec![
                JournalLine { account_code: "11".into(), description: String::new(), debit: amount, credit: zero, party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "4".into(), description: String::new(), debit: zero, credit: amount, party_id: None, cost_center_id: None, project_id: None },
            ],
        }
    }

    fn memory_uow(journal: JournalEntry) -> MemoryUnitOfWork {
        MemoryUnitOfWork {
            journal: Arc::new(Mutex::new(journal)),
            chart: fixture_chart(),
            period: FiscalPeriod::new(1404, None),
        }
    }

    #[tokio::test]
    async fn posts_valid_draft_and_returns_application_dto() {
        let uow = memory_uow(fixture_journal());
        let command = JournalCommands::new(
            &uow, AllowPosting,
            PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true },
        );
        let result = command.post_draft("actor-1", "journal-1").await.unwrap();
        assert_eq!(result.status, "posted");
        assert_eq!(result.line_count, 2);
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Posted);
    }

    #[tokio::test]
    async fn invalid_journal_rolls_back_without_mutating_draft() {
        let mut journal = fixture_journal();
        journal.lines[1].credit = Money::new(900, Currency::Irr, 0).unwrap();
        let uow = memory_uow(journal);
        let command = JournalCommands::new(
            &uow, AllowPosting,
            PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true },
        );
        let result = command.post_draft("actor-1", "journal-1").await;
        assert!(matches!(result, Err(ApplicationError::PostingValidation(errors)) if errors.iter().any(|e| matches!(e, ValidationError::Unbalanced { .. }))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }

    #[tokio::test]
    async fn authorization_failure_does_not_open_or_change_journal() {
        let uow = memory_uow(fixture_journal());
        let command = JournalCommands::new(
            &uow, DenyPosting,
            PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true },
        );
        assert!(matches!(command.post_draft("actor-1", "journal-1").await, Err(ApplicationError::Authorization(_))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }

    #[tokio::test]
    async fn locked_fiscal_period_rejects_posting_and_rolls_back() {
        let uow = MemoryUnitOfWork {
            journal: Arc::new(Mutex::new(fixture_journal())),
            chart: fixture_chart(),
            period: FiscalPeriod::new(1404, Some(JalaliDate::new(1404, 9, 10).unwrap())),
        };
        let command = JournalCommands::new(
            &uow, AllowPosting,
            PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true },
        );
        let result = command.post_draft("actor-1", "journal-1").await;
        assert!(matches!(result, Err(ApplicationError::PostingValidation(errors)) if errors.iter().any(|e| matches!(e, ValidationError::LockedPeriod))));
        assert_eq!(uow.journal.lock().unwrap().status, JournalStatus::Draft);
    }

    #[tokio::test]
    async fn already_posted_journal_cannot_be_posted_twice() {
        let mut journal = fixture_journal();
        journal.status = JournalStatus::Posted;
        let uow = memory_uow(journal);
        let command = JournalCommands::new(
            &uow, AllowPosting,
            PostingPolicy { require_party_dimensions: false, drafts_may_be_posted: true },
        );
        assert!(matches!(command.post_draft("actor-1", "journal-1").await, Err(ApplicationError::JournalAlreadyPosted { .. })));
    }
}
