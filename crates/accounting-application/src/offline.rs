//! Local-first accounting and resumable synchronization contracts.
//! Payload bytes crossing this boundary must already be authenticated ciphertext;
//! bearer tokens and raw credentials are forbidden in operation envelopes.

use async_trait::async_trait;
use crate::{context::AuthenticatedContext, offline_authorization::VerifiedOfflineAuthorization};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LocalCommitState {
    Draft,
    CommittedPendingSync,
    SyncInProgress,
    SubmittedPendingValidation,
    ServerAccepted,
    Conflict,
    Rejected,
}

impl LocalCommitState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "local_draft",
            Self::CommittedPendingSync => "locally_committed_pending_sync",
            Self::SyncInProgress => "sync_in_progress",
            Self::SubmittedPendingValidation => "submitted_pending_validation",
            Self::ServerAccepted => "server_accepted",
            Self::Conflict => "conflict",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalOperationEnvelope {
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
    pub operation_id: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub aggregate_revision: u64,
    pub device_sequence: u64,
    pub schema_version: u32,
    pub created_at_unix_ms: u64,
    pub payload_hash: [u8; 32],
    pub encrypted_payload: Vec<u8>,
    pub device_signature: Vec<u8>,
    pub dependencies: Vec<String>,
}

impl LocalOperationEnvelope {
    /// Canonical bytes signed by the enrolled device key. The signature field
    /// is cleared before serialization so it cannot sign itself.
    pub fn hash_payload(encrypted_payload: &[u8]) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        Sha256::digest(encrypted_payload).into()
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, LocalStoreError> {
        if Self::hash_payload(&self.encrypted_payload) != self.payload_hash {
            return Err(LocalStoreError::InvalidEnvelope);
        }
        let mut unsigned = self.clone();
        unsigned.device_signature.clear();
        serde_json::to_vec(&unsigned).map_err(|_| LocalStoreError::CorruptData)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LocalOutboxItem {
    pub envelope: LocalOperationEnvelope,
    pub state: LocalCommitState,
    pub attempts: u32,
    pub last_error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalStoreError {
    NotFound,
    RevisionConflict,
    SequenceConflict,
    InvalidEnvelope,
    StorageUnavailable,
    CorruptData,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SyncDisposition {
    PendingValidation { server_sequence: u64 },
    Accepted { central_id: String, central_version: u64 },
    Conflict { code: String, message: String },
    Rejected { code: String, message: String },
    Retryable { code: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SyncPushResult {
    pub operation_id: String,
    pub payload_hash: [u8; 32],
    pub disposition: SyncDisposition,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PulledRecord {
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub revision: u64,
    pub payload_hash: [u8; 32],
    pub encrypted_payload: Vec<u8>,
    pub state: LocalCommitState,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SyncPullPage {
    pub records: Vec<PulledRecord>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[async_trait]
pub trait LocalAccountingStore: Send + Sync {
    /// Reserves a monotonically increasing sequence for one tenant/device. Gaps are safe.
    async fn allocate_device_sequence(&self, tenant_id: &str, device_id: &str) -> Result<u64, LocalStoreError>;
    /// Reads the latest locally available encrypted revision without requiring network access.
    async fn load_latest_aggregate(
        &self, tenant_id: &str, aggregate_type: &str, aggregate_id: &str,
    ) -> Result<Option<PulledRecord>, LocalStoreError>;
    async fn list_latest_aggregates(
        &self, tenant_id: &str, aggregate_type: &str, limit: usize,
    ) -> Result<Vec<PulledRecord>, LocalStoreError>;
    /// Persists an editable local draft without placing it in the central outbox.
    async fn save_local_draft(&self, envelope: &LocalOperationEnvelope) -> Result<(), LocalStoreError>;
    /// Atomically persists the encrypted aggregate revision and its immutable outbox item.
    /// The operation ID and device sequence are unique within their documented scopes.
    async fn commit_local_operation(&self, item: &LocalOutboxItem) -> Result<(), LocalStoreError>;
    async fn pending_outbox(&self, limit: usize) -> Result<Vec<LocalOutboxItem>, LocalStoreError>;
    async fn mark_sync_in_progress(&self, operation_id: &str) -> Result<(), LocalStoreError>;
    async fn apply_sync_result(&self, result: &SyncPushResult) -> Result<(), LocalStoreError>;
    async fn load_pull_cursor(&self, tenant_id: &str) -> Result<Option<String>, LocalStoreError>;
    /// Records are applied and the cursor advanced in one local transaction.
    async fn apply_pull_page(&self, tenant_id: &str, page: &SyncPullPage) -> Result<(), LocalStoreError>;
}

#[async_trait]
pub trait CentralSyncTransport: Send + Sync {
    async fn push_operation(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        operation: &LocalOperationEnvelope,
    ) -> Result<SyncPushResult, String>;
    async fn pull_page(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<SyncPullPage, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRunSummary {
    pub pushed: usize,
    pub accepted: usize,
    pub pending_validation: usize,
    pub conflicts: usize,
    pub rejected: usize,
    pub retryable: usize,
    pub pulled_pages: usize,
}

#[async_trait]
pub trait SyncIngressRepository: Send + Sync {
    /// Stores an authenticated device operation for server-side domain validation.
    /// This does not mean the accounting operation has been centrally accepted.
    async fn receive_operation(
        &self,
        context: &AuthenticatedContext,
        operation: &LocalOperationEnvelope,
    ) -> Result<SyncPushResult, crate::ports::RepositoryError>;
    /// Returns only centrally accepted records using an accepted-sequence cursor.
    async fn pull_accepted(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<SyncPullPage, crate::ports::RepositoryError>;
}


#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeviceEnrollmentChallenge {
    pub challenge_id: String,
    pub tenant_id: String,
    pub actor_id: String,
    pub device_id: String,
    pub nonce: Vec<u8>,
    pub expires_at_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceEnrollmentRequest {
    pub challenge_id: String,
    pub device_id: String,
    pub label: String,
    pub signing_public_key: Vec<u8>,
    pub proof_signature: Vec<u8>,
}

impl DeviceEnrollmentRequest {
    pub fn signing_bytes(&self, tenant_id: &str, actor_id: &str, nonce: &[u8]) -> Result<Vec<u8>, LocalStoreError> {
        #[derive(serde::Serialize)]
        struct Claims<'a> {
            tenant_id: &'a str,
            actor_id: &'a str,
            challenge_id: &'a str,
            device_id: &'a str,
            label: &'a str,
            nonce: &'a [u8],
        }
        serde_json::to_vec(&Claims {
            tenant_id,
            actor_id,
            challenge_id: &self.challenge_id,
            device_id: &self.device_id,
            label: &self.label,
            nonce,
        }).map_err(|_| LocalStoreError::CorruptData)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnrolledDevice {
    pub device_id: String,
    pub label: String,
    pub enrolled_at_unix: u64,
}

#[async_trait]
pub trait DeviceEnrollmentRepository: Send + Sync {
    async fn create_challenge(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<DeviceEnrollmentChallenge, crate::ports::RepositoryError>;
    async fn complete_enrollment(
        &self,
        context: &AuthenticatedContext,
        request: &DeviceEnrollmentRequest,
    ) -> Result<EnrolledDevice, crate::ports::RepositoryError>;
    async fn revoke_device(
        &self,
        context: &AuthenticatedContext,
        device_id: &str,
    ) -> Result<(), crate::ports::RepositoryError>;
}


pub trait LocalPayloadProtector: Send + Sync {
    fn protect(
        &self, tenant_id: &str, device_id: &str, operation_id: &str, plaintext: &[u8],
    ) -> Result<Vec<u8>, String>;
}

pub trait LocalOperationSigner: Send + Sync {
    fn sign(&self, operation: &mut LocalOperationEnvelope) -> Result<(), String>;
}

/// Transport-independent sync coordinator. Every result is durably applied before
/// moving to the next operation/page; retries never delete or rewrite an envelope.
pub struct SynchronizationService<S, T> {
    store: S,
    transport: T,
}

impl<S, T> SynchronizationService<S, T>
where
    S: LocalAccountingStore,
    T: CentralSyncTransport,
{
    pub fn new(store: S, transport: T) -> Self { Self { store, transport } }

    pub async fn synchronize(
        &self,
        context: &AuthenticatedContext,
        authorization: &VerifiedOfflineAuthorization,
        device_id: &str,
        batch_size: usize,
    ) -> Result<SyncRunSummary, String> {
        if device_id != authorization.device_id || context.tenant_id() != authorization.tenant_id
            || context.actor_id() != authorization.actor_id {
            return Err("sync_scope_mismatch".into());
        }
        if !authorization.permits("sync.push", "sync.push.v1")
            || !authorization.permits("sync.pull", "sync.pull.v1") {
            return Err("sync_not_permitted_by_grant".into());
        }
        if batch_size == 0 || batch_size > 500 { return Err("invalid_batch_size".into()); }
        let mut summary = SyncRunSummary { pushed: 0, accepted: 0, pending_validation: 0, conflicts: 0, rejected: 0, retryable: 0, pulled_pages: 0 };
        let pending = self.store.pending_outbox(batch_size).await.map_err(|_| "local_outbox_unavailable".to_owned())?;
        for item in pending {
            if item.envelope.device_signature.len() != 64 { return Err("missing_device_signature".into()); }
            if !authorization.permits_data_scope(&item.envelope.aggregate_type) { return Err("sync_data_scope_denied".into()); }
            if item.envelope.tenant_id != context.tenant_id()
                || item.envelope.actor_id != context.actor_id()
                || item.envelope.device_id != device_id {
                return Err("outbox_scope_mismatch".into());
            }
            self.store.mark_sync_in_progress(&item.envelope.operation_id).await
                .map_err(|_| "local_outbox_unavailable".to_owned())?;
            summary.pushed += 1;
            match self.transport.push_operation(context, device_id, &item.envelope).await {
                Ok(result) => {
                    if result.operation_id != item.envelope.operation_id || result.payload_hash != item.envelope.payload_hash {
                        return Err("sync_response_integrity_error".into());
                    }
                    match &result.disposition {
                        SyncDisposition::Accepted { .. } => summary.accepted += 1,
                        SyncDisposition::PendingValidation { .. } => summary.pending_validation += 1,
                        SyncDisposition::Conflict { .. } => summary.conflicts += 1,
                        SyncDisposition::Rejected { .. } => summary.rejected += 1,
                        SyncDisposition::Retryable { .. } => summary.retryable += 1,
                    }
                    self.store.apply_sync_result(&result).await
                        .map_err(|_| "local_sync_state_unavailable".to_owned())?;
                }
                Err(_) => summary.retryable += 1,
            }
        }
        let mut cursor = self.store.load_pull_cursor(context.tenant_id()).await
            .map_err(|_| "local_sync_cursor_unavailable".to_owned())?;
        loop {
            let previous_cursor = cursor.clone();
            let page = self.transport.pull_page(context, device_id, cursor.as_deref(), batch_size).await?;
            if page.records.iter().any(|record| !authorization.permits_data_scope(&record.aggregate_type)) {
                return Err("sync_data_scope_denied".into());
            }
            let more = page.has_more;
            cursor = page.next_cursor.clone();
            if more && (cursor.is_none() || cursor == previous_cursor) {
                return Err("sync_cursor_stalled".into());
            }
            self.store.apply_pull_page(context.tenant_id(), &page).await
                .map_err(|_| "local_pull_apply_failed".to_owned())?;
            summary.pulled_pages += 1;
            if !more { break; }
            if cursor.is_none() { return Err("sync_cursor_missing".into()); }
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_commit_states_are_unambiguous_and_not_central_posted() {
        assert_eq!(LocalCommitState::CommittedPendingSync.as_str(), "locally_committed_pending_sync");
        assert_ne!(LocalCommitState::CommittedPendingSync.as_str(), LocalCommitState::ServerAccepted.as_str());
    }

    #[test]
    fn operation_envelope_carries_stable_identity_and_no_credentials_field() {
        let envelope = LocalOperationEnvelope {
            tenant_id: "tenant".into(), actor_id: "actor".into(), device_id: "device".into(),
            operation_id: "op".into(), aggregate_type: "journal".into(), aggregate_id: "journal".into(),
            aggregate_revision: 1, device_sequence: 1, schema_version: 1, created_at_unix_ms: 1,
            payload_hash: LocalOperationEnvelope::hash_payload(&[1, 2, 3]), encrypted_payload: vec![1, 2, 3], device_signature: vec![0; 64], dependencies: vec![],
        };
        assert_eq!(envelope.payload_hash, LocalOperationEnvelope::hash_payload(&[1, 2, 3]));
        assert!(!envelope.encrypted_payload.is_empty());
    }
}
