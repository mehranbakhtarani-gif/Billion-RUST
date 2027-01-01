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
    PgTenantDataKeyUnwrapper, TenantKeyUnwrapError,
};
use aes_gcm::{aead::{Aead, Payload}, Aes256Gcm, KeyInit, Nonce};
use async_trait::async_trait;
use sqlx::{postgres::PgPoolOptions, Row};
use zeroize::Zeroizing;

const TENANT_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const DEVICE_ID: &str = "00000000-0000-0000-0000-0000000000d9";
const OPERATION_ID: &str = "00000000-0000-0000-0000-0000000000c1";
const JOURNAL_ID: &str = "00000000-0000-0000-0000-0000000000c2";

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

fn encrypted_journal_snapshot() -> Vec<u8> {
    let plaintext = serde_json::to_vec(&serde_json::json!({
        "id": JOURNAL_ID,
        "document_number": "CI-OFFLINE-SYNC-1",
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
    let nonce = [9u8; 12];
    let mut aad = Vec::new();
    aad.extend_from_slice(TENANT_ID.as_bytes());
    aad.push(0);
    aad.extend_from_slice(DEVICE_ID.as_bytes());
    aad.push(0);
    aad.extend_from_slice(OPERATION_ID.as_bytes());
    let encrypted = cipher.encrypt(
        Nonce::from_slice(&nonce),
        Payload { msg: &plaintext, aad: &aad },
    ).unwrap();

    let key_id = b"ci-test-key";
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
    let repository = PayloadInjectingRepository {
        inner: PgSyncValidationRepository::new(pool.clone()),
        ciphertext: encrypted_journal_snapshot(),
    };
    let key_provider = PgTenantDataKeyUnwrapper::new(pool.clone(), TestKms);
    let decryptor = KmsBackedTenantPayloadDecryptor::new(key_provider);
    let service = SyncValidationService::new(repository, decryptor);

    let result = service.process_batch(TENANT_ID, "ci-sync-worker", 10, 60).await.unwrap();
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
    pool.close().await;
}
