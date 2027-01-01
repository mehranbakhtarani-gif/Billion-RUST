# Authentication and Tenant Authorization Contract

This document defines the provider-neutral authentication boundary for Billion-RUST. The generic JWT/JWKS verifier adapter is implemented, but provider configuration, interactive sign-in and production bootstrap remain open. See [ADR-0006](../adr/0006-oidc-authentication-and-tenant-authorization.md).

## Trust boundaries

1. The identity provider authenticates the human identity.
2. The API authentication adapter validates the OIDC token/session and resolves the local user by issuer + subject.
3. Tenant selection is resolved server-side and checked against an active membership.
4. The authorization service reads current tenant-scoped permission keys from PostgreSQL.
5. Only then may trusted server code construct the Application `AuthenticatedContext`.
6. Application use cases accept that context; they do not accept tenant, actor, role or permission values from request DTOs.

## Request lifecycle

For a read request:
- Validate identity/session.
- Resolve local user and selected tenant.
- Verify active membership.
- Start a tenant-scoped database transaction or connection scope and set transaction-local RLS context.
- Evaluate the required permission and execute the read.

For journal posting:
- Perform a fast preflight authorization check if useful for early rejection.
- Begin the tenant-scoped transaction.
- Re-check active membership and `journal.post` permission inside that transaction.
- Lock and reload the journal, fiscal period and chart rows.
- Run Domain validation, persist Posted state and audit/idempotency records atomically.
- Commit; otherwise roll back.

## Security rules

- OIDC Authorization Code + PKCE for interactive browser authentication.
- Validate signature, issuer, audience, expiry, not-before and allowed signing algorithms against trusted provider metadata/JWKS.
- Use issuer + subject as identity; email is not a primary identity key.
- Do not trust client-provided tenant IDs, actor IDs, roles or permissions.
- Do not store bearer/refresh tokens in localStorage, IndexedDB, accounting records or audit metadata.
- Prefer Secure, HttpOnly, SameSite cookies for a browser BFF session and apply CSRF protection to state-changing requests.
- Use transaction-local tenant RLS context; the runtime DB role must not own protected tables or have BYPASSRLS.
- Treat missing, suspended and removed membership as denied.
- Keep provider secrets outside source control and outside application logs.

## Permission namespace

The initial permission-key vocabulary is:
- `journal.read`, `journal.create_draft`, `journal.update_draft`, `journal.post`, `journal.reverse`
- `account.read`, `account.manage`
- `party.read`, `party.manage`
- `ledger.trial_balance.read`, `ledger.closing.read`
- `financial_statement.read`
- `journal.read_drafts`
- `tenant.members.manage`, `tenant.roles.manage`

This is a candidate vocabulary, not yet a default role matrix. Role templates and separation-of-duties constraints require a separate review of actual company workflows.

## Current implementation status

- PostgreSQL identity mapping and tenant membership tables exist in the schema migration.
- Application `AuthenticatedContext` exists and is required by read and posting use cases.
- Posting authorization is checked before transaction start and rechecked through the transaction port before the journal is loaded/changed.
- Application owns the provider-neutral `BearerIdentityVerifier` port; Infrastructure implements it with `OidcBearerVerifier`. The verifier discovers trusted OIDC metadata at startup, checks exact issuer and HTTPS JWKS endpoint, verifies JWT access-token signatures with asymmetric keys, enforces issuer/audience/expiry and optional not-before, and refreshes JWKS once when an unknown `kid` indicates key rotation. No provider vendor is selected.
- The API resolves an active local identity and tenant membership through the Application-owned `TenantIdentityRepository` port. The PostgreSQL adapter implements this lookup under transaction-local tenant RLS context and reads current permission keys from PostgreSQL. The restricted runtime role is granted only the OIDC mapping columns (`id`, `identity_issuer`, `identity_subject`) on `app_users`; profile fields remain inaccessible unless a later use case requires them.
- The initial protected endpoint is `GET /v1/tenants/{tenant_id}/reports/trial-balance`. It requires `ledger.trial_balance.read`; optional drafts and closing entries require separate permissions.
- `OidcBearerVerifier` is implemented and unit-tested, but it is not wired into a production listener/bootstrap and no provider configuration is selected. It supports JWT-formatted access tokens only; opaque access tokens require provider introspection and are intentionally rejected. Discovery/JWKS requests require HTTPS, disable redirects, use bounded response sizes and a five-second timeout. JWKS is cached for five minutes and refreshed once on an unknown key ID. Liveness is public at `/health/live`; readiness, browser BFF cookie sessions, CSRF handling and deployment secret configuration remain open.
- API amount serialization represents `i128` minor units as decimal strings to avoid JavaScript IEEE-754 precision loss.
- The current API has no write route; journal posting remains an Application command and must not be exposed until request schema, idempotency-header policy, CSRF/session mode and end-to-end authorization tests are completed.
