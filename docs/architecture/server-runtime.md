# Server Runtime and Deployment Contract

The `accounting-server` crate is the composition root. It wires the Axum API, Application use cases, PostgreSQL adapters and OIDC verifier; it contains no accounting rules.

## Required environment

| Variable | Required | Default / constraint |
|---|---|---|
| `DATABASE_URL` | Yes | PostgreSQL URL. Must use the restricted application role, not the migration owner. Production deployments must require database TLS. |
| `OIDC_ISSUER` | Yes | Exact issuer identifier expected in access tokens and discovery metadata. |
| `OIDC_AUDIENCE` | Yes | API resource audience; do not reuse the browser client ID. |
| `OIDC_DISCOVERY_URL` | Yes | Trusted HTTPS OIDC discovery URL. |
| `BIND_ADDR` | No | `0.0.0.0:8080` |
| `DATABASE_MAX_CONNECTIONS` | No | `10`; allowed range is 1–100. |
| `RUST_LOG` | No | `info` if unset. |

Values are supplied by the deployment environment or secret manager. Do not commit a populated `.env` file. The server does not print database URLs, tokens, or provider credentials.

## Startup and shutdown

1. Validate required configuration and pool size.
2. Connect using the restricted runtime database role and execute `SELECT 1`.
3. Fetch OIDC discovery metadata over HTTPS; require exact issuer match and an HTTPS JWKS URI.
4. Fetch and validate the initial JWKS before opening the listener. Startup fails closed if the database, discovery metadata or JWKS is unavailable.
5. Construct the PostgreSQL store, Application query service and Axum router.
6. Bind the configured address and serve requests.
7. On Ctrl+C or SIGTERM, stop accepting new connections and perform Axum graceful shutdown.

The server never runs schema migrations. Apply migrations separately with the migration-owner runner; never grant DDL or table ownership to the runtime role.

## Health endpoints

- `GET /health/live`: process liveness only; it does not check dependencies.
- `GET /health/ready`: executes `SELECT 1` using the runtime pool and returns 503 when PostgreSQL is unavailable. It does not continuously probe the identity provider; JWKS is loaded at startup and refreshed by the verifier as required.

## Security and deployment limitations

- The HTTP listener does not terminate TLS. Production traffic must reach it through a correctly configured TLS-terminating reverse proxy or gateway; the database connection must also use TLS.
- The API currently accepts bearer JWT access tokens only. Opaque access-token introspection is not implemented.
- Browser Authorization Code + PKCE, a BFF session, Secure/HttpOnly cookies, CSRF protection, CORS policy, rate limiting, security headers and deployment-specific secret provisioning remain future work.
- No journal write endpoint is exposed by this server.
- No demo, sample, seed or fabricated accounting records are created at startup.
