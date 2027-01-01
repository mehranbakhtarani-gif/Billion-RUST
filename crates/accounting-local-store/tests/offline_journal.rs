use std::collections::BTreeSet;

use accounting_application::{
    AuthenticatedContext, LocalAccountingStore, LocalCommitState, LocalJournalCommitError, LocalJournalCommitRequest,
    LocalJournalCommands, VerifiedOfflineAuthorization,
};
use accounting_domain::{
    Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts, Currency,
    FiscalPeriod, JalaliDate, JournalEntry, JournalLine, JournalStatus, Money, PostingPolicy,
};
use accounting_local_store::{
    cipher::LocalPayloadCipher,
    device_identity::DeviceSigningIdentity,
    key_wrap::WorkspaceDek,
    SqliteLocalStore,
};

fn chart() -> ChartOfAccounts {
    ChartOfAccounts::new(vec![
        Account {
            code: "1".into(), title: "Assets".into(), level: AccountLevel::Group,
            parent_code: None, group: AccountGroup::Asset,
            normal_side: AccountNormalSide::Debit, requires_party: false, active: true,
        },
        Account {
            code: "11".into(), title: "Receivables".into(), level: AccountLevel::General,
            parent_code: Some("1".into()), group: AccountGroup::Asset,
            normal_side: AccountNormalSide::Debit, requires_party: true, active: true,
        },
        Account {
            code: "2".into(), title: "Revenue".into(), level: AccountLevel::Group,
            parent_code: None, group: AccountGroup::Revenue,
            normal_side: AccountNormalSide::Credit, requires_party: false, active: true,
        },
    ]).unwrap()
}

fn journal(balanced: bool) -> JournalEntry {
    let amount = Money::parse("1000", Currency::Irr, 0).unwrap();
    let credit = Money::parse(if balanced { "1000" } else { "900" }, Currency::Irr, 0).unwrap();
    JournalEntry {
        id: "00000000-0000-0000-0000-000000000003".into(),
        document_number: "LOCAL-1".into(),
        date: JalaliDate::new(1404, 1, 1).unwrap(),
        description: "offline journal".into(),
        status: JournalStatus::Draft,
        lines: vec![
            JournalLine {
                account_code: "11".into(), description: "receivable".into(),
                debit: amount, credit: Money::zero(Currency::Irr),
                party_id: Some("party-1".into()), cost_center_id: None, project_id: None,
            },
            JournalLine {
                account_code: "2".into(), description: "revenue".into(),
                debit: Money::zero(Currency::Irr), credit,
                party_id: None, cost_center_id: None, project_id: None,
            },
        ],
    }
}

fn authorization() -> VerifiedOfflineAuthorization {
    VerifiedOfflineAuthorization {
        grant_id: "grant-1".into(),
        tenant_id: "00000000-0000-0000-0000-000000000001".into(),
        actor_id: "00000000-0000-0000-0000-000000000002".into(),
        device_id: "00000000-0000-0000-0000-000000000004".into(),
        expires_at_unix: 10_000,
        permissions: ["journal.local_commit".to_owned()].into_iter().collect::<BTreeSet<_>>(),
        allowed_commands: ["journal.local_commit.v1".to_owned()].into_iter().collect(),
        data_scope: ["journal".to_owned()].into_iter().collect(),
    }
}

fn request(entry: JournalEntry) -> LocalJournalCommitRequest {
    LocalJournalCommitRequest {
        operation_id: "00000000-0000-0000-0000-000000000005".into(),
        device_id: "00000000-0000-0000-0000-000000000004".into(),
        aggregate_revision: 1,
        created_at_unix_ms: 1_735_000_000_000,
        dependencies: vec![],
        journal: entry,
        chart: chart(),
        fiscal_period: FiscalPeriod::new(1404, None),
        posting_policy: PostingPolicy { require_party_dimensions: true, drafts_may_be_posted: true },
    }
}

#[tokio::test]
async fn local_journal_commit_validates_encrypts_signs_and_atomically_queues_outbox() {
    let store = SqliteLocalStore::connect("sqlite::memory:").await.unwrap();
    let dek = WorkspaceDek::from_bytes([21; 32]);
    let cipher = LocalPayloadCipher::new(*dek.expose_for_cipher());
    let identity = DeviceSigningIdentity::generate();
    let public_key = identity.public_key_bytes();
    let commands = LocalJournalCommands::new(store.clone(), cipher, identity);
    let context = AuthenticatedContext::new(
        "00000000-0000-0000-0000-000000000001",
        "00000000-0000-0000-0000-000000000002",
    ).unwrap();

    let result = commands.commit_local(&context, &authorization(), 1_800, request(journal(true))).await.unwrap();
    assert_eq!(result.device_sequence, 1);
    assert_eq!(result.state, LocalCommitState::CommittedPendingSync);

    let pending = store.pending_outbox(10).await.unwrap();
    assert_eq!(pending.len(), 1);
    DeviceSigningIdentity::verify_operation(&public_key, &pending[0].envelope).unwrap();
    let latest = store.load_latest_aggregate(
        context.tenant_id(), "journal", "00000000-0000-0000-0000-000000000003",
    ).await.unwrap().unwrap();
    assert_eq!(latest.state, LocalCommitState::CommittedPendingSync);
    assert_eq!(store.list_latest_aggregates(context.tenant_id(), "journal", 10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn invalid_offline_journal_is_not_written_to_local_store_or_outbox() {
    let store = SqliteLocalStore::connect("sqlite::memory:").await.unwrap();
    let dek = WorkspaceDek::from_bytes([22; 32]);
    let cipher = LocalPayloadCipher::new(*dek.expose_for_cipher());
    let identity = DeviceSigningIdentity::generate();
    let commands = LocalJournalCommands::new(store.clone(), cipher, identity);
    let context = AuthenticatedContext::new(
        "00000000-0000-0000-0000-000000000001",
        "00000000-0000-0000-0000-000000000002",
    ).unwrap();

    let error = commands.commit_local(&context, &authorization(), 1_800, request(journal(false))).await.unwrap_err();
    assert!(matches!(error, LocalJournalCommitError::DomainValidation(_)));
    assert!(store.pending_outbox(10).await.unwrap().is_empty());
    assert!(store.load_latest_aggregate(
        context.tenant_id(), "journal", "00000000-0000-0000-0000-000000000003",
    ).await.unwrap().is_none());
}
