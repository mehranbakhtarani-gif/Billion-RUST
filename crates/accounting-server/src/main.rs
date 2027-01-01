use std::{env, net::SocketAddr, sync::Arc, time::Duration};

use accounting_api::{offline_grant_router, router, sync_router, ApiState, OfflineGrantApiState, SyncApiState};
use accounting_application::ports::{BearerIdentityVerifier, TenantIdentityRepository};
use accounting_application::{AccountingQueries, OfflineGrantCommands};
use accounting_infrastructure::{
    Ed25519OfflineGrantIssuer, Ed25519OfflineGrantSignerAdapter, OidcBearerVerifier,
    OidcVerifierConfig, PgAccountingStore, PgOfflineGrantRepository,
};
use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerError {
    Configuration,
    DatabaseUnavailable,
    IdentityProviderUnavailable,
    ListenerUnavailable,
    ServerFailure,
}

struct ServerConfig {
    bind_addr: SocketAddr,
    database_url: String,
    max_connections: u32,
    oidc: OidcVerifierConfig,
    offline_grant: Option<OfflineGrantConfig>,
}

struct OfflineGrantConfig {
    key_id: String,
    signing_key: Zeroizing<[u8; 32]>,
    max_lifetime_seconds: u64,
}

impl OfflineGrantConfig {
    fn from_env() -> Result<Option<Self>, ServerError> {
        let key_id = env::var("OFFLINE_GRANT_SIGNING_KEY_ID").ok();
        let key_hex = env::var("OFFLINE_GRANT_SIGNING_KEY_HEX").ok();
        let max_lifetime = env::var("OFFLINE_GRANT_MAX_LIFETIME_SECONDS").ok();
        match (key_id, key_hex) {
            (None, None) if max_lifetime.is_none() => Ok(None),
            (Some(key_id), Some(key_hex)) => {
                let key_id = non_empty(&key_id)?;
                let signing_key = parse_hex_key(&key_hex)?;
                let max_lifetime_seconds = max_lifetime
                    .as_deref().unwrap_or("604800")
                    .parse::<u64>().map_err(|_| ServerError::Configuration)?;
                if max_lifetime_seconds == 0 || max_lifetime_seconds > 30 * 24 * 60 * 60 {
                    return Err(ServerError::Configuration);
                }
                Ok(Some(Self { key_id, signing_key, max_lifetime_seconds }))
            }
            _ => Err(ServerError::Configuration),
        }
    }
}

fn parse_hex_key(value: &str) -> Result<Zeroizing<[u8; 32]>, ServerError> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ServerError::Configuration);
    }
    let mut key = [0u8; 32];
    for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let high = (pair[0] as char).to_digit(16).ok_or(ServerError::Configuration)?;
        let low = (pair[1] as char).to_digit(16).ok_or(ServerError::Configuration)?;
        key[index] = ((high << 4) | low) as u8;
    }
    Ok(Zeroizing::new(key))
}

impl ServerConfig {
    fn from_env() -> Result<Self, ServerError> {
        let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
        let max_connections = env::var("DATABASE_MAX_CONNECTIONS").unwrap_or_else(|_| "10".to_owned());
        let database_url = env::var("DATABASE_URL").map_err(|_| ServerError::Configuration)?;
        let issuer = env::var("OIDC_ISSUER").map_err(|_| ServerError::Configuration)?;
        let audience = env::var("OIDC_AUDIENCE").map_err(|_| ServerError::Configuration)?;
        let discovery_url = env::var("OIDC_DISCOVERY_URL").map_err(|_| ServerError::Configuration)?;
        let mut config = Self::from_values(&bind_addr, &database_url, &max_connections, &issuer, &audience, &discovery_url)?;
        config.offline_grant = OfflineGrantConfig::from_env()?;
        Ok(config)
    }

    fn from_values(
        bind_addr: &str,
        database_url: &str,
        max_connections: &str,
        issuer: &str,
        audience: &str,
        discovery_url: &str,
    ) -> Result<Self, ServerError> {
        let bind_addr = bind_addr.parse().map_err(|_| ServerError::Configuration)?;
        let database_url = non_empty(database_url)?;
        if !(database_url.starts_with("postgres://") || database_url.starts_with("postgresql://")) {
            return Err(ServerError::Configuration);
        }
        let max_connections = max_connections.parse::<u32>().map_err(|_| ServerError::Configuration)?;
        if !(1..=100).contains(&max_connections) {
            return Err(ServerError::Configuration);
        }
        let issuer = non_empty(issuer)?;
        let audience = non_empty(audience)?;
        let discovery_url = non_empty(discovery_url)?;
        Ok(Self {
            bind_addr,
            database_url,
            max_connections,
            oidc: OidcVerifierConfig::new(issuer, audience, discovery_url),
            offline_grant: None,
        })
    }
}

fn non_empty(value: &str) -> Result<String, ServerError> {
    let value = value.trim();
    if value.is_empty() {
        Err(ServerError::Configuration)
    } else {
        Ok(value.to_owned())
    }
}

#[tokio::main]
async fn main() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    if let Err(error) = run().await {
        // ServerError contains only fixed categories; credentials and tokens are never logged.
        tracing::error!(?error, "accounting server stopped");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), ServerError> {
    let config = ServerConfig::from_env()?;

    // This connection must use the restricted, non-owner runtime database role.
    // Schema migrations are applied separately by the migration-owner runner.
    let pool = PgPoolOptions::new()
        .max_connections(config.max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&config.database_url)
        .await
        .map_err(|_| ServerError::DatabaseUnavailable)?;
    sqlx::query("SELECT 1")
        .execute(&pool)
        .await
        .map_err(|_| ServerError::DatabaseUnavailable)?;

    // Fail closed: no listener is opened unless trusted OIDC discovery succeeds.
    let verifier = OidcBearerVerifier::discover(config.oidc)
        .await
        .map_err(|_| ServerError::IdentityProviderUnavailable)?;

    let store = PgAccountingStore::new(pool.clone());
    let authenticator: Arc<dyn BearerIdentityVerifier> = Arc::new(verifier);
    let tenant_identity: Arc<dyn TenantIdentityRepository> = Arc::new(store.clone());
    let api_state = Arc::new(ApiState::new(
        AccountingQueries::new(store.clone()),
        authenticator.clone(),
        tenant_identity.clone(),
    ));
    let sync_state = Arc::new(SyncApiState::new(
        authenticator.clone(),
        tenant_identity.clone(),
        Arc::new(store.clone()),
        Arc::new(store.clone()),
    ));
    let mut app = router(api_state).merge(sync_router(sync_state)).merge(readiness_router(pool.clone()));
    if let Some(grant_config) = config.offline_grant {
        let issuer = Ed25519OfflineGrantIssuer::new(
            grant_config.key_id,
            ed25519_dalek::SigningKey::from_bytes(&grant_config.signing_key),
            grant_config.max_lifetime_seconds,
        ).map_err(|_| ServerError::Configuration)?;
        let grant_commands = OfflineGrantCommands::new(
            PgOfflineGrantRepository::new(pool),
            Ed25519OfflineGrantSignerAdapter::new(issuer),
        );
        let grant_state = Arc::new(OfflineGrantApiState::new(
            authenticator,
            tenant_identity,
            Arc::new(grant_commands),
        ));
        app = app.merge(offline_grant_router(grant_state));
    }

    let listener = TcpListener::bind(config.bind_addr)
        .await
        .map_err(|_| ServerError::ListenerUnavailable)?;
    tracing::info!("accounting API listener started");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|_| ServerError::ServerFailure)
}

fn readiness_router(pool: PgPool) -> Router {
    Router::new()
        .route("/health/ready", get(readiness))
        .with_state(pool)
}

async fn readiness(State(pool): State<PgPool>) -> impl IntoResponse {
    match sqlx::query("SELECT 1").execute(&pool).await {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({"status":"ready"}))),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"status":"not_ready"})),
        ),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(unix)]
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    #[cfg(not(unix))]
    ctrl_c.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[test]
    fn server_configuration_requires_database_and_oidc_values() {
        let config = ServerConfig::from_values(
            "127.0.0.1:8080",
            "postgres://runtime:secret@localhost/billion",
            "12",
            "https://identity.example",
            "billion-api",
            "https://identity.example/.well-known/openid-configuration",
        )
        .unwrap();
        assert_eq!(config.bind_addr, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(config.max_connections, 12);

        assert!(matches!(
            ServerConfig::from_values("", "postgres://db", "10", "https://idp", "api", "https://idp/discovery"),
            Err(ServerError::Configuration)
        ));
        assert!(matches!(
            ServerConfig::from_values("127.0.0.1:8080", "postgres://db", "0", "https://idp", "api", "https://idp/discovery"),
            Err(ServerError::Configuration)
        ));
        assert!(matches!(
            ServerConfig::from_values("127.0.0.1:8080", "", "10", "https://idp", "api", "https://idp/discovery"),
            Err(ServerError::Configuration)
        ));
    }

    #[tokio::test]
    async fn readiness_returns_service_unavailable_when_pool_is_closed() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://runtime:secret@127.0.0.1:1/billion")
            .unwrap();
        pool.close().await;
        let response = readiness_router(pool)
            .oneshot(Request::builder().uri("/health/ready").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
