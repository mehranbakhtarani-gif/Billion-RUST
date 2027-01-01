use accounting_application::{
    commands::JournalCommands,
    context::AuthenticatedContext,
    ports::{AccountingReadRepository, TenantIdentityRepository},
};
use accounting_domain::{date::JalaliDate, validation::PostingPolicy};
use accounting_infrastructure::PgAccountingStore;
use sqlx::{postgres::PgPoolOptions, Row};
use uuid::Uuid;

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const OTHER_TENANT_ID: &str = "00000000-0000-0000-0000-0000000000b2";
const ACTOR_ID: &str = "00000000-0000-0000-0000-0000000000d4";
const VALID_DRAFT_ID: &str = "00000000-0000-0000-0000-0000000000f7";
const INVALID_DRAFT_ID: &str = "00000000-0000-0000-0000-0000000000f8";

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL database after tenant_rls.sql fixtures"]
async fn postgres_adapter_reads_posts_and_rolls_back_invalid_journals() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to the disposable PostgreSQL test database");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect to PostgreSQL test database");
    let store = PgAccountingStore::new(pool.clone());
    let context = AuthenticatedContext::new(TENANT_ID, ACTOR_ID).unwrap();

    let resolved = store
        .resolve_active_membership("https://ci.invalid", "rls-test-user", TENANT_ID)
        .await
        .unwrap()
        .expect("verified identity must resolve its active tenant membership");
    assert_eq!(resolved, context);
    assert!(store.has_permission(&resolved, "ledger.trial_balance.read").await.unwrap());
    assert!(store.has_permission(&resolved, "journal.post").await.unwrap());
    assert!(!store.has_permission(&resolved, "tenant.roles.manage").await.unwrap());
    assert!(store
        .resolve_active_membership("https://ci.invalid", "rls-test-user", OTHER_TENANT_ID)
        .await
        .unwrap()
        .is_none(), "membership in tenant A must not imply membership in tenant B");

    // PostgreSQL NUMERIC(39,0) must round-trip both signed i128 boundaries
    // without float conversion or loss of decimal precision.
    for value in [i128::MIN, -1, 0, 1, i128::MAX] {
        let text = value.to_string();
        let round_trip: String = sqlx::query_scalar(
            "SELECT CAST($1::text AS NUMERIC(39, 0))::text",
        )
        .bind(&text)
        .fetch_one(&pool)
        .await
        .expect("NUMERIC(39,0) accepts the i128 boundary value");
        assert_eq!(round_trip, text);
    }

    let chart = store.load_chart_of_accounts(&context).await.unwrap();
    assert!(chart.get("1").is_some());
    assert!(chart.get("4").is_some());

    // A transaction-local tenant setting must not leak when the sole pooled
    // connection is returned and checked out again.
    let leaked_scope: Option<String> = sqlx::query_scalar(
        "SELECT current_setting('app.tenant_id', TRUE)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        leaked_scope.as_deref().unwrap_or_default().is_empty(),
        "tenant context must reset after transaction completion"
    );
    let unscoped_account_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accounts")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unscoped_account_count, 0, "unscoped runtime queries must see no tenant accounts");

    let other_context = AuthenticatedContext::new(OTHER_TENANT_ID, ACTOR_ID).unwrap();
    let other_chart = store.load_chart_of_accounts(&other_context).await.unwrap();
    assert!(other_chart.get("1").is_none(), "tenant B must not see tenant A's account chart");
    assert!(other_chart.get("4").is_none());

    let chart_again = store.load_chart_of_accounts(&context).await.unwrap();
    assert!(chart_again.get("1").is_some(), "tenant A context must be re-established on pool reuse");
    assert!(chart_again.get("4").is_some());

    let through = JalaliDate::new(1404, 12, 29).unwrap();
    let before = store
        .load_ledger_records(&context, through, false)
        .await
        .unwrap();
    assert_eq!(before.len(), 1, "only the pre-existing posted fixture is visible");

    let commands = JournalCommands::new(store.clone(), store.clone(), PostingPolicy::default());
    let (first, second) = tokio::join!(
        commands.post_draft(&context, VALID_DRAFT_ID, "integration-key-valid"),
        commands.post_draft(&context, VALID_DRAFT_ID, "integration-key-valid"),
    );
    let posted = first.unwrap();
    let concurrent_replay = second.unwrap();
    assert_eq!(posted.status, "posted");
    assert_eq!(posted.line_count, 2);
    assert_eq!(concurrent_replay, posted, "concurrent same-key request must replay the exact original result");
    let replayed = commands.post_draft(&context, VALID_DRAFT_ID, "integration-key-valid").await.unwrap();
    assert_eq!(replayed, posted, "sequential retry must replay the exact original result");
    assert!(matches!(commands.post_draft(&context, INVALID_DRAFT_ID, "integration-key-valid").await, Err(accounting_application::queries::ApplicationError::IdempotencyKeyConflict)), "same key with a different journal must conflict");

    let after = store
        .load_ledger_records(&context, through, false)
        .await
        .unwrap();
    assert_eq!(after.len(), 2);
    assert!(after.iter().any(|record| record.journal.id == VALID_DRAFT_ID));

    let invalid = commands.post_draft(&context, INVALID_DRAFT_ID, "integration-key-invalid").await;
    assert!(invalid.is_err(), "unbalanced journal must not be posted");
    let invalid_id = Uuid::parse_str(INVALID_DRAFT_ID).unwrap();
    let mut verification_tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(TENANT_ID)
        .execute(&mut *verification_tx)
        .await
        .unwrap();
    let status: String = sqlx::query(
        "SELECT status FROM journal_entries WHERE tenant_id = $1 AND id = $2",
    )
    .bind(Uuid::parse_str(TENANT_ID).unwrap())
    .bind(invalid_id)
    .fetch_one(&mut *verification_tx)
    .await
    .unwrap()
    .try_get("status")
    .unwrap();
    assert_eq!(status, "draft", "failed posting must roll back all writes");

    let audit_count: i64 = sqlx::query(
        "SELECT count(*) AS count FROM audit_events WHERE tenant_id = $1 AND aggregate_id = $2 AND action_key = 'journal.posted'",
    )
    .bind(Uuid::parse_str(TENANT_ID).unwrap())
    .bind(Uuid::parse_str(VALID_DRAFT_ID).unwrap())
    .fetch_one(&mut *verification_tx)
    .await
    .unwrap()
    .try_get("count")
    .unwrap();
    assert_eq!(audit_count, 1, "successful posting writes one audit event");
    verification_tx.commit().await.unwrap();

    pool.close().await;
}
