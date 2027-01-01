use accounting_application::{
    sync_validation::{PendingSyncOperation, SyncTerminalDecision, SyncValidationRepository},
};
use accounting_domain::{
    Currency, FiscalPeriod, JournalEntry, JournalLine, JournalStatus, JalaliDate, Money,
};
use accounting_infrastructure::PgSyncValidationRepository;
use sqlx::{postgres::PgPoolOptions, Row};

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const ACTOR_ID: &str = "00000000-0000-0000-0000-0000000000d4";
const DEVICE_ID: &str = "00000000-0000-0000-0000-0000000000d9";
const OPERATION_ID: &str = "00000000-0000-0000-0000-0000000000c1";
const JOURNAL_ID: &str = "00000000-0000-0000-0000-0000000000c2";

#[tokio::test]
#[ignore = "requires disposable PostgreSQL fixtures from tenant_rls.sql and validator role"]
async fn validation_repository_claims_rechecks_and_atomically_accepts_a_central_draft() {
    let database_url = std::env::var("VALIDATOR_DATABASE_URL")
        .expect("VALIDATOR_DATABASE_URL must use the isolated sync validator role");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect using isolated validator role");
    let repository = PgSyncValidationRepository::new(pool.clone());

    let claimed = repository.claim_pending(TENANT_ID, "ci-sync-worker", 10, 60).await.unwrap();
    assert_eq!(claimed.len(), 1);
    let operation = &claimed[0];
    assert_eq!(operation.operation_id, OPERATION_ID);
    assert_eq!(operation.tenant_id, TENANT_ID);
    assert_eq!(operation.device_id, DEVICE_ID);
    assert_eq!(operation.aggregate_id, JOURNAL_ID);

    let authoritative = repository.load_authoritative_context(operation, 1404).await.unwrap();
    assert!(authoritative.chart.get("1").is_some());
    assert!(authoritative.chart.get("4").is_some());
    assert_eq!(authoritative.fiscal_period, FiscalPeriod::new(1404, None));
    assert!(authoritative.posting_policy.require_party_dimensions);

    let journal = JournalEntry {
        id: JOURNAL_ID.into(),
        document_number: "CI-OFFLINE-SYNC-1".into(),
        date: JalaliDate::new(1404, 9, 20).unwrap(),
        description: "CI offline draft".into(),
        status: JournalStatus::Draft,
        lines: vec![
            JournalLine {
                account_code: "1".into(),
                description: "debit".into(),
                debit: Money::new(100, Currency::Irr, 0).unwrap(),
                credit: Money::zero(Currency::Irr),
                party_id: None,
                cost_center_id: None,
                project_id: None,
            },
            JournalLine {
                account_code: "4".into(),
                description: "credit".into(),
                debit: Money::zero(Currency::Irr),
                credit: Money::new(100, Currency::Irr, 0).unwrap(),
                party_id: None,
                cost_center_id: None,
                project_id: None,
            },
        ],
    };

    let result = repository.finalize_operation(
        "ci-sync-worker",
        operation,
        SyncTerminalDecision::AcceptedJournalDraft(journal),
    ).await.unwrap();
    assert!(matches!(result, SyncTerminalDecision::AcceptedJournalDraft(_)));

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(TENANT_ID)
        .execute(&mut *tx)
        .await
        .unwrap();
    let header = sqlx::query(
        "SELECT status, version FROM journal_entries WHERE tenant_id=$1 AND id=$2"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(JOURNAL_ID).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let status: String = header.try_get("status").unwrap();
    let version: i64 = header.try_get("version").unwrap();
    assert_eq!(status, "draft", "sync acceptance must never post a journal");
    assert_eq!(version, 1);

    let decision = sqlx::query(
        "SELECT disposition, accepted_sequence FROM sync_operation_decisions
         WHERE tenant_id=$1 AND operation_id=$2"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(OPERATION_ID).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let disposition: String = decision.try_get("disposition").unwrap();
    let accepted_sequence: Option<i64> = decision.try_get("accepted_sequence").unwrap();
    assert_eq!(disposition, "accepted");
    assert!(accepted_sequence.is_some());

    let job_state: String = sqlx::query_scalar(
        "SELECT state FROM sync_validation_jobs WHERE tenant_id=$1 AND operation_id=$2"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(OPERATION_ID).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(job_state, "completed");

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id=$1
         AND aggregate_id=$2 AND action_key='sync.operation_accepted'"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(OPERATION_ID).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);
    tx.commit().await.unwrap();
    pool.close().await;
}
