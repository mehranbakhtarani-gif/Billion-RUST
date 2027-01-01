# Infrastructure and Persistence Decision — Local-First Architecture

Last reviewed: 2027-01-01

## Product operating model

The product is a fully offline-capable, multi-user, multi-device company accounting system. Each enrolled device must support permitted accounting workflows without internet, including durable local journal commits and local reports. The central service synchronizes device operations and remains authoritative for cross-device uniqueness, current permissions, globally exclusive actions and centrally accepted history.

Local commit is not the same as central acceptance. The UI must show pending synchronization and conflicts clearly. Offline work must never be silently discarded or represented as centrally accepted before server acknowledgment.

## Legacy evidence from Hesab2

The existing application uses browser localStorage and IndexedDB vaults, a separate IndexedDB sync database with records/outbox/metadata, per-field Hybrid Logical Clock metadata, deterministic merge ordering, soft deletes, optional local-folder backup, Supabase sync and peer-to-peer sync. A server path also exists using Express, Firebase/local-session authentication and PostgreSQL via Drizzle. These are behavioral references only; old permissive Supabase RLS policies must not be copied.

## Selected architecture

- Rust Domain is shared by local and server execution paths and owns accounting invariants and calculations.
- Application use cases are transport-independent. Local commands use local repositories/transactions; synchronization uses explicit push/pull ports.
- SQLite is the preferred candidate for the durable per-device accounting store. Its transactional behavior, recovery, backup, locking, encryption and packaging must be validated before production selection.
- IndexedDB may be used as a browser cache/outbox adapter, but must not be the only durability layer for high-value accounting data until browser eviction, quota and recovery behavior are proven.
- A desktop-capable client (Tauri + replaceable web UI + Rust core + SQLite) is recommended for stronger offline durability. A PWA may be an additional client.
- PostgreSQL remains the central service store for accepted synchronized operations, tenant membership/permissions, cross-device uniqueness, global numbering and audit/reconciliation records.
- Axum/Tokio provide the server HTTP adapter; SQLx provides explicit asynchronous PostgreSQL access and versioned migrations.
- No application layer may assume that the network is available for local accounting workflows.

## Local commit and outbox invariants

- A local journal can be validated and committed offline using the same Rust Domain rules as the server against the device's locally available chart, period data and offline authorization grant.
- The local transaction writes the immutable journal revision and corresponding outbox operation atomically.
- Every device has a stable device ID. Operation and aggregate IDs are globally unique UUIDs; per-device sequence numbers provide local ordering only.
- The outbox is durable, resumable and idempotent. It never stores bearer/refresh tokens.
- A local commit remains locally_committed_pending_sync until the server confirms acceptance.
- Reports calculated offline show a data watermark, pending operation count and conflict status.

## Synchronization and accounting integrity

- Push uses immutable operation envelopes, schema versions, payload hashes, dependency ordering and stable idempotency keys.
- Pull uses a durable server cursor. Apply a page locally and advance the cursor in the same local transaction.
- Server acceptance authenticates the user/device, rechecks current tenant membership and permission, validates the operation and reruns Domain invariants against authoritative state.
- Repeated delivery of the same operation ID and payload returns the same result. Reuse with a different payload is a conflict.
- Never use last-write-wins for journals. Conflicting local revisions are preserved and routed to explicit resolution.
- Centrally accepted journals are immutable; corrections require reversal/correction entries.
- Technical identifiers are UUIDs. Human-facing document numbers are provisional offline unless the server has preallocated a unique tenant/device range.
- Global operations such as final period close, final approval or shared-resource consumption require connectivity or a separately designed bounded server-issued capability.
- Local validation cannot know about remote period closure, permission revocation or duplicate activity while disconnected. Server revalidation may therefore return a durable conflict/rejection; local records are retained.

## Identity, authorization and device security

OIDC sign-in normally requires connectivity. An already enrolled device may unlock locally using a server-signed offline grant bound to device, tenant, user, permission scope and expiry. The grant defines allowed offline commands and data scope; it contains no access/refresh token. Expired grants fail closed for protected mutations. Revocation is enforced on reconnect, since a disconnected device cannot receive remote revocation immediately.

Local databases and backups must be encrypted at rest. Keys should use OS-protected keystores where available. Shared devices must isolate users and tenants. Device enrollment, key recovery, remote revocation, logout cleanup and retention require a threat-model review.

## Technology rationale and alternatives

- Rust is suitable for shared deterministic Domain logic, sync envelope validation and reconciliation.
- PostgreSQL is suitable for the central multi-user ledger and cross-device constraints.
- SQLite is preferred over IndexedDB as the durable local accounting store candidate because of transactional durability and predictable local database behavior; validate platform encryption and backup semantics.
- IndexedDB remains useful for browser offline caching, but browser storage can be cleared or evicted.
- Multi-master last-write-wins replication is rejected because it can silently corrupt accounting history and cannot enforce global accounting invariants.
- Draft-only offline capture is rejected because it does not meet the product requirement.

## Operational decisions still open

- Device enrollment and device identity lifecycle.
- Offline grant duration, renewal, revocation and allowed permission set.
- SQLite encryption implementation and recovery/key-loss policy.
- Legal/business document numbering while offline.
- Conflict resolution ownership, escalation and audit requirements.
- Local data retention, backup, restore, remote wipe and shared-device behavior.
- Whether all target devices require desktop, mobile, browser PWA or a combination.

No runtime sample/demo accounting data is permitted.
