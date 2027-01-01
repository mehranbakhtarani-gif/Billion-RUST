# ADR-0007: Local-First Offline Accounting and Multi-Device Synchronization

- Status: Accepted as product architecture direction; implementation pending
- Date: 2027-01-01
- Scope: offline operation, local durability, device identity, synchronization and conflict resolution

## Context

The initial architecture made PostgreSQL the sole source of truth and limited disconnected devices to editing drafts. The product requirement is stronger: the accounting application must remain fully usable without internet, including local journal validation and durable local commits, while retaining multi-user, multi-device operation and central synchronization.

A disconnected device cannot observe transactions, permission revocations, fiscal-period closures or uniqueness claims made by another disconnected device. No synchronization algorithm can guarantee that two isolated devices make mutually exclusive global decisions without coordination. The system must preserve local work and make this limitation explicit rather than silently losing or rewriting accounting records.

## Decision

Adopt a local-first architecture with durable per-device accounting stores and a central synchronization authority.

1. Each enrolled device stores its authorized tenant data locally and can run supported accounting workflows without network access.
2. Local journal commit is a real durable local transaction, validated by the shared Rust Domain. It is not represented as centrally accepted until server acknowledgment.
3. The local transaction writes the journal revision and immutable outbox operation atomically.
4. The central PostgreSQL service accepts synchronized operations idempotently, rechecks identity, tenant membership, current permissions and global accounting invariants, and records accepted results atomically.
5. Use globally unique technical IDs and device-scoped operation sequences. Human-facing document numbering is provisional offline unless a server-preallocated unique range is available.
6. Never use last-write-wins for accounting journals. Preserve conflicting revisions and resolve them through explicit workflows. Centrally accepted journals are immutable; corrections use reversal/correction records.
7. OIDC login requires connectivity, but an already enrolled device may use a server-signed, device-bound, tenant- and permission-scoped, time-bounded offline authorization grant. Revocation is enforced on reconnect; expiry fails closed for protected mutations.
8. SQLite is the preferred durable local store candidate. IndexedDB may support a browser client but must not be the sole durability strategy for high-value accounting data until quota, eviction, backup and recovery guarantees are proven.
9. Prefer a desktop-capable client (Tauri + replaceable web UI + Rust core + SQLite) for strong offline durability, while keeping the server and Domain independent of the UI framework. A PWA may be an additional client.
10. The UI must distinguish local commit, pending synchronization, central acceptance, conflict and rejection, and must expose data freshness on offline reports.

## Consequences

- The previous draft-only offline rule is superseded.
- Domain calculations and invariants remain pure Rust and shared by local and server paths.
- Application ports must support local transactions and synchronization without assuming an HTTP request.
- PostgreSQL remains central authority for cross-device uniqueness, permissions, global numbering and global state.
- Offline operation is eventually consistent. It cannot guarantee instantaneous awareness of remote changes or eliminate conflicts between isolated devices.
- Server-dependent exclusive operations (such as final period close or final approval) require connectivity or a separately specified bounded capability.
- Device enrollment, local encryption/key recovery, offline grant policy, data retention and legal document-numbering rules remain explicit design tasks.
- No sample/demo business data is permitted in runtime stores.

## Alternatives considered

- Draft-only offline capture: rejected because it does not meet full offline operation.
- Browser IndexedDB as the only local database: not selected as the sole durability strategy because browser storage can be evicted or cleared and recovery guarantees vary.
- Multi-master last-write-wins replication: rejected because it can silently corrupt accounting history and cannot enforce global accounting invariants.
- Central-only posting: retained only as the central acceptance boundary, not as a prerequisite for local durable accounting work.

## Required validation

See [Offline-First Accounting and Synchronization](../architecture/offline-first-accounting-and-sync.md) for protocol details and acceptance tests. No production implementation is considered complete until offline crash recovery, multi-device conflicts, authorization expiry, tenant isolation, idempotent synchronization and local data encryption are tested.
