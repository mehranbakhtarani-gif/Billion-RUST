use accounting_application::{
    offline::LocalOperationEnvelope,
    ports::RepositoryError,
    sync_validation::{
        PendingSyncOperation, SyncTerminalDecision, SyncValidationContext,
        SyncValidationRepository, SyncValidationService,
    },
};
use accounting_infrastructure::{
    KmsBackedTenantPayloadDecryptor, KmsKeyUnwrapper, PgSyncValidationRepository,
    PgTenantDataKeyUnwrapper, PgSyncValidationTenantScheduler, TenantKeyUnwrapError,
};
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use async_trait::async_trait;
use sqlx::{postgres::PgPoolOptions, Row};
use zeroize::Zeroizing;

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const DEVICE_ID: &str = "00000000-0000-0000-0000-0000000000d9";
const OPERATION_ID: &str = "00000000-0000-0000-0000-0000000000c1";
const JOURNAL_ID: &str = "00000000-0000-0000-0000-0000000000c2";
const RETRY_OPERATION_ID: &str = "00000000-0000-0000-0000-0000000000c3";
const DEPENDENT_OPERATION_ID: &str = "00000000-0000-0000-0000-0000000000c6";

struct TestKms;
#[async_trait]
impl KmsKeyUnwrapper for TestKms {
    async fn unwrap_wrapped_key(
        &self,
        tenant_id: &str,
        key_id: &str,
        kms_key_reference: &str,
        wrapped_data_key: &[u8],
    ) -> Result<Zeroizing<[u8; 32]>, TenantKeyUnwrapError> {
        if tenant_id == TENANT_ID && key_id == "ci-test-key"
            && kms_key_reference == "ci-fake-kms-key" && wrapped_data_key.len() == 48 {
            Ok(Zeroizing::new([7u8; 32]))
        } else {
            Err(TenantKeyUnwrapError::KeyNotFound)
        }
    }
}

fn encrypted_journal_snapshot(
    operation_id: &str,
    key_id: &str,
    journal_id: &str,
    document_number: &str,
) -> Vec<u8> {
    let plaintext = serde_json::to_vec(&serde_json::json!({
        "id": journal_id,
        "document_number": document_number,
        "date": "1404/09/20",
        "description": "CI offline draft",
        "status": "draft",
        "lines": [
            {
                "account_code": "1", "description": "debit",
                "debit_units": "100", "debit_currency": "IRR", "debit_scale": 0,
                "credit_units": "0", "credit_currency": "IRR", "credit_scale": 0,
                "party_id": null, "cost_center_id": null, "project_id": null
            },
            {
                "account_code": "4", "description": "credit",
                "debit_units": "0", "debit_currency": "IRR", "debit_scale": 0,
                "credit_units": "100", "credit_currency": "IRR", "credit_scale": 0,
                "party_id": null, "cost_center_id": null, "project_id": null
            }
        ]
    })).unwrap();

    let cipher = Aes256Gcm::new_from_slice(&[7u8; 32]).unwrap();
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&uuid::Uuid::parse_str(operation_id).unwrap().as_bytes()[..12]);
    let mut aad = Vec::new();
    aad.extend_from_slice(TENANT_ID.as_bytes());
    aad.push(0);
    aad.extend_from_slice(DEVICE_ID.as_bytes());
    aad.push(0);
    aad.extend_from_slice(operation_id.as_bytes());
    let encrypted = cipher.encrypt(
        Nonce::from_slice(&nonce),
        Payload { msg: &plaintext, aad: &aad },
    ).unwrap();

    let key_id = key_id.as_bytes();
    let mut envelope = vec![2u8];
    envelope.extend_from_slice(&(key_id.len() as u16).to_be_bytes());
    envelope.extend_from_slice(key_id);
    envelope.extend_from_slice(&nonce);
    envelope.extend_from_slice(&encrypted);
    envelope
}

#[derive(Clone)]
struct PayloadInjectingRepository {
    inner: PgSyncValidationRepository,
    ciphertext: Vec<u8>,
}

#[async_trait]
impl SyncValidationRepository for PayloadInjectingRepository {
    async fn claim_pending(
        &self,
        tenant_id: &str,
        worker_id: &str,
        limit: usize,
        lease_seconds: u32,
    ) -> Result<Vec<PendingSyncOperation>, RepositoryError> {
        let mut operations = self.inner.claim_pending(tenant_id, worker_id, limit, lease_seconds).await?;
        for operation in &mut operations {
            operation.payload_hash = LocalOperationEnvelope::hash_payload(&self.ciphertext);
            operation.encrypted_payload = self.ciphertext.clone();
        }
        Ok(operations)
    }

    async fn load_authoritative_context(
        &self,
        operation: &PendingSyncOperation,
        fiscal_year: u16,
    ) -> Result<SyncValidationContext, RepositoryError> {
        self.inner.load_authoritative_context(operation, fiscal_year).await
    }

    async fn defer_retry(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        error_code: &str,
    ) -> Result<(), RepositoryError> {
        self.inner.defer_retry(worker_id, operation, error_code).await
    }

    async fn finalize_operation(
        &self,
        worker_id: &str,
        operation: &PendingSyncOperation,
        decision: SyncTerminalDecision,
    ) -> Result<SyncTerminalDecision, RepositoryError> {
        self.inner.finalize_operation(worker_id, operation, decision).await
    }
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL fixtures from tenant_rls.sql and validator role"]
async fn validation_pipeline_decrypts_revalidates_and_atomically_accepts_a_central_draft() {
    let database_url = std::env::var("VALIDATOR_DATABASE_URL")
        .expect("VALIDATOR_DATABASE_URL must use the isolated sync validator role");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect using isolated validator role");
    let scheduler = PgSyncValidationTenantScheduler::new(pool.clone());
    let ready_tenants = scheduler.ready_tenants(10).await.unwrap();
    assert!(ready_tenants.iter().any(|tenant| tenant == TENANT_ID));

    let repository = PayloadInjectingRepository {
        inner: PgSyncValidationRepository::new(pool.clone()),
        ciphertext: encrypted_journal_snapshot(
            OPERATION_ID, "ci-test-key", JOURNAL_ID, "CI-OFFLINE-SYNC-1",
        ),
    };
    let key_provider = PgTenantDataKeyUnwrapper::new(pool.clone(), TestKms);
    let decryptor = KmsBackedTenantPayloadDecryptor::new(key_provider);
    let service = SyncValidationService::new(repository, decryptor);

    let result = service.process_batch(TENANT_ID, "ci-sync-worker", 1, 60).await.unwrap();
    assert_eq!(result.claimed, 1);
    assert_eq!(result.accepted, 1);
    assert_eq!(result.rejected, 0);
    assert_eq!(result.conflicts, 0);
    assert_eq!(result.retryable, 0);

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
    tx.commit().await.unwrap();

    // A key ID that is not provisioned is retryable, not blindly accepted or
    // permanently rejected. The leased job is released with bounded backoff.
    let retry_repository = PayloadInjectingRepository {
        inner: PgSyncValidationRepository::new(pool.clone()),
        ciphertext: encrypted_journal_snapshot(
            RETRY_OPERATION_ID,
            "missing-ci-key",
            "00000000-0000-0000-0000-0000000000c4",
            "CI-OFFLINE-SYNC-RETRY",
        ),
    };
    let retry_key_provider = PgTenantDataKeyUnwrapper::new(pool.clone(), TestKms);
    let retry_decryptor = KmsBackedTenantPayloadDecryptor::new(retry_key_provider);
    let retry_service = SyncValidationService::new(retry_repository, retry_decryptor);
    let retry_result = retry_service.process_batch(TENANT_ID, "ci-sync-worker", 1, 60).await.unwrap();
    assert_eq!(retry_result.claimed, 1);
    assert_eq!(retry_result.retryable, 1);
    assert_eq!(retry_result.accepted, 0);

    let mut retry_tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(TENANT_ID)
        .execute(&mut *retry_tx)
        .await
        .unwrap();
    let retry_job = sqlx::query(
        "SELECT state, attempts, last_error_code, available_at > now() AS backoff_scheduled
         FROM sync_validation_jobs WHERE tenant_id=$1 AND operation_id=$2"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(RETRY_OPERATION_ID).unwrap())
    .fetch_one(&mut *retry_tx)
    .await
    .unwrap();
    let retry_state: String = retry_job.try_get("state").unwrap();
    let attempts: i32 = retry_job.try_get("attempts").unwrap();
    let last_error: Option<String> = retry_job.try_get("last_error_code").unwrap();
    let backoff_scheduled: bool = retry_job.try_get("backoff_scheduled").unwrap();
    assert_eq!(retry_state, "retryable");
    assert_eq!(attempts, 1);
    assert_eq!(last_error.as_deref(), Some("tenant_key_unavailable"));
    assert!(backoff_scheduled);
    retry_tx.commit().await.unwrap();

    // A dependent operation whose prerequisite is terminally rejected is
    // scheduled so it can receive its own terminal rejection, not left stuck.
    let ready_with_failed_dependency = scheduler.ready_tenants(10).await.unwrap();
    assert!(ready_with_failed_dependency.iter().any(|tenant| tenant == TENANT_ID));
    let dependent_repository = PayloadInjectingRepository {
        inner: PgSyncValidationRepository::new(pool.clone()),
        ciphertext: encrypted_journal_snapshot(
            DEPENDENT_OPERATION_ID,
            "ci-test-key",
            "00000000-0000-0000-0000-0000000000c8",
            "CI-OFFLINE-SYNC-DEPENDENT",
        ),
    };
    let dependent_key_provider = PgTenantDataKeyUnwrapper::new(pool.clone(), TestKms);
    let dependent_decryptor = KmsBackedTenantPayloadDecryptor::new(dependent_key_provider);
    let dependent_service = SyncValidationService::new(dependent_repository, dependent_decryptor);
    let dependent_result = dependent_service.process_batch(TENANT_ID, "ci-sync-worker", 1, 60).await.unwrap();
    assert_eq!(dependent_result.claimed, 1);
    assert_eq!(dependent_result.rejected, 1);
    assert_eq!(dependent_result.accepted, 0);

    let mut dependency_tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(TENANT_ID)
        .execute(&mut *dependency_tx)
        .await
        .unwrap();
    let dependent_disposition: String = sqlx::query_scalar(
        "SELECT disposition FROM sync_operation_decisions
         WHERE tenant_id=$1 AND operation_id=$2"
    )
    .bind(uuid::Uuid::parse_str(TENANT_ID).unwrap())
    .bind(uuid::Uuid::parse_str(DEPENDENT_OPERATION_ID).unwrap())
    .fetch_one(&mut *dependency_tx)
    .await
    .unwrap();
    assert_eq!(dependent_disposition, "rejected");
    dependency_tx.commit().await.unwrap();

    let ready_after_terminal_jobs = scheduler.ready_tenants(10).await.unwrap();
    assert!(!ready_after_terminal_jobs.iter().any(|tenant| tenant == TENANT_ID),
        "future retry jobs must not cause a hot scheduler loop");
    pool.close().await;
}
