# Offline-First Accounting and Synchronization

## Product requirement

Billion-RUST must remain fully usable when the internet or central server is unavailable. Offline is a normal operating mode, not a temporary draft-only mode. Users must be able to open locally available company data, create and edit permitted records, validate and locally commit accounting journals, inspect locally computed reports, and continue supported workflows without a network request.

The product remains multi-user and multi-device. Each device has a durable local store and can operate independently for a bounded or unbounded period according to its locally available data and authorization policy. When connectivity returns, devices synchronize with the central service.

"Locally committed" and "centrally accepted" are distinct states. The UI and reports must never imply that an offline journal has been accepted by the central ledger until the server confirms it.

## Architecture decision

Adopt a local-first, append-oriented architecture with one local accounting store per device and a central synchronization service:

- Rust Domain remains the single implementation of accounting invariants and calculations. It must be reusable by the server and local client without depending on networking, UI or a particular database.
- Application use cases are transport-independent. Local commands execute against the local repository and local transaction boundary; synchronization commands communicate with the central service through explicit ports.
- Each device has a durable local store implemented for the product's confirmed PWA target. IndexedDB is the primary browser database, with transactional revision + outbox writes; WebCrypto protects sensitive records and metadata. Browser quota, eviction, private-browsing restrictions and user-cleared storage must be handled explicitly and validated on supported browsers. The current SQLite adapter is not the PWA store and must not be wired into browser runtime.
- The central PostgreSQL service stores synchronized records, enforces tenant authorization, assigns centrally authoritative metadata and provides cross-device reconciliation.
- The UI is replaceable and is not the owner of local persistence, sync protocol or accounting rules.
- No online call is required to complete an allowed local workflow. Network-dependent actions must be clearly identified and deferred rather than blocking unrelated offline work.

## Local accounting transaction

A device may locally commit a journal only after running the same Domain validation used by the server against its locally available chart of accounts, fiscal-period policy and authorization capability.

A local commit is durable and atomic in the device database. It creates an immutable local journal revision and an outbox operation in the same local transaction. A crash must not leave a journal committed without its corresponding outbox record, or an outbox record for a journal that did not commit.

Local journal state is explicit:

- local_draft: editable local draft.
- locally_committed_pending_sync: validated and durably committed on this device, awaiting server synchronization.
- sync_in_progress: submitted; outcome not yet known.
- server_accepted: accepted by the central service and assigned central metadata.
- conflict: requires an explicit user or authorized workflow decision.
- rejected: server rejected the operation; the local record and reason remain available for correction or escalation.

The user interface may call locally_committed_pending_sync "ثبت محلی / در انتظار همگام‌سازی", but must not show it as centrally Posted. Once accepted, the central record is immutable; corrections use separately authorized reversal/correction entries.

## Synchronization protocol

Use an idempotent, resumable push/pull protocol over authenticated transport:

1. Every device has a stable generated device_id; every local aggregate/revision and operation has a globally unique UUID.
2. Each device maintains a monotonically increasing local sequence for its own operations. The sequence is not a global ordering authority.
3. The outbox stores immutable operation envelopes: tenant, device, operation ID, aggregate ID, aggregate revision, schema version, actor identity, creation time, payload hash and dependencies. Credentials and bearer tokens are never stored in the outbox.
4. Push operations in dependency order. The server authenticates the current user/device, verifies active tenant membership and permission, validates schema/version and idempotency, then re-runs Domain invariants against authoritative server state.
5. The server first records an immutable pending-ingress receipt. A separate validator workload later appends exactly one immutable terminal decision (accepted, conflict or rejected); only accepted decisions receive an accepted-sequence cursor. The API runtime can read decisions but cannot insert them. Repeating the same operation ID and payload returns its current result; reusing the ID with a different payload is a hard conflict.
6. Pull changes using a durable server cursor. Apply each page transactionally and advance the cursor only after all records in that page are committed locally.
7. Retry transient failures with bounded exponential backoff and jitter. Never drop an outbox item silently. Expose retry, blocked, conflict and rejected counts to the user.
8. Keep an auditable mapping from local operation/revision IDs to central IDs and accepted versions.

The sync engine must tolerate process termination, device restart, duplicate delivery, out-of-order network responses, partial batches, clock skew and prolonged disconnection.

## Conflict and concurrency policy

Do not use last-write-wins or generic field-level merging for accounting journals.

- Drafts may use optimistic revision checks. A conflicting draft is preserved as separate revisions or a conflict copy; never silently overwrite another user's work.
- Locally committed journals are immutable events. A server conflict does not rewrite or delete the local record. It moves to conflict or rejected with a durable explanation and a resolution workflow.
- Posted/accepted journals are immutable. Corrections are new reversal/correction journals with explicit references and permissions.
- Reference/master data may use entity-specific merge rules only after each entity's invariants are documented. Account charts, fiscal periods, tax rules and permissions must not use blind last-write-wins.
- The server remains the authority for global uniqueness, central document numbering, period closure, cross-device authorization revocation and invariants that require seeing all devices' activity.

## Offline guarantees and limits

Offline operation cannot know about a change made on another disconnected device. Therefore the application must distinguish local validation from global validation.

- Local checks (balanced journal, valid local account references, supported currency/scale, local period policy, required fields) run offline.
- Global checks (a period closed elsewhere, a permission revoked elsewhere, duplicate business document on another device, shared stock/credit limit, globally unique number) are rechecked during sync.
- If a global check fails, preserve the local record and route it to an explicit conflict/reconciliation queue. Never silently discard it or mutate a previously accepted journal.
- Use globally unique UUIDs for technical identity. Human-facing document numbers must be explicitly provisional offline, or come from preallocated, tenant-scoped device ranges with server-enforced uniqueness. Do not pretend a locally generated sequential number is globally unique.
- If the business requires an action to be globally exclusive (for example, final approval, closing a fiscal period, or consuming a shared limited resource), that action requires connectivity or a server-issued, bounded capability/lease whose semantics are separately specified.

This design provides real offline usability and eventual synchronization; it does not promise that two disconnected devices can make mutually exclusive global decisions without a conflict. That limitation is fundamental to distributed systems and must be visible in product behavior.

## Identity, authorization and device security

OIDC sign-in normally requires connectivity. After a successful online sign-in, the device may establish a local unlock mechanism and cache a bounded offline authorization grant for a previously authenticated user and tenant.

- Offline grants are signed by the server, tenant-scoped, device-bound, permission-scoped, time-bounded and revocable on the next synchronization. They contain no access/refresh token.
- The grant defines allowed offline commands, maximum offline duration, data scope and whether local posting is permitted.
- Expired grants fail closed for protected mutations; read-only access may follow a separately configured policy. Do not silently extend a grant based only on the device clock.
- Recheck current membership and permissions on every sync request. Server revocation takes effect when the device reconnects; no disconnected device can learn about a revocation in real time.
- Encrypt local databases and backups at rest. Keep encryption keys in OS-protected keystores where available; support device lock, local session timeout, remote device revocation and secure local data deletion.
- Never store OIDC bearer or refresh tokens in IndexedDB, SQLite business tables, outbox payloads or logs.
- A shared device must isolate local user sessions and tenant data. Device enrollment and key recovery need a separate threat-model review.

## Local reports and data freshness

Reports may be calculated offline from the synchronized local snapshot plus local committed operations. Each report must expose its data watermark: last successful server sync time/cursor, pending local operation count and whether conflicts exist. Reports must not imply that they include activity from other disconnected devices.

A device may cache only the data needed for the user's authorized offline scope. Sensitive data access, retention, backup, export and logout cleanup require explicit policies.

## Technology assessment

- Rust remains appropriate for Domain invariants, sync envelope validation, deterministic reconciliation and local/server Application use cases.
- PostgreSQL remains appropriate for the central multi-user ledger and cross-device constraints.
- IndexedDB + WebCrypto is the accepted PWA storage direction; it is the primary local accounting store, not merely a cache/outbox adapter. Its durability limits must be mitigated through persistent-storage requests, quota/eviction handling, encrypted backup/restore and explicit recovery UX, then validated on the supported browser matrix.
- The existing SQLite/SQLx local-store crate is not the PWA runtime adapter. It may remain useful for tests or a future separately approved native client, but native desktop/mobile binaries are not current product targets.
- The installable PWA must cache its versioned application shell through a service worker and launch offline after initial installation; sensitive accounting records remain in the encrypted IndexedDB store, not the Cache API.

## Required acceptance tests

1. Create, validate and locally commit a balanced journal with all network access disabled.
2. Restart/crash the client between local transaction stages; prove journal and outbox atomicity.
3. Read ledger/trial-balance and financial reports offline and show the exact local data watermark.
4. Sync the same operation repeatedly and concurrently; prove exactly-once server effect through idempotent replay.
5. Interrupt push/pull mid-page and prove safe resume without lost or duplicated records.
6. Create conflicting revisions on two devices; prove both are preserved and neither is silently overwritten.
7. Commit locally while another device closes a period or changes permissions; prove server rejection/conflict is durable and clearly surfaced.
8. Verify device-scoped offline authorization, expiry, tenant isolation, logout, revocation-on-reconnect and encrypted local storage.
9. Verify no runtime sample/demo accounting data is installed.
10. Run all Domain invariants against both local and central adapters to prove behavioral parity.

## Delivery sequence

1. Define offline authorization capability and device enrollment contracts.
2. Introduce a local persistence port and PWA IndexedDB adapter with encrypted transactional outbox.
3. Move local journal create/edit/commit use cases to work without HTTP.
4. Add sync envelope, push/pull cursor, idempotency and reconciliation contracts.
5. Implement server sync endpoints and PostgreSQL acceptance/reconciliation transactions.
6. Add UI offline, pending, conflict, rejected and freshness states.
7. Add multi-device fault-injection and long-disconnection tests before production release.

## Legacy Hesab2 capability parity and secure reimplementation

The source review identifies the following existing behaviors that remain in scope and must not be silently removed:

- Durable browser vault with encrypted IndexedDB records, automatic authenticated snapshots, storage-health/quota visibility, persistent-storage capability checks and explicit recovery. Legacy localStorage mirror behavior is a parity reference only; do not reproduce plaintext key/data mirrors in the new PWA.
- A separate synchronization database with materialized records, immutable operation history, outbox, metadata, device identity, peer registry, and pairing challenges.
- Device-to-device synchronization over WebRTC DataChannel with manual QR/copy-paste offer/answer exchange, chunked transfer, duplicate detection, acknowledgements, and resumable user-visible status.
- Local-folder export/import, automatic backup scheduling, backup history, and backup restore without overwriting newer local revisions.
- Optional Supabase/cloud synchronization and backup history, including connection diagnostics, retries, and sync status.
- Hybrid Logical Clock metadata, soft-delete/tombstone history, operation deduplication, peer acknowledgements, and conflict reporting.
- The legacy UI has a three-device configuration. The new design uses enrolled UUID device identities and must support any authorized number of devices; labels and human-readable device codes are configuration, not hard-coded identity.

Security and correctness changes required during reimplementation:

- The legacy Supabase SQL enables permissive USING-true / WITH-CHECK-true policies. These are explicitly rejected; all cloud operations must pass authenticated tenant and device authorization and tenant-scoped RLS.
- The legacy vault has a non-AES fallback construction. It is not reused. The new local payload cipher uses AES-256-GCM with authenticated tenant/device/operation associated data and fails closed if a secure key is unavailable.
- Generic HLC field-level last-write-wins must never apply to journal entries, posted accounting records, account charts, fiscal periods, tax rules, permissions, stock quantities, or any aggregate whose invariants require domain-aware resolution. Preserve competing revisions and route them to an explicit conflict workflow.
- Legacy local-folder JSON backups are not accepted as the production security format. New backups must be authenticated and encrypted, versioned, integrity checked, and restored into an isolated staging transaction before activation.
- Legacy localStorage mirror and IndexedDB recovery behavior must be reviewed and reimplemented safely for the PWA; localStorage must not become a plaintext fallback or a second unprotected source of truth.

## Offline grant issuance endpoint

The server exposes `POST /v1/tenants/{tenant_id}/devices/{device_id}/offline-grant` only when the server signing key is configured. The caller must authenticate with OIDC; the target device must be enrolled and active; the current tenant role must include `offline.grant.issue` and `journal.create_draft`. The API does not accept privilege, command or data-scope claims from the client. The repository derives the journal local-commit capability from current permissions, optionally includes `sync.push` and `sync.pull`, signs a device-bound grant, rechecks those permissions and device state, and records the issuance in the tenant audit log before returning it.

Server configuration:
- `OFFLINE_GRANT_SIGNING_KEY_ID`: active Ed25519 signing-key identifier.
- `OFFLINE_GRANT_SIGNING_KEY_HEX`: 32-byte signing seed as exactly 64 hexadecimal characters; provide through a secret manager, never commit it.
- `OFFLINE_GRANT_MAX_LIFETIME_SECONDS`: optional maximum lifetime, default 604800 seconds and capped at 30 days.

If the signing key is not configured, the grant endpoint is not mounted. Signing-key rotation, KMS-backed signing-key custody and trusted anti-clock-rollback verification on disconnected devices remain deployment/security work.

## Central decryption and key authority

The server-side acceptance path requires a tenant DEK that is decryptable by a narrowly scoped validation worker. The current device passcode-wrapped DEK is a local unlock envelope only; it does not grant the server decryption capability. The selected KMS-backed key authority, device delivery, key versioning, rotation, and threat-model consequences are specified in [ADR-0007](adr/0007-server-readable-tenant-data-keys.md). Until that lifecycle and the validation worker are implemented, the inbox remains pending_validation and no accepted cursor is advanced.

## Implementation status of offline / sync / security work

Implemented in the target branch:
- Application-owned local-first operation and synchronization contracts, including explicit local/central states, immutable operation envelopes, push/pull cursors, result dispositions, and a transport-independent coordinator.
- Domain-validated offline journal commit use case: validates against the shared Rust Domain and local chart/period inputs, serializes exact i128 amounts as decimal strings, encrypts the snapshot, allocates a device sequence, signs the envelope and atomically persists aggregate + outbox.
- SQLite local-store adapter with atomic aggregate-revision + outbox commits, idempotent same-operation replay, monotonic revision checks, append-only revision rows, transactional pull-page application, and durable cursor advancement.
- AES-256-GCM format v2 ciphertext envelopes carry a bounded key identifier, nonce and authenticated tenant/device/operation context. The local decryptor retains format-v1 read compatibility; new writes use v2.
- Argon2id-derived per-device keys wrap the tenant workspace DEK. Ed25519 device identity, canonical operation signatures, encrypted private-key sealing, and proof-of-possession enrollment/revocation endpoints are implemented.
- Application server-validation use case strictly decodes journal snapshots, checks aggregate identity/state and payload bounds, verifies known party references, re-runs Domain posting invariants against server-loaded chart/fiscal policy, and distinguishes accepted drafts, conflicts, rejections and retryable key/provider failures.
- Infrastructure defines a KMS/HSM unwrap port, an RLS-scoped PostgreSQL tenant-key metadata reader, and an AES-GCM decryptor that resolves the key ID from the ciphertext header. Explicitly revoked keys are terminally rejected; missing keys/provider outages remain retryable. No provider-specific KMS implementation or production key-delivery endpoint is configured.
- PostgreSQL now has tenant key metadata, immutable ingress receipts, immutable terminal decisions, durable per-tenant validation leases, accepted-only pull cursors and tenant RLS. API ingress enqueues a validation job in the same transaction as the pending receipt.
- A dedicated PostgreSQL validation repository claims tenant-scoped jobs with SKIP LOCKED leases, waits for terminal dependency outcomes, proceeds only when prerequisites are accepted, propagates rejected/conflicted prerequisites as terminal rejection, re-checks active membership/device permission, reloads authoritative chart/fiscal/party data, re-runs Domain validation, and persists an initial central journal draft + immutable decision + audit event atomically. It never posts the journal.
- A narrowly scoped SECURITY DEFINER scheduler function returns only tenant IDs with currently claimable jobs; PUBLIC execution is revoked and CI grants execution only to the validator role. A reusable Tokio worker runtime polls this scheduler, processes tenant batches and reports per-tenant failures to the host.
- API runtime and validation-worker database permissions are separated in CI role checks. Device enrollment/revocation and sync ingress/terminal decisions are audited.

Still required before these three layers can be declared complete:
- A concrete KMS/HSM provider adapter using workload identity, tenant-key metadata provisioning, key-delivery endpoint, rotation/re-encryption workflow, recovery and key revocation operations. The current decryptor is a provider-neutral adapter, not a production cloud KMS connection.
- A separately deployed and supervised validation worker executable and deployment, lease renewal, dead-letter handling, operational metrics and alerts. The tenant scheduler and reusable worker loop now exist, and durable bounded exponential retry scheduling is implemented, but no KMS-backed worker process is yet wired into the running deployment.
- The current PostgreSQL acceptance adapter deliberately accepts only the first aggregate revision. Subsequent revisions return conflict until an explicit, audited draft-revision update protocol and full revision history are implemented. Dependency cycles and missing-dependency expiry also need handling.
- Offline-grant renewal/revocation, trusted anti-clock-rollback time, device key recovery and platform secure-keystore integration. Initial issuance endpoint and server-side audit are implemented; production signing-key custody/rotation still require deployment work.
- Encrypted backup/restore, production browser IndexedDB + WebCrypto adapter, PWA service-worker offline shell, P2P/WebRTC, local-folder export/import, Supabase/cloud adapters, three-device mesh/relay, peer ACKs and their full multi-device acceptance tests.
- Full crash-recovery, prolonged-offline, device-loss, authorization-expiry, replay/tamper, cross-tenant isolation, key-rotation and multi-device concurrency test coverage.

The first implementation slice is a foundation, not a declaration that all offline and sync behavior is production-complete. Existing Hesab2 capabilities remain in the parity inventory until each has source-backed behavioral tests and a corresponding target implementation.

### Device identity and key lifecycle

Each enrolled device uses a random UUID and an Ed25519 signing keypair. The private key is encrypted under the tenant workspace DEK with AES-256-GCM and tenant/device-bound associated data; the server stores only the public key. Every immutable operation envelope is signed over its tenant, actor, device, operation and aggregate identifiers, revision, device sequence, schema version, timestamp, payload hash, encrypted-payload digest and dependency list. The receiver must verify the signature against the enrolled, non-revoked device key before accepting an envelope.

The tenant workspace DEK is generated with a cryptographically secure random source. Per-device copies are wrapped using Argon2id-derived AES-256-GCM keys, with a random salt and nonce and a tenant/device binding. Persian and Arabic decimal digits are normalized in passcodes; insecure crypto fallbacks are forbidden. The current code provides key generation, wrapping, unwrapping and device-key sealing primitives. Production platform keystore integration, enrollment challenge endpoints, revocation endpoints, recovery-key workflow and key rotation are not yet complete.

Offline grants are signed by the server with Ed25519. The issuer caps grant lifetime and must derive permissions and data scopes from current server-side membership. A device verifies the signature, tenant/actor/device binding, command allowlist and validity interval before protected offline mutations. Reconnection always revalidates current membership, device status and permissions.
