#[rustfmt::skip]
pub mod cipher;
#[rustfmt::skip]
pub mod key_wrap;
#[rustfmt::skip]
pub mod device_identity;
#[rustfmt::skip]
mod store_impl {
use std::str::FromStr;

use accounting_application::{
    offline::{
        LocalAccountingStore, LocalCommitState, LocalOperationEnvelope, LocalOperationSigner, LocalOutboxItem, LocalPayloadProtector,
        LocalStoreError, PulledRecord, SyncDisposition, SyncPullPage, SyncPushResult,
    },
};
use sqlx::{sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteSynchronous}, Row, SqlitePool};

const LOCAL_SCHEMA_VERSION: i64 = 1;


impl LocalPayloadProtector for crate::cipher::LocalPayloadCipher {
    fn protect(
        &self, tenant_id: &str, device_id: &str, operation_id: &str, plaintext: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.encrypt(tenant_id, device_id, operation_id, plaintext)
            .map_err(|error| format!("{error:?}"))
    }
}

impl LocalOperationSigner for crate::device_identity::DeviceSigningIdentity {
    fn sign(&self, operation: &mut LocalOperationEnvelope) -> Result<(), String> {
        self.sign_operation(operation).map_err(|error| format!("{error:?}"))
    }
}

#[derive(Clone)]
pub struct SqliteLocalStore { pool: SqlitePool }

impl SqliteLocalStore {
    pub async fn connect(database_url: &str) -> Result<Self, LocalStoreError> {
        let options = SqliteConnectOptions::from_str(database_url)
            .map_err(|_| LocalStoreError::StorageUnavailable)?
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .pragma("secure_delete", "ON")
            .busy_timeout(std::time::Duration::from_secs(5));
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await
            .map_err(|_| LocalStoreError::StorageUnavailable)?;
        let store = Self { pool };
        store.initialize().await?;
        store.verify_schema().await?;
        store.verify_integrity().await?;
        Ok(store)
    }

    async fn initialize(&self) -> Result<(), LocalStoreError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        let current_version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;

        if current_version < 0 || current_version > LOCAL_SCHEMA_VERSION {
            return Err(LocalStoreError::CorruptData);
        }

        if current_version == 0 {
            // Version 0 is the legacy, unversioned schema. CREATE IF NOT EXISTS
            // adopts existing tables without dropping local accounting data.
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS local_aggregates (
                    tenant_id TEXT NOT NULL,
                    aggregate_type TEXT NOT NULL,
                    aggregate_id TEXT NOT NULL,
                    revision INTEGER NOT NULL CHECK (revision > 0),
                    payload_hash BLOB NOT NULL CHECK (length(payload_hash) = 32),
                    encrypted_payload BLOB NOT NULL,
                    source_operation_id TEXT NOT NULL,
                    state TEXT NOT NULL CHECK (state IN ('local_draft','locally_committed_pending_sync','sync_in_progress','submitted_pending_validation','server_accepted','conflict','rejected')),
                    PRIMARY KEY (tenant_id, aggregate_type, aggregate_id, revision),
                    UNIQUE (tenant_id, source_operation_id)
                 )"
            ).execute(&mut *tx).await.map_err(db)?;
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS local_outbox (
                    operation_id TEXT PRIMARY KEY,
                    tenant_id TEXT NOT NULL,
                    actor_id TEXT NOT NULL,
                    device_id TEXT NOT NULL,
                    device_sequence INTEGER NOT NULL CHECK (device_sequence > 0),
                    payload_hash BLOB NOT NULL CHECK (length(payload_hash) = 32),
                    envelope_json TEXT NOT NULL,
                    state TEXT NOT NULL CHECK (state IN
                      ('local_draft','locally_committed_pending_sync','sync_in_progress','submitted_pending_validation','server_accepted','conflict','rejected')),
                    attempts INTEGER NOT NULL DEFAULT 0,
                    last_error_code TEXT,
                    server_result_json TEXT,
                    UNIQUE (tenant_id, device_id, device_sequence)
                 )"
            ).execute(&mut *tx).await.map_err(db)?;
            sqlx::query("CREATE INDEX IF NOT EXISTS idx_local_outbox_pending ON local_outbox(state, device_sequence)")
                .execute(&mut *tx).await.map_err(db)?;
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS local_sync_cursors (
                    tenant_id TEXT PRIMARY KEY,
                    cursor TEXT NOT NULL
                 )"
            ).execute(&mut *tx).await.map_err(db)?;
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS local_device_sequences (
                    tenant_id TEXT NOT NULL,
                    device_id TEXT NOT NULL,
                    next_sequence INTEGER NOT NULL CHECK (next_sequence > 0),
                    PRIMARY KEY (tenant_id, device_id)
                 )"
            ).execute(&mut *tx).await.map_err(db)?;

            sqlx::query("PRAGMA user_version = 1")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }

        tx.commit().await.map_err(db)
    }

    async fn verify_schema(&self) -> Result<(), LocalStoreError> {
        let table_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table'
               AND name IN ('local_aggregates', 'local_outbox', 'local_sync_cursors', 'local_device_sequences')"
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db)?;

        if table_count == 4 { Ok(()) } else { Err(LocalStoreError::CorruptData) }
    }


    /// Runs SQLite's full structural check before the store is exposed to callers.
    /// A damaged database is rejected; this method never attempts destructive repair.
    pub async fn verify_integrity(&self) -> Result<(), LocalStoreError> {
        let result: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&self.pool)
            .await
            .map_err(db)?;
        if result == "ok" { Ok(()) } else { Err(LocalStoreError::CorruptData) }
    }

    /// Flushes the WAL into the main database before a future consistent backup.
    /// A busy checkpoint is reported rather than silently producing an incomplete copy.
    pub async fn checkpoint_for_backup(&self) -> Result<(), LocalStoreError> {
        let row = sqlx::query("PRAGMA wal_checkpoint(FULL)")
            .fetch_one(&self.pool)
            .await
            .map_err(db)?;
        let busy: i64 = row.try_get(0).map_err(db)?;
        if busy == 0 { Ok(()) } else { Err(LocalStoreError::StorageUnavailable) }
    }
}

fn db(_: sqlx::Error) -> LocalStoreError { LocalStoreError::StorageUnavailable }

fn parse_local_state(value: &str) -> Result<LocalCommitState, LocalStoreError> {
    match value {
        "local_draft" => Ok(LocalCommitState::Draft),
        "locally_committed_pending_sync" => Ok(LocalCommitState::CommittedPendingSync),
        "sync_in_progress" => Ok(LocalCommitState::SyncInProgress),
        "submitted_pending_validation" => Ok(LocalCommitState::SubmittedPendingValidation),
        "server_accepted" => Ok(LocalCommitState::ServerAccepted),
        "conflict" => Ok(LocalCommitState::Conflict),
        "rejected" => Ok(LocalCommitState::Rejected),
        _ => Err(LocalStoreError::CorruptData),
    }
}

fn valid_envelope(e: &LocalOperationEnvelope) -> bool {
    !e.tenant_id.trim().is_empty()
        && !e.actor_id.trim().is_empty()
        && !e.device_id.trim().is_empty()
        && !e.operation_id.trim().is_empty()
        && !e.aggregate_type.trim().is_empty()
        && !e.aggregate_id.trim().is_empty()
        && e.aggregate_revision > 0
        && e.aggregate_revision <= i64::MAX as u64
        && e.device_sequence <= i64::MAX as u64
        && e.schema_version > 0
        && !e.encrypted_payload.is_empty()
        && LocalOperationEnvelope::hash_payload(&e.encrypted_payload) == e.payload_hash
}

#[async_trait::async_trait]
impl LocalAccountingStore for SqliteLocalStore {
    async fn allocate_device_sequence(&self, tenant_id: &str, device_id: &str) -> Result<u64, LocalStoreError> {
        if tenant_id.trim().is_empty() || device_id.trim().is_empty() { return Err(LocalStoreError::InvalidEnvelope); }
        let value: i64 = sqlx::query_scalar(
            "INSERT INTO local_device_sequences(tenant_id, device_id, next_sequence)
             VALUES(?, ?, 1)
             ON CONFLICT(tenant_id, device_id)
             DO UPDATE SET next_sequence = next_sequence + 1
             RETURNING next_sequence"
        ).bind(tenant_id).bind(device_id).fetch_one(&self.pool).await.map_err(db)?;
        u64::try_from(value).map_err(|_| LocalStoreError::CorruptData)
    }

    async fn load_latest_aggregate(
        &self, tenant_id: &str, aggregate_type: &str, aggregate_id: &str,
    ) -> Result<Option<PulledRecord>, LocalStoreError> {
        let row = sqlx::query(
            "SELECT revision, payload_hash, encrypted_payload, state FROM local_aggregates
             WHERE tenant_id=? AND aggregate_type=? AND aggregate_id=?
             ORDER BY revision DESC LIMIT 1"
        ).bind(tenant_id).bind(aggregate_type).bind(aggregate_id)
         .fetch_optional(&self.pool).await.map_err(db)?;
        row.map(|r| {
            let revision: i64 = r.try_get("revision").map_err(db)?;
            let hash: Vec<u8> = r.try_get("payload_hash").map_err(db)?;
            let payload_hash: [u8; 32] = hash.try_into().map_err(|_| LocalStoreError::CorruptData)?;
            Ok(PulledRecord {
                aggregate_type: aggregate_type.to_owned(),
                aggregate_id: aggregate_id.to_owned(),
                revision: u64::try_from(revision).map_err(|_| LocalStoreError::CorruptData)?,
                payload_hash,
                encrypted_payload: r.try_get("encrypted_payload").map_err(db)?,
                state: parse_local_state(&r.try_get::<String, _>("state").map_err(db)?)?,
            })
        }).transpose()
    }

    async fn list_latest_aggregates(
        &self, tenant_id: &str, aggregate_type: &str, limit: usize,
    ) -> Result<Vec<PulledRecord>, LocalStoreError> {
        if limit == 0 || limit > 10_000 { return Err(LocalStoreError::InvalidEnvelope); }
        let rows = sqlx::query(
            "SELECT aggregate_id, revision, payload_hash, encrypted_payload, state
             FROM (
                SELECT aggregate_id, revision, payload_hash, encrypted_payload, state,
                       ROW_NUMBER() OVER (PARTITION BY aggregate_id ORDER BY revision DESC) AS row_num
                FROM local_aggregates
                WHERE tenant_id=? AND aggregate_type=?
             ) latest
             WHERE row_num=1
             ORDER BY aggregate_id
             LIMIT ?"
        ).bind(tenant_id).bind(aggregate_type).bind(limit as i64)
         .fetch_all(&self.pool).await.map_err(db)?;
        rows.into_iter().map(|row| {
            let hash: Vec<u8> = row.try_get("payload_hash").map_err(db)?;
            let payload_hash: [u8; 32] = hash.try_into().map_err(|_| LocalStoreError::CorruptData)?;
            Ok(PulledRecord {
                aggregate_type: aggregate_type.to_owned(),
                aggregate_id: row.try_get("aggregate_id").map_err(db)?,
                revision: u64::try_from(row.try_get::<i64, _>("revision").map_err(db)?)
                    .map_err(|_| LocalStoreError::CorruptData)?,
                payload_hash,
                encrypted_payload: row.try_get("encrypted_payload").map_err(db)?,
                state: parse_local_state(&row.try_get::<String, _>("state").map_err(db)?)?,
            })
        }).collect()
    }

    async fn save_local_draft(&self, envelope: &LocalOperationEnvelope) -> Result<(), LocalStoreError> {
        if !valid_envelope(envelope) { return Err(LocalStoreError::InvalidEnvelope); }
        let mut tx = self.pool.begin().await.map_err(db)?;
        let latest: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(revision) FROM local_aggregates WHERE tenant_id=? AND aggregate_type=? AND aggregate_id=?"
        ).bind(&envelope.tenant_id).bind(&envelope.aggregate_type).bind(&envelope.aggregate_id)
         .fetch_one(&mut *tx).await.map_err(db)?;
        if latest.unwrap_or(0) as u64 >= envelope.aggregate_revision { return Err(LocalStoreError::RevisionConflict); }
        sqlx::query(
            "INSERT INTO local_aggregates
             (tenant_id, aggregate_type, aggregate_id, revision, payload_hash, encrypted_payload, source_operation_id, state)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'local_draft')"
        ).bind(&envelope.tenant_id).bind(&envelope.aggregate_type).bind(&envelope.aggregate_id)
         .bind(envelope.aggregate_revision as i64).bind(envelope.payload_hash.to_vec())
         .bind(&envelope.encrypted_payload).bind(&envelope.operation_id)
         .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    async fn commit_local_operation(&self, item: &LocalOutboxItem) -> Result<(), LocalStoreError> {
        let e = &item.envelope;
        if !valid_envelope(e) || e.device_sequence == 0 || e.device_signature.len() != 64 || item.state != LocalCommitState::CommittedPendingSync {
            return Err(LocalStoreError::InvalidEnvelope);
        }
        let envelope_json = serde_json::to_string(item).map_err(|_| LocalStoreError::CorruptData)?;
        let mut tx = self.pool.begin().await.map_err(db)?;

        if let Some(existing) = sqlx::query("SELECT envelope_json FROM local_outbox WHERE operation_id = ?")
            .bind(&e.operation_id).fetch_optional(&mut *tx).await.map_err(db)? {
            let stored: String = existing.try_get("envelope_json").map_err(db)?;
            if stored == envelope_json { tx.commit().await.map_err(db)?; return Ok(()); }
            return Err(LocalStoreError::SequenceConflict);
        }

        let latest: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(revision) FROM local_aggregates WHERE tenant_id = ? AND aggregate_type = ? AND aggregate_id = ?"
        ).bind(&e.tenant_id).bind(&e.aggregate_type).bind(&e.aggregate_id)
         .fetch_one(&mut *tx).await.map_err(db)?;
        if latest.unwrap_or(0) as u64 >= e.aggregate_revision {
            return Err(LocalStoreError::RevisionConflict);
        }

        sqlx::query(
            "INSERT INTO local_aggregates
             (tenant_id, aggregate_type, aggregate_id, revision, payload_hash, encrypted_payload, source_operation_id, state)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'locally_committed_pending_sync')"
        ).bind(&e.tenant_id).bind(&e.aggregate_type).bind(&e.aggregate_id)
         .bind(e.aggregate_revision as i64).bind(e.payload_hash.to_vec())
         .bind(&e.encrypted_payload).bind(&e.operation_id)
         .execute(&mut *tx).await.map_err(db)?;

        sqlx::query(
            "INSERT INTO local_outbox
             (operation_id, tenant_id, actor_id, device_id, device_sequence, payload_hash, envelope_json, state, attempts, last_error_code)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ).bind(&e.operation_id).bind(&e.tenant_id).bind(&e.actor_id).bind(&e.device_id)
         .bind(e.device_sequence as i64).bind(e.payload_hash.to_vec()).bind(envelope_json)
         .bind(item.state.as_str()).bind(item.attempts as i64).bind(&item.last_error_code)
         .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    async fn pending_outbox(&self, limit: usize) -> Result<Vec<LocalOutboxItem>, LocalStoreError> {
        if limit == 0 || limit > 500 { return Err(LocalStoreError::InvalidEnvelope); }
        let rows = sqlx::query(
            "SELECT envelope_json, state, attempts, last_error_code FROM local_outbox
             WHERE state IN ('locally_committed_pending_sync','sync_in_progress')
             ORDER BY device_sequence LIMIT ?"
        ).bind(limit as i64).fetch_all(&self.pool).await.map_err(db)?;
        rows.into_iter().map(|row| {
            let json: String = row.try_get("envelope_json").map_err(db)?;
            let mut item: LocalOutboxItem = serde_json::from_str(&json).map_err(|_| LocalStoreError::CorruptData)?;
            let state: String = row.try_get("state").map_err(db)?;
            item.state = match state.as_str() {
                "locally_committed_pending_sync" => LocalCommitState::CommittedPendingSync,
                "sync_in_progress" => LocalCommitState::SyncInProgress,
                _ => return Err(LocalStoreError::CorruptData),
            };
            item.attempts = row.try_get::<i64, _>("attempts").map_err(db)? as u32;
            item.last_error_code = row.try_get("last_error_code").map_err(db)?;
            Ok(item)
        }).collect()
    }

    async fn mark_sync_in_progress(&self, operation_id: &str) -> Result<(), LocalStoreError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        let result = sqlx::query(
            "UPDATE local_outbox SET state='sync_in_progress', attempts=attempts+1
             WHERE operation_id=? AND state IN ('locally_committed_pending_sync','sync_in_progress')"
        ).bind(operation_id).execute(&mut *tx).await.map_err(db)?;
        if result.rows_affected() == 0 { return Err(LocalStoreError::NotFound); }
        let aggregate = sqlx::query(
            "UPDATE local_aggregates SET state='sync_in_progress' WHERE source_operation_id=?"
        ).bind(operation_id).execute(&mut *tx).await.map_err(db)?;
        if aggregate.rows_affected() != 1 { return Err(LocalStoreError::NotFound); }
        tx.commit().await.map_err(db)
    }

    async fn apply_sync_result(&self, result: &SyncPushResult) -> Result<(), LocalStoreError> {
        let state = match &result.disposition {
            SyncDisposition::PendingValidation { .. } => "submitted_pending_validation",
            SyncDisposition::Accepted { .. } => "server_accepted",
            SyncDisposition::Conflict { .. } => "conflict",
            SyncDisposition::Rejected { .. } => "rejected",
            SyncDisposition::Retryable { .. } => "locally_committed_pending_sync",
        };
        let result_json = serde_json::to_string(result).map_err(|_| LocalStoreError::CorruptData)?;
        let error_code = match &result.disposition {
            SyncDisposition::Conflict { code, .. } | SyncDisposition::Rejected { code, .. } |
            SyncDisposition::Retryable { code } => Some(code.as_str()),
            SyncDisposition::PendingValidation { .. } | SyncDisposition::Accepted { .. } => None,
        };
        let mut tx = self.pool.begin().await.map_err(db)?;
        let update = sqlx::query(
            "UPDATE local_outbox SET state=?, server_result_json=?,
             last_error_code=? WHERE operation_id=? AND payload_hash=?"
        ).bind(state).bind(result_json).bind(error_code)
         .bind(&result.operation_id).bind(result.payload_hash.to_vec())
         .execute(&mut *tx).await.map_err(db)?;
        if update.rows_affected() != 1 { return Err(LocalStoreError::NotFound); }
        let aggregate = sqlx::query(
            "UPDATE local_aggregates SET state=? WHERE source_operation_id=?"
        ).bind(state).bind(&result.operation_id).execute(&mut *tx).await.map_err(db)?;
        if aggregate.rows_affected() != 1 { return Err(LocalStoreError::NotFound); }
        tx.commit().await.map_err(db)
    }

    async fn load_pull_cursor(&self, tenant_id: &str) -> Result<Option<String>, LocalStoreError> {
        sqlx::query("SELECT cursor FROM local_sync_cursors WHERE tenant_id=?")
            .bind(tenant_id).fetch_optional(&self.pool).await.map_err(db)?
            .map(|r| r.try_get("cursor").map_err(db)).transpose()
    }

    async fn apply_pull_page(&self, tenant_id: &str, page: &SyncPullPage) -> Result<(), LocalStoreError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        for record in &page.records {
            if record.aggregate_type.trim().is_empty() || record.aggregate_id.trim().is_empty()
                || record.revision == 0 || record.encrypted_payload.is_empty()
                || record.state != LocalCommitState::ServerAccepted
                || LocalOperationEnvelope::hash_payload(&record.encrypted_payload) != record.payload_hash {
                return Err(LocalStoreError::InvalidEnvelope);
            }
            let existing = sqlx::query(
                "SELECT payload_hash FROM local_aggregates WHERE tenant_id=? AND aggregate_type=? AND aggregate_id=? AND revision=?"
            ).bind(tenant_id).bind(&record.aggregate_type).bind(&record.aggregate_id)
             .bind(record.revision as i64).fetch_optional(&mut *tx).await.map_err(db)?;
            if let Some(row) = existing {
                let hash: Vec<u8> = row.try_get("payload_hash").map_err(db)?;
                if hash != record.payload_hash { return Err(LocalStoreError::RevisionConflict); }
                continue;
            }
            sqlx::query(
                "INSERT INTO local_aggregates
                 (tenant_id, aggregate_type, aggregate_id, revision, payload_hash, encrypted_payload, source_operation_id, state)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'server_accepted')"
            ).bind(tenant_id).bind(&record.aggregate_type).bind(&record.aggregate_id)
             .bind(record.revision as i64).bind(record.payload_hash.to_vec())
             .bind(&record.encrypted_payload).bind(format!("remote:{}:{}:{}", record.aggregate_type, record.aggregate_id, record.revision))
             .execute(&mut *tx).await.map_err(db)?;
        }
        if let Some(cursor) = &page.next_cursor {
            sqlx::query(
                "INSERT INTO local_sync_cursors(tenant_id,cursor) VALUES(?,?)
                 ON CONFLICT(tenant_id) DO UPDATE SET cursor=excluded.cursor"
            ).bind(tenant_id).bind(cursor).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting_application::offline::{LocalCommitState, LocalOperationEnvelope, PulledRecord};

    fn item(op: &str, revision: u64, sequence: u64) -> LocalOutboxItem {
        LocalOutboxItem {
            envelope: LocalOperationEnvelope {
                tenant_id: "tenant".into(), actor_id: "actor".into(), device_id: "device".into(),
                operation_id: op.into(), aggregate_type: "journal".into(), aggregate_id: "j-1".into(),
                aggregate_revision: revision, device_sequence: sequence, schema_version: 1,
                created_at_unix_ms: 1, payload_hash: LocalOperationEnvelope::hash_payload(&[9, 8, 7]),
                encrypted_payload: vec![9, 8, 7], device_signature: vec![0; 64], dependencies: vec![],
            },
            state: LocalCommitState::CommittedPendingSync, attempts: 0, last_error_code: None,
        }
    }

    #[tokio::test]
    async fn file_backed_store_survives_reopen_and_passes_integrity_check() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("billion-local-store-{}-{nonce}.sqlite", std::process::id()));
        let url = format!("sqlite://{}", path.to_string_lossy());

        {
            let store = SqliteLocalStore::connect(&url).await.unwrap();
            store.commit_local_operation(&item("durable-op", 1, 1)).await.unwrap();
            store.checkpoint_for_backup().await.unwrap();
            store.verify_integrity().await.unwrap();
        }

        {
            let store = SqliteLocalStore::connect(&url).await.unwrap();
            let pending = store.pending_outbox(10).await.unwrap();
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].envelope.operation_id, "durable-op");
            let aggregate = store.load_latest_aggregate("tenant", "journal", "j-1").await.unwrap().unwrap();
            assert_eq!(aggregate.revision, 1);
            assert_eq!(aggregate.state, LocalCommitState::CommittedPendingSync);
            store.verify_integrity().await.unwrap();
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }

    #[tokio::test]
    async fn legacy_unversioned_database_is_adopted_without_losing_local_data() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("billion-legacy-schema-{}-{nonce}.sqlite", std::process::id()));
        let url = format!("sqlite://{}", path.to_string_lossy());

        {
            let store = SqliteLocalStore::connect(&url).await.unwrap();
            store.commit_local_operation(&item("legacy-op", 1, 1)).await.unwrap();
            sqlx::query("PRAGMA user_version = 0").execute(&store.pool).await.unwrap();
            store.pool.close().await;
        }

        // A new connection runs the version-0 adoption migration. Existing
        // tables and rows are retained; no destructive rebuild is performed.
        {
            let store = SqliteLocalStore::connect(&url).await.unwrap();
            let version: i64 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&store.pool).await.unwrap();
            assert_eq!(version, LOCAL_SCHEMA_VERSION);
            let pending = store.pending_outbox(10).await.unwrap();
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].envelope.operation_id, "legacy-op");
            store.pool.close().await;
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }

    #[tokio::test]
    async fn unsupported_future_schema_version_fails_closed() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("billion-future-schema-{}-{nonce}.sqlite", std::process::id()));
        let url = format!("sqlite://{}", path.to_string_lossy());
        let options = SqliteConnectOptions::from_str(&url).unwrap().create_if_missing(true);
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
        sqlx::query("PRAGMA user_version = 999").execute(&pool).await.unwrap();
        pool.close().await;

        assert_eq!(SqliteLocalStore::connect(&url).await.err(), Some(LocalStoreError::CorruptData));

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }

    #[tokio::test]
    async fn local_revision_and_outbox_are_committed_atomically_and_idempotently() {
        let store = SqliteLocalStore::connect("sqlite::memory:").await.unwrap();
        let first = item("op-1", 1, 1);
        store.commit_local_operation(&first).await.unwrap();
        store.commit_local_operation(&first).await.unwrap();
        assert_eq!(store.pending_outbox(10).await.unwrap().len(), 1);
        assert_eq!(store.commit_local_operation(&item("op-2", 1, 2)).await, Err(LocalStoreError::RevisionConflict));
    }

    #[tokio::test]
    async fn offline_drafts_are_durable_and_device_sequences_are_monotonic() {
        let store = SqliteLocalStore::connect("sqlite::memory:").await.unwrap();
        assert_eq!(store.allocate_device_sequence("tenant", "device").await.unwrap(), 1);
        assert_eq!(store.allocate_device_sequence("tenant", "device").await.unwrap(), 2);
        let mut draft = item("draft-op", 1, 3).envelope;
        draft.device_sequence = 0;
        store.save_local_draft(&draft).await.unwrap();
        let mut revised = item("draft-op-rev2", 2, 0).envelope;
        revised.device_sequence = 0;
        store.save_local_draft(&revised).await.unwrap();
        let latest = store.load_latest_aggregate("tenant", "journal", "j-1").await.unwrap().unwrap();
        assert_eq!(latest.revision, 2);
        assert_eq!(latest.state, LocalCommitState::Draft);
        assert_eq!(latest.encrypted_payload, vec![9, 8, 7]);
        assert_eq!(store.list_latest_aggregates("tenant", "journal", 10).await.unwrap().len(), 1);
        assert_eq!(store.pending_outbox(10).await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn sequence_is_unique_and_pull_cursor_advances_with_page() {
        let store = SqliteLocalStore::connect("sqlite::memory:").await.unwrap();
        store.commit_local_operation(&item("op-1", 1, 1)).await.unwrap();
        assert_eq!(store.commit_local_operation(&item("op-2", 2, 1)).await, Err(LocalStoreError::StorageUnavailable));
        let page = SyncPullPage {
            records: vec![PulledRecord { aggregate_type:"party".into(), aggregate_id:"p1".into(),
                revision:1, payload_hash:LocalOperationEnvelope::hash_payload(&[1,2]), encrypted_payload:vec![1,2], state:LocalCommitState::ServerAccepted }],
            next_cursor:Some("cursor-1".into()), has_more:false,
        };
        store.apply_pull_page("tenant", &page).await.unwrap();
        assert_eq!(store.load_pull_cursor("tenant").await.unwrap(), Some("cursor-1".into()));
    }
}

}
pub use store_impl::*;
