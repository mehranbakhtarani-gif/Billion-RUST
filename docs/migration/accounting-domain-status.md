# Accounting Domain Migration Status

Last updated: 2027-01-01

> Offline architecture update: the former draft-only restriction is superseded by ADR-0007. Full offline local commits and multi-device synchronization are now accepted product requirements; implementation remains pending.

| Area | Status | Notes |
|---|---|---|
| Source review: journal primitives and integrity tests | Completed | Hesab2 accounting primitives and accounting integrity tests reviewed |
| Rust target crate scaffold | Implemented | `crates/accounting-domain` |
| Exact money representation | Implemented | `i128` fixed-scale; no floating point |
| Account chart model and hierarchy | Implemented | Typed account groups and hierarchy validation |
| Journal model and posting validation | Implemented | Stable party IDs; single currency per journal; no silent 10 IRR adjustment |
| Jalali date and fiscal-period lock | Implemented | Legacy 33-year leap rule; tests cover 1403/1404 |
| General ledger / trial balance | Implemented; CI passed | Opening/turnover/closing balances; explicit draft and closing policies |
| Financial statements | Implemented; CI passed | GL-driven balance sheet, P&L and cash/bank movement summary |
| Control-account party attribution report | Implemented; CI passed | AR/AP journal-line attribution by party ID; not an independent invoice/payment subledger |
| Presentation boundary | Architecture documented | UI remains replaceable; operational `ui-spec/` and screen inventory are future work |
| Target architecture and repository hygiene | Documented | Layer boundaries, no runtime demo data, file-removal criteria and technology selection principles |
| Application layer / use cases | Implemented; CI passed | Async read, party-directory, authorization and transaction ports; trial balance, financial statements, party attribution and atomic draft posting |
| API / Axum adapter | Initial read slice implemented; OIDC verifier tests and Clippy passed | Application-owned bearer identity verifier port, Axum trial-balance endpoint, tenant membership/permission resolution, public liveness and exact decimal-string money serialization; API runtime dependency remains Application only |
| Infrastructure / PostgreSQL and OIDC adapters | PostgreSQL adapter CI passed; OIDC verifier tests and Clippy passed | SQLx tenant-scoped persistence and authorization, plus provider-neutral OIDC discovery/JWT/JWKS verification with asymmetric algorithms, exact issuer/audience checks, startup JWKS warm-up and signing-key rotation |
| Server runtime composition | Implemented; PostgreSQL 17 CI passed | Composition root wires API, Application, PostgreSQL and OIDC; required environment configuration, readiness, liveness and graceful shutdown; no automatic migrations or sample data |
| Versioned PostgreSQL migrations | Implemented; PostgreSQL 17 CI passed | Embedded SQLx migrator, dedicated migration runner, `_sqlx_migrations` version/checksum tracking and repeat-run no-op check |
| Signed numeric boundaries | Implemented; PostgreSQL 17 CI passed | `Money::parse` and PostgreSQL numeric decoding cover full signed `i128`; `NUMERIC(39,0)` boundary round-trip integration coverage |
| Journal posting idempotency | Implemented; CI passed on prior slice | Required key, versioned SHA-256 fingerprint, transactional claim/response persistence, exact replay and key-reuse conflict; concurrent-request integration test included |
| Presentation implementation | Not started | UI specification and screen/component inventory precede implementation |

| Local-first Application contracts | Implemented; CI pending | Domain-validated offline journal commit, durable local draft/commit states, immutable signed operation envelopes, tenant/actor/device scoping, resumable push/pull contracts and grant-gated sync coordinator |
| SQLite offline persistence | Initial adapter implemented; CI pending | WAL-backed local revisions, atomic local aggregate + outbox commit, idempotent operation replay, draft persistence/read, device sequence allocation, pull cursor transaction and conflict-preserving revision history; end-to-end offline journal test added |
| Local payload encryption | Implemented; CI pending | AES-256-GCM authenticated payload encryption bound to tenant/device/operation; Argon2id per-device wrapping for tenant workspace DEK; no fallback cipher |
| Offline authorization verifier | Implemented; CI pending | Ed25519 signed grant verification, exact tenant/actor/device binding, command/permission/data-scope claims and expiry checks |
| Central device/sync API | Initial implementation; CI pending | OIDC-protected device enrollment challenge/proof/revocation, Ed25519-signed operation ingress, idempotent PostgreSQL inbox, pending-validation responses and accepted-only cursor pull |
| Offline / sync production integration | Not complete | Platform keystore/recovery, tenant-key delivery, grant issuance endpoint, server-side decrypt + Domain validation/acceptance worker, accepted-result production, retries/backoff, P2P/folder/cloud adapters, backup/restore and full failure-mode tests remain |

| Invoice, inventory, payroll | Not started | Separate migration slices |

## Known decisions

1. The legacy 10 IRR balancing tolerance is not carried into the new domain. Reconciliation differences are exact.
2. Legacy party display names must be mapped to stable party IDs by an application/migration adapter.
3. The application must supply the authoritative party-ID catalogue to distinguish unknown IDs from valid parties.
4. The control accounts are explicit configuration, not hardcoded account numbers.
5. The current party-attribution report reuses the GL journal population. It does not independently compare against invoices, receipts, payments or a separately persisted subsidiary ledger.
6. Multi-currency journals and exchange-rate valuation remain out of scope.
7. No runtime demo/sample business data is permitted. Synthetic values are allowed only in isolated automated tests.
8. The operating model is local-first, multi-user/multi-device: durable offline local commits on enrolled devices, with central PostgreSQL synchronization and acceptance (ADR-0007).
9. Axum + Tokio + SQLx are the selected Rust API/runtime/database integration technologies. Authentication provider and hosting remain undecided.
10. The API currently exposes liveness, readiness through the server composition root and a permission-protected trial-balance read. Generic OIDC JWT/JWKS verification and server runtime bootstrap exist; provider configuration, browser BFF/CSRF and sync/write endpoints remain open.

## Application async contract migration

- `AccountingReadRepository`, `PartyDirectoryReadRepository`, `JournalPostingAuthorizer`, `JournalPostingTransaction` and `AccountingUnitOfWork` now expose asynchronous contracts.
- Trial-balance, financial-statement, party-attribution and journal-posting use cases await those ports without depending on Tokio, Axum or SQLx.
- Posting now explicitly begins a transaction, validates and writes within it, commits on success and rolls back on command errors.
- The Infrastructure adapter implements rollback-on-drop as a final safety net, explicit commit/rollback, transaction-scoped advisory locks and authoritative reads inside the transaction.
- Application test fixtures remain isolated in `#[cfg(test)]`; no runtime or seed business records were added.

## PostgreSQL adapter slice

- Added `accounting-infrastructure` with SQLx/PostgreSQL and a `PgAccountingStore` implementing the Application read, party-directory, authorizer and unit-of-work ports.
- Every adapter transaction sets transaction-local `app.tenant_id`; IDs are validated as UUIDs and numeric amounts are decoded from text into exact `i128` values.
- Posting re-checks `journal.post` inside the transaction, uses transaction-scoped advisory locks for membership, role permissions, journal, chart and fiscal period, then writes posted state and an append-only audit event in the same transaction.
- Schema now explicitly stores `entry_kind`, accepts all Domain currency codes including `USDT`, limits scale to 0–9, and checks fiscal year against Jalali date.
- PostgreSQL 17 CI creates a dedicated LOGIN role with `NOSUPERUSER`, `NOBYPASSRLS`, `NOCREATEDB`, `NOCREATEROLE`, no table ownership and only the SELECT/INSERT/UPDATE privileges required by the adapter. The adapter uses transaction-scoped advisory locks for membership, role permissions, journal, chart and fiscal period instead of row-locking clauses that would require broader UPDATE privileges. The SQLx integration test connects as this role with a single pooled connection, checks tenant A/B chart isolation, checks unscoped queries see no tenant rows after transaction completion, and verifies tenant context is re-established correctly on pool reuse. The test also asserts the role cannot update membership, role permissions, chart, fiscal periods or journal lines, and cannot delete protected rows. All CI gates passed on commit `ebe3288da182f9d7cc372bff88b91050bc4d3503`, including formatting, workspace tests, Clippy, PostgreSQL migration/RLS, restricted-role verification and SQLx adapter integration. Versioned migration execution and full signed numeric boundary coverage passed PostgreSQL 17 CI on commit `ce7a488e5cc543b3003af30eabbb603586181900`. Production role provisioning/secret rotation remain open. No production seed data was added.

## Journal posting command boundary

- `JournalCommands::post_draft` accepts authenticated context, journal ID and a required idempotency key; it does not accept UI-supplied permissions or account/fiscal-period snapshots.
- The key is scoped by tenant, actor and versioned operation in PostgreSQL. Same-request retries replay the persisted `JournalPostingResultDto`; key reuse for another journal returns a conflict. The key claim, posted state, audit event and response are committed atomically.
- A required `JournalPostingAuthorizer` port checks the actor's posting permission.
- The transaction must acquire the documented advisory locks and re-read the journal, chart of accounts and fiscal period; Domain `validate_for_posting` enforces account, balance, currency/scale, party-dimension and period-lock rules before status changes to Posted.
- Duplicate posting is rejected. Invalid journals, authorization failures and persistence errors must not commit partial changes.
- Actor/timestamp audit is now written by the PostgreSQL adapter in the posting transaction. Approval workflow, draft creation/editing, reversal and period-close commands remain open work.


## Versioned migrations and numeric boundaries

- SQLx compile-time embedded migrations are executed by `cargo run -p accounting-infrastructure --bin migrate` using a migration-owner connection, not the restricted application role.
- CI executes the migration runner twice on a clean PostgreSQL 17 database and verifies a single successful `_sqlx_migrations` record, proving idempotent no-op behavior on the second run.
- Applied migration files are immutable; future schema changes require a new increasing version file.
- `Money::parse` now uses an unsigned intermediate so the full `i128::MIN` negative magnitude is representable; positive/negative overflow is rejected.
- SQLx numeric decoding remains exact text-to-`i128`. PostgreSQL 17 CI passed tests for both signed boundaries, adjacent overflow values and PostgreSQL `NUMERIC(39,0)` round trips.


## HTTP API boundary

- `crates/accounting-api` is a Presentation adapter and depends on Application contracts only at runtime; Domain is a test-only dependency. It does not depend on SQLx or PostgreSQL implementations.
- Application owns the provider-neutral `BearerIdentityVerifier` port; Infrastructure implements it as `OidcBearerVerifier`. The verifier performs OIDC discovery from trusted HTTPS configuration, exact issuer validation, asymmetric JWT signature verification, audience/expiry/optional-not-before checks, and five-minute JWKS caching with one forced refresh for unknown key IDs.
- Application owns `TenantIdentityRepository`; PostgreSQL resolves exact issuer + subject to an active local user and active tenant membership under transaction-local RLS scope, then reads current permission keys from the database.
- `GET /v1/tenants/{tenant_id}/reports/trial-balance` requires `ledger.trial_balance.read`. Draft and closing-entry inclusion are denied unless their additional permissions are present.
- `GET /health/live` is public and reports process liveness only; it is not a database readiness check.
- Monetary minor units are serialized as decimal strings, not JSON numbers, to preserve exact `i128` values in JavaScript clients.
- No identity vendor, issuer, audience or production secret is configured. The verifier accepts JWT-formatted access tokens only; opaque access tokens require a separate introspection adapter. Runtime listener/bootstrap, readiness, browser BFF/cookie flow, CSRF layer and write endpoints remain open. No production or sample business data was seeded.

## Server runtime and deployment

- `crates/accounting-server` is the composition root; it connects the restricted PostgreSQL runtime role, validates OIDC discovery and warms the JWKS cache before opening the Axum listener.
- `GET /health/live` and DB-backed `GET /health/ready` are available; Ctrl+C/SIGTERM trigger graceful shutdown.
- Startup configuration is environment-based; migrations remain separate and no sample or seed data is created.
- Full CI passed on head `2ff8f6d573a773fd906e13f044a6973860dd188b` in run [#53091298952](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53091298952): fmt, workspace tests, Clippy, PostgreSQL migration, restricted runtime-role checks and SQLx integration tests.


## Offline-first architecture and sync status

- Local-first contracts and SQLite persistence support durable local revisions, atomic aggregate-plus-outbox commits, idempotent replay, device sequence allocation and transactional pull-page application.
- Offline journal commit reuses Domain validation, serializes exact `i128` money as decimal strings, encrypts and signs the operation envelope, and atomically stores the local revision with its outbox item.
- Ciphertext format v2 includes an explicit tenant data-key ID. Local decrypt supports v1 compatibility and v2; new writes use v2. Argon2id per-device wrapping and Ed25519 device identities are implemented.
- Migration `0004_sync_validation_and_tenant_keys.sql` adds tenant-scoped KMS-wrapped key metadata and durable validation-job leases. Ingress inserts the pending job in the same transaction as the immutable sync receipt.
- Application validation use case decrypts through a port, strictly decodes the journal snapshot, checks operation/aggregate identity and payload limits, checks known parties, reloads server-side accounting context, and re-runs Domain posting invariants. Outcomes distinguish accepted draft, conflict, rejected and retryable.
- Infrastructure provides a KMS/HSM unwrap contract, an RLS-scoped PostgreSQL tenant-key metadata reader, and an AES-GCM decryptor keyed by the key ID embedded in the v2 envelope. Explicit key revocation is terminal; missing key metadata/provider outages remain retryable. A concrete cloud provider, production key metadata provisioning and device key-delivery endpoint are not implemented.
- `PgSyncValidationRepository` uses tenant-scoped SKIP LOCKED leases, accepted-dependency gating, current membership/device/permission checks, authoritative chart/fiscal/party reload, and a single transaction for initial central draft persistence, immutable terminal decision, accepted cursor and audit event.
- A SECURITY DEFINER scheduler function returns only tenant IDs with claimable jobs; PUBLIC execution is revoked and the isolated validator role alone receives EXECUTE. `PgSyncValidationTenantScheduler` and a reusable Tokio worker loop process tenant batches without granting cross-tenant table reads.
- The API runtime can enqueue pending jobs but cannot read validation jobs or tenant key metadata, update leases, or insert terminal decisions. The separate validator role receives only the worker-specific permissions verified by the PostgreSQL CI role test.
- The acceptance adapter currently supports only aggregate revision 1. Later revisions become conflicts until draft revision updates, immutable revision history and recovery semantics are implemented. The validation use case/repository and reusable worker loop are implemented, but they are not yet wired into a separately deployed worker process; pushes therefore remain pending until that worker is deployed and configured with a real KMS provider.
- Offline-grant renewal/revocation, trusted anti-clock-rollback time, platform secure-keystore integration, key delivery/recovery/rotation, encrypted backup/restore and dead-letter/operational worker supervision remain open. Initial server-side grant issuance, permission derivation, device binding and audit logging are implemented; production signing-key custody and rotation still require deployment work. Bounded exponential retry scheduling is implemented for leased validation jobs.
- P2P/WebRTC, local-folder, Supabase/cloud adapters, three-device mesh/relay, browser IndexedDB integration and their multi-device tests remain required for Hesab2 capability parity.
- Detailed protocol and acceptance criteria: [offline-first accounting and synchronization](../architecture/offline-first-accounting-and-sync.md) and [ADR-0007: server-readable tenant data keys](../architecture/adr/0007-server-readable-tenant-data-keys.md).

## Hesab2 feature parity baseline

- Added [Hesab2 Feature-Parity Inventory](./hesab2-feature-parity-matrix.md) after reviewing the source repository tree, workspace navigation, domain record types, accounting/service modules, storage/auth/sync modules, tests and the source roadmap.
- The inventory records the full capability families, source evidence, cross-cutting compatibility requirements and migration gates. It explicitly treats the inventory as a baseline, not as completed behavioral extraction.
- No source capability is approved for deletion, simplification or behavioral change. Each detailed feature slice must preserve legacy behavior unless the owner explicitly approves a documented difference.
- Offline storage, encrypted vault/backup, outbox/inbox synchronization, conflict resolution, peer-to-peer/local-folder modes and the three-device mesh are listed as required capabilities, not optional future simplifications.
