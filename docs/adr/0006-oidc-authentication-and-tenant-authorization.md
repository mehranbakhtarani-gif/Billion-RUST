# ADR-0006: Provider-Neutral OIDC Authentication and Tenant Authorization

- Status: Accepted for the provider-neutral trust boundary; generic JWT/JWKS verifier implemented; provider selection and production bootstrap deferred
- Date: 2027-01-01
- Scope: identity boundary, tenant membership, permission evaluation and browser/API security

## Context

The service is multi-user and multi-tenant. A user may belong to more than one company, while accounting permissions are scoped to a specific tenant. Authentication must not be coupled to the accounting domain or to a particular identity vendor. Tenant IDs, actor IDs, roles and permissions supplied by a browser are untrusted input.

## Proposed decision

1. Use OpenID Connect (OIDC) Authorization Code flow with PKCE for interactive browser sign-in. Keep the identity provider replaceable; no vendor is selected by this ADR.
2. The API validates access-token signature using trusted issuer metadata/JWKS, allowed algorithms, exact issuer, intended audience, expiry and not-before claims. Key rotation is supported. Never accept unsigned tokens or derive identity from an unverified JWT payload.
3. Resolve the local user by the exact pair `(identity_issuer, identity_subject)`. Email address is profile/contact data, not a stable authorization key.
4. Resolve the selected tenant from a server-controlled route/resource identifier, then verify an active `tenant_memberships` row. The client may request a tenant selection but cannot assert membership or permissions.
5. Evaluate permission keys from the tenant's current role mapping on the server. Token role claims are not authoritative for accounting authorization.
6. Construct `AuthenticatedContext` only after token validation and membership verification. Do not expose a public constructor at the HTTP boundary to arbitrary request payloads.
7. For sensitive writes, re-check membership and permission inside the same database transaction that locks and posts the journal. This prevents a stale preflight authorization result from authorizing a later commit.
8. For browser clients, prefer a backend-for-frontend session using Secure, HttpOnly, SameSite cookies. Apply CSRF protection to state-changing requests. Do not persist access or refresh tokens in localStorage or IndexedDB.
9. Keep provider secrets and signing/verification configuration in deployment secret management. Do not store raw bearer tokens or refresh tokens in accounting tables or audit metadata.

## Authorization model

Permission keys are tenant-scoped, for example:

- `journal.read`
- `journal.create_draft`
- `journal.update_draft`
- `journal.post`
- `journal.reverse`
- `account.read`
- `account.manage`
- `party.read`
- `party.manage`
- `financial_statement.read`
- `tenant.members.manage`
- `tenant.roles.manage`

The initial role table is intentionally generic. Role names and default role templates should be defined only after the legacy workflow and required separation-of-duties rules are reviewed. A user may have one effective role per tenant in the initial schema; multiple roles or per-user permission overrides require an explicit later decision.

## Security and transaction requirements

- All tenant-scoped SQL runs after setting transaction-local tenant context from verified server state.
- The runtime database role must not own protected tables and must not have `BYPASSRLS`.
- Tenant context must use transaction-local settings (e.g. `SET LOCAL` / `set_config(..., true)`) so pooled connections cannot leak one tenant's scope into another request.
- Authorization queries must be performed under the same tenant scope and rechecked inside the write transaction.
- Missing, suspended or removed membership is denied by default.
- Permission changes should take effect on the next request/transaction; do not rely on long-lived role claims in tokens.
- Audit security events without recording credentials, bearer tokens, refresh tokens or unnecessary personal data.
- Rate-limit authentication callbacks and sensitive endpoints; use short-lived access tokens and provider-supported session revocation.

## Consequences and open decisions

This proposal does not select an OIDC vendor, hosting provider, MFA policy, session lifetime, account recovery process or invitation delivery provider. Those decisions require operational and cost requirements. The API authentication adapter and tenant authorization adapter must be tested separately from Domain. The Application transaction port includes an in-transaction posting authorization check; Infrastructure enforces it using authoritative membership and permission rows. Application owns a provider-neutral `BearerIdentityVerifier` port and Infrastructure implements `OidcBearerVerifier`. The adapter performs OIDC discovery against an explicitly configured HTTPS discovery URL, requires exact issuer match, accepts only asymmetric RSA/PSS/ECDSA signing algorithms, verifies `exp`, `iss`, `aud`, `sub` and optional `nbf`, and refreshes JWKS once for an unknown key ID. It rejects token-supplied key URLs, symmetric algorithms, ambiguous keys and non-signing JWKs. The verifier supports JWT-formatted access tokens only; opaque access tokens need a separately designed introspection adapter. No identity vendor, issuer, audience or production secret is configured. Browser BFF sessions, CSRF, listener/bootstrap, readiness and deployment wiring remain open.

## Acceptance tests for remaining production integration

- Reject invalid signature, issuer, audience, expiry, not-before and disallowed algorithm.
- Reject unknown issuer/subject mapping and inactive membership.
- Prove a user in tenant A cannot read or mutate tenant B data.
- Prove revoked membership or permission between preflight and transaction prevents posting.
- Prove a connection reused from the pool cannot retain a prior tenant's RLS context.
- Prove CSRF protection for cookie-authenticated state-changing routes.
- Prove token and secret material never appears in logs, audit metadata or database records.
