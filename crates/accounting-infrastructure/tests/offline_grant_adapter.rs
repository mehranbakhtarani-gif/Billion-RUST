use accounting_application::{
    context::AuthenticatedContext,
    offline_authorization::{OfflineAuthorizationVerifier, OfflineGrantBinding, TrustedOfflineTime},
    offline_grants::{OfflineGrantCommands, OfflineGrantService},
};
use accounting_infrastructure::{
    Ed25519OfflineGrantIssuer, Ed25519OfflineGrantSignerAdapter,
    Ed25519OfflineGrantVerifier, PgOfflineGrantRepository,
};
use ed25519_dalek::SigningKey;
use sqlx::postgres::PgPoolOptions;

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const ACTOR_ID: &str = "00000000-0000-0000-0000-0000000000d4";
const DEVICE_ID: &str = "00000000-0000-0000-0000-0000000000d9";

#[tokio::test]
#[ignore = "requires disposable PostgreSQL fixtures from tenant_rls.sql and runtime role"]
async fn derives_and_audits_device_bound_offline_grant_from_current_permissions() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must use the restricted API runtime role");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect using restricted API runtime role");
    let context = AuthenticatedContext::new(TENANT_ID, ACTOR_ID).unwrap();
    let repository = PgOfflineGrantRepository::new(pool.clone());
    let signing = SigningKey::from_bytes(&[19u8; 32]);
    let issuer = Ed25519OfflineGrantIssuer::new("ci-offline-key", signing, 86_400).unwrap();
    let verifying_key = issuer.verifying_key();
    let signer = Ed25519OfflineGrantSignerAdapter::new(issuer);
    let commands = OfflineGrantCommands::new(repository, signer);

    let grant = commands.issue(&context, DEVICE_ID, 3_600).await.unwrap();
    assert_eq!(grant.tenant_id, TENANT_ID);
    assert_eq!(grant.actor_id, ACTOR_ID);
    assert_eq!(grant.device_id, DEVICE_ID);
    assert!(grant.permissions.contains("journal.local_commit"));
    assert!(grant.permissions.contains("sync.push"));
    assert!(grant.permissions.contains("sync.pull"));
    assert!(grant.allowed_commands.contains("journal.local_commit.v1"));
    assert!(grant.data_scope.contains("journal"));

    let verifier = Ed25519OfflineGrantVerifier::new(
        [("ci-offline-key".to_owned(), verifying_key)].into_iter().collect()
    );
    let binding = OfflineGrantBinding {
        tenant_id: TENANT_ID.into(),
        actor_id: ACTOR_ID.into(),
        device_id: DEVICE_ID.into(),
    };
    let verified = verifier.verify(
        &grant,
        &binding,
        TrustedOfflineTime { unix_seconds: grant.issued_at_unix + 1 },
    ).await.unwrap();
    assert!(verified.permits("journal.local_commit", "journal.local_commit.v1"));
    assert!(verified.permits("sync.push", "sync.push.v1"));
    assert!(verified.permits("sync.pull", "sync.pull.v1"));
    assert!(verified.permits_data_scope("journal"));

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(TENANT_ID)
        .execute(&mut *tx)
        .await
        .unwrap();
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id=$1 AND action_key='offline.grant.issued'
           AND correlation_id=$2 AND aggregate_id=$3"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(&grant.grant_id).unwrap())
    .bind(uuid::Uuid::parse_str(DEVICE_ID).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);
    tx.commit().await.unwrap();
    pool.close().await;
}
