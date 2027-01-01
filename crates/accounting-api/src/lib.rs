//! Axum HTTP adapter with a provider-neutral authentication boundary.
use std::sync::Arc;
use accounting_application::{
 dto::{AccountGroupDto, MoneyDto, TrialBalanceReportDto},
 ports::{BearerIdentityVerifier, AuthenticationError, TenantIdentityRepository, RepositoryError},
 offline::{DeviceEnrollmentChallenge, DeviceEnrollmentRepository, DeviceEnrollmentRequest, EnrolledDevice, LocalOperationEnvelope, SyncIngressRepository, SyncPullPage, SyncPushResult},
 offline_authorization::OfflineAuthorizationGrant,
 offline_grants::{OfflineGrantCommandError, OfflineGrantService},
 queries::{AccountingQueries, ApplicationError, TrialBalanceRequest},
 AccountingReadRepository,
};
use axum::{
 extract::{Path, Query, State}, http::{header, HeaderMap, StatusCode},
 response::{IntoResponse, Response}, routing::{delete, get, post}, Json, Router,
};
use serde::{Deserialize, Serialize};

pub struct ApiState<R> {
 queries: AccountingQueries<R>,
 authenticator: Arc<dyn BearerIdentityVerifier>,
 tenant_identity: Arc<dyn TenantIdentityRepository>,
}
impl<R> ApiState<R> {
 pub fn new(queries:AccountingQueries<R>,authenticator:Arc<dyn BearerIdentityVerifier>,tenant_identity:Arc<dyn TenantIdentityRepository>)->Self {
  Self { queries, authenticator, tenant_identity }
 }
}


pub struct SyncApiState {
    authenticator: Arc<dyn BearerIdentityVerifier>,
    tenant_identity: Arc<dyn TenantIdentityRepository>,
    sync_repository: Arc<dyn SyncIngressRepository>,
    device_repository: Arc<dyn DeviceEnrollmentRepository>,
}

impl SyncApiState {
    pub fn new(
        authenticator: Arc<dyn BearerIdentityVerifier>,
        tenant_identity: Arc<dyn TenantIdentityRepository>,
        sync_repository: Arc<dyn SyncIngressRepository>,
        device_repository: Arc<dyn DeviceEnrollmentRepository>,
    ) -> Self {
        Self { authenticator, tenant_identity, sync_repository, device_repository }
    }
}

pub struct OfflineGrantApiState {
    authenticator: Arc<dyn BearerIdentityVerifier>,
    tenant_identity: Arc<dyn TenantIdentityRepository>,
    grant_service: Arc<dyn OfflineGrantService>,
}

impl OfflineGrantApiState {
    pub fn new(
        authenticator: Arc<dyn BearerIdentityVerifier>,
        tenant_identity: Arc<dyn TenantIdentityRepository>,
        grant_service: Arc<dyn OfflineGrantService>,
    ) -> Self {
        Self { authenticator, tenant_identity, grant_service }
    }
}

/// Issues a short-lived signed capability for one actively enrolled device.
/// The grant claims are derived from current server-side membership permissions.
pub fn offline_grant_router(state: Arc<OfflineGrantApiState>) -> Router {
    Router::new()
        .route("/v1/tenants/:tenant_id/devices/:device_id/offline-grant", post(issue_offline_grant))
        .with_state(state)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueOfflineGrantRequest {
    requested_lifetime_seconds: Option<u64>,
}

async fn issue_offline_grant(
    State(state): State<Arc<OfflineGrantApiState>>,
    Path((tenant_id, device_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<IssueOfflineGrantRequest>,
) -> Result<Json<OfflineAuthorizationGrant>, ApiError> {
    let token = bearer_token(&headers)?;
    let identity = state.authenticator.authenticate_bearer(token).await.map_err(|error| match error {
        AuthenticationError::InvalidCredential => ApiError::unauthorized(),
        AuthenticationError::VerifierUnavailable => ApiError::unavailable(),
    })?;
    let context = state.tenant_identity.resolve_active_membership(
        identity.issuer(), identity.subject(), &tenant_id,
    ).await.map_err(|_| ApiError::internal())?
        .ok_or_else(ApiError::forbidden)?;
    let lifetime = request.requested_lifetime_seconds.unwrap_or(7 * 24 * 60 * 60);
    let grant = state.grant_service.issue(&context, &device_id, lifetime).await
        .map_err(|error| match error {
            OfflineGrantCommandError::Forbidden => ApiError::forbidden(),
            OfflineGrantCommandError::InvalidRequest => ApiError::bad_request("invalid_offline_grant_request"),
            OfflineGrantCommandError::Repository(repository_error) => ApiError::from_repository(repository_error),
            OfflineGrantCommandError::Signing(accounting_application::offline_authorization::OfflineAuthorizationError::InvalidGrant) =>
                ApiError::bad_request("invalid_offline_grant_request"),
            OfflineGrantCommandError::Signing(_) => ApiError::internal(),
        })?;
    Ok(Json(grant))
}

/// Authenticated device synchronization endpoints. Incoming operations remain
/// pending validation until the server applies the matching Domain use case.
pub fn sync_router(state: Arc<SyncApiState>) -> Router {
    Router::new()
        .route("/v1/tenants/:tenant_id/sync/devices/:device_id/operations", post(sync_push).get(sync_pull))
        .route("/v1/tenants/:tenant_id/devices/challenges", post(create_device_challenge))
        .route("/v1/tenants/:tenant_id/devices", post(complete_device_enrollment))
        .route("/v1/tenants/:tenant_id/devices/:device_id", delete(revoke_device))
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(state)
}

async fn authenticate_sync_context(
    state: &SyncApiState,
    tenant_id: &str,
    headers: &HeaderMap,
) -> Result<accounting_application::context::AuthenticatedContext, ApiError> {
    let token = bearer_token(headers)?;
    let identity = state.authenticator.authenticate_bearer(token).await.map_err(|error| match error {
        AuthenticationError::InvalidCredential => ApiError::unauthorized(),
        AuthenticationError::VerifierUnavailable => ApiError::unavailable(),
    })?;
    state.tenant_identity.resolve_active_membership(identity.issuer(), identity.subject(), tenant_id)
        .await.map_err(|_| ApiError::internal())?
        .ok_or_else(ApiError::forbidden)
}


#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateDeviceChallengeRequest {
    device_id: String,
}

async fn create_device_challenge(
    State(state): State<Arc<SyncApiState>>,
    Path(tenant_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<CreateDeviceChallengeRequest>,
) -> Result<Json<DeviceEnrollmentChallenge>, ApiError> {
    let context = authenticate_sync_context(&state, &tenant_id, &headers).await?;
    if !state.tenant_identity.has_permission(&context, "device.enroll").await.map_err(|_| ApiError::internal())? {
        return Err(ApiError::forbidden());
    }
    let challenge = state.device_repository.create_challenge(&context, &request.device_id).await
        .map_err(ApiError::from_repository)?;
    Ok(Json(challenge))
}

async fn complete_device_enrollment(
    State(state): State<Arc<SyncApiState>>,
    Path(tenant_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<DeviceEnrollmentRequest>,
) -> Result<Json<EnrolledDevice>, ApiError> {
    let context = authenticate_sync_context(&state, &tenant_id, &headers).await?;
    if !state.tenant_identity.has_permission(&context, "device.enroll").await.map_err(|_| ApiError::internal())? {
        return Err(ApiError::forbidden());
    }
    let enrolled = state.device_repository.complete_enrollment(&context, &request).await
        .map_err(ApiError::from_repository)?;
    Ok(Json(enrolled))
}

async fn revoke_device(
    State(state): State<Arc<SyncApiState>>,
    Path((tenant_id, device_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let context = authenticate_sync_context(&state, &tenant_id, &headers).await?;
    if !state.tenant_identity.has_permission(&context, "device.revoke").await.map_err(|_| ApiError::internal())? {
        return Err(ApiError::forbidden());
    }
    state.device_repository.revoke_device(&context, &device_id).await
        .map_err(ApiError::from_repository)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sync_push(
    State(state): State<Arc<SyncApiState>>,
    Path((tenant_id, device_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(operation): Json<LocalOperationEnvelope>,
) -> Result<Json<SyncPushResult>, ApiError> {
    let context = authenticate_sync_context(&state, &tenant_id, &headers).await?;
    if operation.device_id != device_id { return Err(ApiError::bad_request("device_id_mismatch")); }
    if !state.tenant_identity.has_permission(&context, "sync.push").await.map_err(|_| ApiError::internal())? {
        return Err(ApiError::forbidden());
    }
    let result = state.sync_repository.receive_operation(&context, &operation).await
        .map_err(ApiError::from_repository)?;
    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncPullParams {
    cursor: Option<String>,
    limit: Option<usize>,
}

async fn sync_pull(
    State(state): State<Arc<SyncApiState>>,
    Path((tenant_id, device_id)): Path<(String, String)>,
    headers: HeaderMap,
    Query(params): Query<SyncPullParams>,
) -> Result<Json<SyncPullPage>, ApiError> {
    let context = authenticate_sync_context(&state, &tenant_id, &headers).await?;
    if !state.tenant_identity.has_permission(&context, "sync.pull").await.map_err(|_| ApiError::internal())? {
        return Err(ApiError::forbidden());
    }
    let limit = params.limit.unwrap_or(200);
    let page = state.sync_repository.pull_accepted(&context, &device_id, params.cursor.as_deref(), limit)
        .await.map_err(ApiError::from_repository)?;
    Ok(Json(page))
}

/// Public liveness plus tenant-scoped reporting endpoints.
pub fn router<R>(state:Arc<ApiState<R>>)->Router where R:AccountingReadRepository+'static {
 Router::new()
  .route("/health/live",get(liveness))
  .route("/v1/tenants/:tenant_id/reports/trial-balance",get(trial_balance::<R>))
  .with_state(state)
}
async fn liveness()->Json<serde_json::Value> { Json(serde_json::json!({"status":"live"})) }

#[derive(Debug,Deserialize)]
#[serde(deny_unknown_fields)]
struct TrialBalanceParams {
 date_from:String, date_to:String, currency:String, scale:Option<u8>,
 #[serde(default)] include_drafts:bool,
 #[serde(default)] include_closing_entries:bool,
}
async fn trial_balance<R>(
 State(state):State<Arc<ApiState<R>>>, Path(tenant_id):Path<String>,
 headers:HeaderMap, Query(params):Query<TrialBalanceParams>,
)->Result<Json<ApiTrialBalanceResponse>,ApiError> where R:AccountingReadRepository+'static {
 let token=bearer_token(&headers)?;
 let identity=state.authenticator.authenticate_bearer(token).await.map_err(|error|match error {
  AuthenticationError::InvalidCredential=>ApiError::unauthorized(),
  AuthenticationError::VerifierUnavailable=>ApiError::unavailable(),
 })?;
 let context=state.tenant_identity.resolve_active_membership(identity.issuer(),identity.subject(),&tenant_id)
  .await.map_err(|error| if error.code == "invalid_identifier" { ApiError::bad_request("invalid_tenant_id") } else { ApiError::internal() })?
  .ok_or_else(ApiError::forbidden)?;
 if !state.tenant_identity.has_permission(&context,"ledger.trial_balance.read").await.map_err(|_|ApiError::internal())? {
  return Err(ApiError::forbidden());
 }
 if params.include_drafts && !state.tenant_identity.has_permission(&context,"journal.read_drafts").await.map_err(|_|ApiError::internal())? {
  return Err(ApiError::forbidden());
 }
 if params.include_closing_entries && !state.tenant_identity.has_permission(&context,"ledger.closing.read").await.map_err(|_|ApiError::internal())? {
  return Err(ApiError::forbidden());
 }
 let mut request=TrialBalanceRequest::from_strings(&params.date_from,&params.date_to,&params.currency,params.scale)
  .map_err(|error|match error {
   accounting_application::TrialBalanceRequestError::InvalidDate=>ApiError::bad_request("invalid_date"),
   accounting_application::TrialBalanceRequestError::InvalidCurrency=>ApiError::bad_request("invalid_currency"),
   accounting_application::TrialBalanceRequestError::InvalidScale=>ApiError::bad_request("invalid_scale"),
  })?;
 request.include_drafts=params.include_drafts;
 request.include_closing_entries=params.include_closing_entries;
 let report=state.queries.trial_balance(&context,request).await.map_err(ApiError::from)?;
 Ok(Json(report.into()))
}
fn bearer_token(headers:&HeaderMap)->Result<&str,ApiError> {
 let value=headers.get(header::AUTHORIZATION).and_then(|v|v.to_str().ok()).ok_or_else(ApiError::unauthorized)?;
 let (scheme,token)=value.split_once(' ').ok_or_else(ApiError::unauthorized)?;
 if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() || token.trim()!=token || token.contains(char::is_whitespace) {
  return Err(ApiError::unauthorized());
 }
 Ok(token)
}

#[derive(Debug)]
struct ApiError { status:StatusCode, code:&'static str }
impl ApiError {
 fn unauthorized()->Self { Self{status:StatusCode::UNAUTHORIZED,code:"unauthorized"} }
 fn forbidden()->Self { Self{status:StatusCode::FORBIDDEN,code:"forbidden"} }
 fn unavailable()->Self { Self{status:StatusCode::SERVICE_UNAVAILABLE,code:"authentication_unavailable"} }
 fn internal()->Self { Self{status:StatusCode::INTERNAL_SERVER_ERROR,code:"internal_error"} }
 fn bad_request(code:&'static str)->Self { Self{status:StatusCode::BAD_REQUEST,code} }
 fn from_repository(error: RepositoryError) -> Self {
  match error.code.as_str() {
   "invalid_identifier" | "invalid_sync_cursor" | "invalid_sync_limit" | "invalid_sync_operation"
   | "invalid_device_enrollment" | "invalid_enrollment_challenge" | "invalid_enrollment_proof" => Self::bad_request("invalid_sync_request"),
   "forbidden" | "device_not_enrolled" | "invalid_device_signature" | "invalid_device_key"
   | "device_already_enrolled" => Self::forbidden(),
   _ => Self::internal(),
  }
 }
}
impl From<ApplicationError> for ApiError {
 fn from(error:ApplicationError)->Self {
  match error {
   ApplicationError::InvalidRequest(_)|ApplicationError::InvalidCommand{..}=>Self::bad_request("invalid_request"),
   ApplicationError::Authorization(_)=>Self::forbidden(),
   ApplicationError::JournalNotFound{..}=>Self{status:StatusCode::NOT_FOUND,code:"not_found"},
   ApplicationError::JournalAlreadyPosted{..}|ApplicationError::IdempotencyKeyConflict|ApplicationError::IdempotencyInProgress=>
    Self{status:StatusCode::CONFLICT,code:"conflict"},
   ApplicationError::PostingValidation(_)=>Self{status:StatusCode::UNPROCESSABLE_ENTITY,code:"validation_failed"},
   ApplicationError::Repository(_)|ApplicationError::Domain(_)|ApplicationError::FinancialStatements(_)|ApplicationError::PartyAttribution(_)=>Self::internal(),
  }
 }
}
#[derive(Serialize)]
struct ErrorEnvelope { error:ErrorDetail }
#[derive(Serialize)]
struct ErrorDetail { code:&'static str }
impl IntoResponse for ApiError {
 fn into_response(self)->Response {
  let mut response=(self.status,Json(ErrorEnvelope{error:ErrorDetail{code:self.code}})).into_response();
  if self.status==StatusCode::UNAUTHORIZED {
   response.headers_mut().insert(header::WWW_AUTHENTICATE,"Bearer".parse().expect("static WWW-Authenticate header is valid"));
  }
  response
 }
}

/// Integer minor units are decimal strings to avoid JavaScript IEEE-754 precision loss.
#[derive(Debug,Serialize)]
pub struct ApiMoney { pub minor_units:String, pub currency:String, pub scale:u8 }
impl From<MoneyDto> for ApiMoney {
 fn from(v:MoneyDto)->Self { Self{minor_units:v.minor_units.to_string(),currency:v.currency,scale:v.scale} }
}
#[derive(Debug,Serialize)]
pub struct ApiTrialBalanceRow {
 pub account_code:String, pub account_title:String, pub account_group:&'static str,
 pub opening_debit:ApiMoney, pub opening_credit:ApiMoney,
 pub turnover_debit:ApiMoney, pub turnover_credit:ApiMoney,
 pub closing_debit:ApiMoney, pub closing_credit:ApiMoney,
}
impl From<accounting_application::dto::TrialBalanceRowDto> for ApiTrialBalanceRow {
 fn from(v:accounting_application::dto::TrialBalanceRowDto)->Self {
  let account_group=match v.account_group {
   AccountGroupDto::Asset=>"asset",AccountGroupDto::Liability=>"liability",AccountGroupDto::Equity=>"equity",
   AccountGroupDto::Revenue=>"revenue",AccountGroupDto::Expense=>"expense",
  };
  Self {account_code:v.account_code,account_title:v.account_title,account_group,
   opening_debit:v.opening_debit.into(),opening_credit:v.opening_credit.into(),
   turnover_debit:v.turnover_debit.into(),turnover_credit:v.turnover_credit.into(),
   closing_debit:v.closing_debit.into(),closing_credit:v.closing_credit.into()}
 }
}
#[derive(Debug,Serialize)]
pub struct ApiTrialBalanceResponse {
 pub date_from:String,pub date_to:String,pub currency:String,pub scale:u8,
 pub rows:Vec<ApiTrialBalanceRow>,
 pub total_opening_debit:ApiMoney,pub total_opening_credit:ApiMoney,
 pub total_turnover_debit:ApiMoney,pub total_turnover_credit:ApiMoney,
 pub total_closing_debit:ApiMoney,pub total_closing_credit:ApiMoney,
}
impl From<TrialBalanceReportDto> for ApiTrialBalanceResponse {
 fn from(v:TrialBalanceReportDto)->Self {
  Self {date_from:v.date_from,date_to:v.date_to,currency:v.currency,scale:v.scale,
   rows:v.rows.into_iter().map(Into::into).collect(),
   total_opening_debit:v.total_opening_debit.into(),total_opening_credit:v.total_opening_credit.into(),
   total_turnover_debit:v.total_turnover_debit.into(),total_turnover_credit:v.total_turnover_credit.into(),
   total_closing_debit:v.total_closing_debit.into(),total_closing_credit:v.total_closing_credit.into()}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use async_trait::async_trait;
 use accounting_application::{context::AuthenticatedContext,ports::{LedgerRecord,RepositoryError,VerifiedIdentity},AccountingReadRepository};
 use accounting_domain::{account::ChartOfAccounts,date::JalaliDate};
 use axum::{body::Body,http::Request};
 use tower::ServiceExt;

 struct EmptyRepository;
 #[async_trait]
 impl AccountingReadRepository for EmptyRepository {
  async fn load_chart_of_accounts(&self,_:&AuthenticatedContext)->Result<ChartOfAccounts,RepositoryError> {
   ChartOfAccounts::new(Vec::new()).map_err(|e|RepositoryError::new("chart",format!("{e:?}")))
  }
  async fn load_ledger_records(&self,_:&AuthenticatedContext,_:JalaliDate,_:bool)->Result<Vec<LedgerRecord>,RepositoryError> { Ok(Vec::new()) }
 }
 struct RejectingAuthenticator;
 #[async_trait]
 impl BearerIdentityVerifier for RejectingAuthenticator {
  async fn authenticate_bearer(&self,_:&str)->Result<VerifiedIdentity,AuthenticationError> { Err(AuthenticationError::InvalidCredential) }
 }
 struct EmptyTenantIdentity;
 #[async_trait]
 impl TenantIdentityRepository for EmptyTenantIdentity {
  async fn resolve_active_membership(&self,_:&str,_:&str,_:&str)->Result<Option<AuthenticatedContext>,RepositoryError> { Ok(None) }
  async fn has_permission(&self,_:&AuthenticatedContext,_:&str)->Result<bool,RepositoryError> { Ok(false) }
 }
 struct AcceptingAuthenticator;
 #[async_trait]
 impl BearerIdentityVerifier for AcceptingAuthenticator {
  async fn authenticate_bearer(&self,token:&str)->Result<VerifiedIdentity,AuthenticationError> {
   if token=="test-token" { VerifiedIdentity::new("https://issuer.test","subject-1") }
   else { Err(AuthenticationError::InvalidCredential) }
  }
 }
 struct GrantingTenantIdentity;
 #[async_trait]
 impl TenantIdentityRepository for GrantingTenantIdentity {
  async fn resolve_active_membership(&self,issuer:&str,subject:&str,tenant:&str)->Result<Option<AuthenticatedContext>,RepositoryError> {
   if issuer=="https://issuer.test" && subject=="subject-1" {
    Ok(Some(AuthenticatedContext::new(tenant,"actor-1").unwrap()))
   } else { Ok(None) }
  }
  async fn has_permission(&self,_:&AuthenticatedContext,_:&str)->Result<bool,RepositoryError> { Ok(true) }
 }

 struct FakeSyncRepository;
 #[async_trait]
 impl SyncIngressRepository for FakeSyncRepository {
  async fn receive_operation(
   &self,_:&accounting_application::context::AuthenticatedContext,operation:&LocalOperationEnvelope,
  )->Result<SyncPushResult,RepositoryError>{
   Ok(SyncPushResult{operation_id:operation.operation_id.clone(),payload_hash:operation.payload_hash,
    disposition:accounting_application::offline::SyncDisposition::PendingValidation{server_sequence:1}})
  }
  async fn pull_accepted(
   &self,_:&accounting_application::context::AuthenticatedContext,_:&str,cursor:Option<&str>,_:usize,
  )->Result<SyncPullPage,RepositoryError>{
   Ok(SyncPullPage{records:vec![],next_cursor:Some(cursor.unwrap_or("0").to_owned()),has_more:false})
  }
 }
 struct FakeDeviceRepository;
 #[async_trait]
 impl DeviceEnrollmentRepository for FakeDeviceRepository {
  async fn create_challenge(
   &self,context:&accounting_application::context::AuthenticatedContext,device_id:&str,
  )->Result<DeviceEnrollmentChallenge,RepositoryError>{
   Ok(DeviceEnrollmentChallenge{challenge_id:"challenge-1".into(),tenant_id:context.tenant_id().into(),
    actor_id:context.actor_id().into(),device_id:device_id.into(),nonce:vec![1;32],expires_at_unix:2_000})
  }
  async fn complete_enrollment(
   &self,_:&accounting_application::context::AuthenticatedContext,request:&DeviceEnrollmentRequest,
  )->Result<EnrolledDevice,RepositoryError>{
   Ok(EnrolledDevice{device_id:request.device_id.clone(),label:request.label.clone(),enrolled_at_unix:1_000})
  }
  async fn revoke_device(
   &self,_:&accounting_application::context::AuthenticatedContext,_:&str,
  )->Result<(),RepositoryError>{Ok(())}
 }
 fn authorized_sync_test_router()->Router {
  sync_router(Arc::new(SyncApiState::new(
   Arc::new(AcceptingAuthenticator),Arc::new(GrantingTenantIdentity),
   Arc::new(FakeSyncRepository),Arc::new(FakeDeviceRepository),
  )))
 }
 #[tokio::test]
 async fn sync_push_requires_bearer_authentication() {
  let operation=LocalOperationEnvelope{
   tenant_id:"tenant-1".into(),actor_id:"actor-1".into(),device_id:"device-1".into(),
   operation_id:"operation-1".into(),aggregate_type:"journal".into(),aggregate_id:"journal-1".into(),
   aggregate_revision:1,device_sequence:1,schema_version:1,created_at_unix_ms:1,
   payload_hash:LocalOperationEnvelope::hash_payload(&[1]),encrypted_payload:vec![1],
   device_signature:vec![0;64],dependencies:vec![],
  };
  let body=serde_json::to_vec(&operation).unwrap();
  let response=sync_router(Arc::new(SyncApiState::new(
   Arc::new(RejectingAuthenticator),Arc::new(EmptyTenantIdentity),
   Arc::new(FakeSyncRepository),Arc::new(FakeDeviceRepository),
  ))).oneshot(Request::builder()
   .method("POST")
   .uri("/v1/tenants/tenant-1/sync/devices/device-1/operations")
   .header(header::CONTENT_TYPE,"application/json")
   .body(Body::from(body)).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::UNAUTHORIZED);
 }
 #[tokio::test]
 async fn sync_push_reports_pending_validation_not_central_acceptance() {
  let operation=LocalOperationEnvelope{
   tenant_id:"00000000-0000-0000-0000-000000000001".into(),actor_id:"actor-1".into(),
   device_id:"device-1".into(),operation_id:"00000000-0000-0000-0000-000000000002".into(),
   aggregate_type:"journal".into(),aggregate_id:"journal-1".into(),aggregate_revision:1,
   device_sequence:1,schema_version:1,created_at_unix_ms:1,
   payload_hash:LocalOperationEnvelope::hash_payload(&[1,2,3]),encrypted_payload:vec![1,2,3],
   device_signature:vec![0;64],dependencies:vec![],
  };
  let body=serde_json::to_vec(&operation).unwrap();
  let response=authorized_sync_test_router().oneshot(Request::builder()
   .method("POST")
   .uri("/v1/tenants/00000000-0000-0000-0000-000000000001/sync/devices/device-1/operations")
   .header(header::AUTHORIZATION,"Bearer test-token")
   .header(header::CONTENT_TYPE,"application/json")
   .body(Body::from(body)).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::OK);
  let bytes=axum::body::to_bytes(response.into_body(),usize::MAX).await.unwrap();
  let json:serde_json::Value=serde_json::from_slice(&bytes).unwrap();
  assert_eq!(json["disposition"]["PendingValidation"]["server_sequence"],1);
 }

 fn authorized_test_router()->Router {
  router(Arc::new(ApiState::new(
   AccountingQueries::new(EmptyRepository),Arc::new(AcceptingAuthenticator),Arc::new(GrantingTenantIdentity)
  )))
 }
 fn test_router()->Router {
  router(Arc::new(ApiState::new(AccountingQueries::new(EmptyRepository),Arc::new(RejectingAuthenticator),Arc::new(EmptyTenantIdentity))))
 }
 #[tokio::test]
 async fn liveness_is_public() {
  let response=test_router().oneshot(Request::builder().uri("/health/live").body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::OK);
 }
 #[tokio::test]
 async fn trial_balance_requires_bearer_authentication() {
  let response=test_router().oneshot(Request::builder()
   .uri("/v1/tenants/00000000-0000-0000-0000-000000000001/reports/trial-balance?date_from=1404%2F01%2F01&date_to=1404%2F12%2F29&currency=IRR")
   .body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::UNAUTHORIZED);
  assert_eq!(response.headers().get(header::WWW_AUTHENTICATE).unwrap(),"Bearer");
 }
 #[tokio::test]
 async fn authorized_trial_balance_returns_exact_decimal_string_amounts() {
  let response=authorized_test_router().oneshot(Request::builder()
   .uri("/v1/tenants/00000000-0000-0000-0000-000000000001/reports/trial-balance?date_from=1404%2F01%2F01&date_to=1404%2F12%2F29&currency=IRR")
   .header(header::AUTHORIZATION,"Bearer test-token")
   .body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::OK);
  let body=axum::body::to_bytes(response.into_body(),usize::MAX).await.unwrap();
  let json:serde_json::Value=serde_json::from_slice(&body).unwrap();
  assert_eq!(json["total_turnover_debit"]["minor_units"],"0");
  assert_eq!(json["currency"],"IRR");
 }

 #[test]
 fn api_money_serializes_i128_as_decimal_string() {
  let value=ApiMoney{minor_units:i128::MAX.to_string(),currency:"IRR".into(),scale:0};
  let json=serde_json::to_string(&value).unwrap();
  assert!(json.contains(&format!("\"minor_units\":\"{}\"",i128::MAX)));
 }
 #[test]
 fn verified_identity_rejects_empty_issuer_or_subject() {
  assert_eq!(VerifiedIdentity::new("","subject"),Err(AuthenticationError::InvalidCredential));
  assert_eq!(VerifiedIdentity::new("issuer"," "),Err(AuthenticationError::InvalidCredential));
 }
}
