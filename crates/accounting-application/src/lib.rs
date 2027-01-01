//! Application use cases and ports. No database, transport or UI dependencies.
pub mod context;
pub mod dto;
pub mod ports;
pub mod queries;
pub mod financial_queries;
pub mod party_queries;
pub mod commands;
pub mod offline_authorization;
#[rustfmt::skip]
pub mod offline;
pub mod offline_commands;

pub use context::{AuthenticatedContext, ContextError};
pub use dto::{
    AccountGroupDto, MoneyDto, TrialBalanceReportDto, TrialBalanceRowDto,
    BalanceSheetDto, ProfitAndLossDto, CashFlowSummaryDto, FinancialStatementsReportDto,
    ControlAccountSideDto, PartyBalanceDto, ReconciliationSourceLineDto, PartyAttributionReportDto, JournalPostingResultDto,
};
pub use ports::{AccountingReadRepository, PartyDirectoryReadRepository, LedgerRecord, RepositoryError, AuthorizationError, JournalPostingAuthorizer, JournalPostingTransaction, AccountingUnitOfWork, IdempotencyClaim, IdempotencyError, TenantIdentityRepository, BearerIdentityVerifier, VerifiedIdentity, AuthenticationError};
pub use queries::{AccountingQueries, ApplicationError, TrialBalanceRequest, TrialBalanceRequestError};
pub use financial_queries::FinancialStatementsRequest;
pub use party_queries::PartyAttributionRequest;
pub use commands::JournalCommands;
pub use offline_commands::{LocalJournalCommitError, LocalJournalCommitRequest, LocalJournalCommitResult, LocalJournalCommands};
pub use offline::{CentralSyncTransport, DeviceEnrollmentChallenge, DeviceEnrollmentRepository, DeviceEnrollmentRequest, EnrolledDevice, LocalAccountingStore, LocalCommitState, LocalOperationEnvelope, LocalOperationSigner, LocalOutboxItem, LocalPayloadProtector, LocalStoreError, SyncDisposition, SyncIngressRepository, SyncPullPage, SyncPushResult, SyncRunSummary, SynchronizationService};
pub use offline_authorization::{
    OfflineAuthorizationError, OfflineAuthorizationGrant, OfflineAuthorizationVerifier,
    OfflineGrantBinding, TrustedOfflineTime, VerifiedOfflineAuthorization,
};

pub mod sync_validation;

pub use sync_validation::{PendingSyncOperation, PayloadDecryptionError, SyncTerminalDecision, SyncValidationContext, SyncValidationError, SyncValidationRepository, SyncValidationService, SyncValidationSummary, TenantPayloadDecryptor};

pub mod offline_grants;

pub use offline_grants::{OfflineGrantClaims, OfflineGrantCommandError, OfflineGrantCommands, OfflineGrantRepository, OfflineGrantService, OfflineGrantSigner};
