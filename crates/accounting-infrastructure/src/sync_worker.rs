//! Tenant scheduler and reusable validation-worker loop.
//! The cross-tenant database function returns tenant IDs only; all job/data access
//! remains inside the tenant-scoped repository and RLS boundary.
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use sqlx::PgPool;

use accounting_application::{
    ports::RepositoryError,
    sync_validation::{SyncValidationService, SyncValidationSummary},
};

use crate::{
    KmsBackedTenantPayloadDecryptor, KmsKeyUnwrapper, PgSyncValidationRepository,
    PgTenantDataKeyUnwrapper,
};

#[derive(Clone)]
pub struct PgSyncValidationTenantScheduler {
    pool: PgPool,
}

impl PgSyncValidationTenantScheduler {
    pub fn new(pool: PgPool) -> Self { Self { pool } }

    pub async fn ready_tenants(&self, limit: usize) -> Result<Vec<String>, RepositoryError> {
        let limit = i32::try_from(limit.clamp(1, 100))
            .map_err(|_| RepositoryError::new("invalid_scheduler_limit", "scheduler limit is invalid"))?;
        sqlx::query_scalar(
            "SELECT tenant_id::text FROM public.list_ready_sync_validation_tenants($1)"
        ).bind(limit)
         .fetch_all(&self.pool).await
         .map_err(|_| RepositoryError::new("scheduler_unavailable", "could not claim validation tenant schedule"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncValidationWorkerRun {
    pub tenants_considered: usize,
    pub summaries: Vec<(String, SyncValidationSummary)>,
    pub failures: Vec<(String, String)>,
}

pub struct PgSyncValidationWorker<K> {
    scheduler: PgSyncValidationTenantScheduler,
    service: SyncValidationService<
        PgSyncValidationRepository,
        KmsBackedTenantPayloadDecryptor<PgTenantDataKeyUnwrapper<K>>,
    >,
    worker_id: String,
    tenant_limit: usize,
    batch_limit: usize,
    lease_seconds: u32,
}

impl<K> PgSyncValidationWorker<K>
where
    K: KmsKeyUnwrapper + 'static,
{
    pub fn new(
        pool: PgPool,
        kms: K,
        worker_id: String,
        tenant_limit: usize,
        batch_limit: usize,
        lease_seconds: u32,
    ) -> Result<Self, RepositoryError> {
        if worker_id.trim().is_empty()
            || tenant_limit == 0 || tenant_limit > 100
            || batch_limit == 0 || batch_limit > 500
            || lease_seconds < 30 || lease_seconds > 900 {
            return Err(RepositoryError::new("invalid_worker_configuration", "validation worker limits are invalid"));
        }
        let scheduler = PgSyncValidationTenantScheduler::new(pool.clone());
        let repository = PgSyncValidationRepository::new(pool.clone());
        let key_provider = PgTenantDataKeyUnwrapper::new(pool, kms);
        let decryptor = KmsBackedTenantPayloadDecryptor::new(key_provider);
        let service = SyncValidationService::new(repository, decryptor);
        Ok(Self {
            scheduler,
            service,
            worker_id,
            tenant_limit,
            batch_limit,
            lease_seconds,
        })
    }

    pub async fn run_once(&self) -> Result<SyncValidationWorkerRun, RepositoryError> {
        let tenants = self.scheduler.ready_tenants(self.tenant_limit).await?;
        let mut report = SyncValidationWorkerRun {
            tenants_considered: tenants.len(),
            ..SyncValidationWorkerRun::default()
        };
        for tenant_id in tenants {
            match self.service.process_batch(
                &tenant_id, &self.worker_id, self.batch_limit, self.lease_seconds,
            ).await {
                Ok(summary) => report.summaries.push((tenant_id, summary)),
                Err(error) => report.failures.push((tenant_id, error.to_string())),
            }
        }
        Ok(report)
    }

    /// Runs until the host requests shutdown. The host supplies reporting so
    /// metrics/logging policy stays outside the accounting worker core.
    pub async fn run_until_shutdown<F>(
        &self,
        shutdown: Arc<AtomicBool>,
        poll_interval: Duration,
        mut on_report: F,
    ) -> Result<(), RepositoryError>
    where
        F: FnMut(SyncValidationWorkerRun),
    {
        let poll_interval = poll_interval
            .max(Duration::from_millis(100))
            .min(Duration::from_secs(60));
        while !shutdown.load(Ordering::Acquire) {
            let report = self.run_once().await?;
            on_report(report);
            tokio::time::sleep(poll_interval).await;
        }
        Ok(())
    }
}
