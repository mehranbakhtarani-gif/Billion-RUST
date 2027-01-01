# Infrastructure and Persistence Decision — Selected Direction

Last reviewed: 2027-01-01

## Product operating model

The product is a multi-user, multi-device company accounting system. It requires a central authoritative ledger and supports offline capture of drafts. The server is the sole authority for posting; a disconnected device must never represent a draft as Posted.

## Legacy evidence from Hesab2

The existing application does not have one simple persistence mechanism:

- Browser application state is stored through `localStorage` keys and mirrored/recovered through IndexedDB. The vault uses an IndexedDB database named `billion_hesab_vault_v1`.
- Synchronization has a separate IndexedDB database (`billion_hesab_sync_v1`) with records, an operation outbox and metadata.
- Sync operations use per-field Hybrid Logical Clock metadata, deterministic merge ordering and soft deletes. Optional paths include local-folder backup, Supabase sync and peer-to-peer sync.
- A server path also exists: Express, Firebase/local-session authentication and PostgreSQL accessed through Drizzle. Its current schema includes workspace collections stored as JSONB, sync operations, invitations and backups.
- The legacy system therefore combines local-first browser storage, optional device sync and a server-side workspace store. These are behavioral references, not an instruction to copy the old persistence design.

## Selected architecture

- PostgreSQL is the source of truth for posted journals, chart of accounts, fiscal periods, permissions, document numbering and audit events.
- A Rust backend owns Application orchestration, Domain validation and database transaction boundaries.
- The HTTP adapter is Axum, running on Tokio.
- SQLx is the selected asynchronous PostgreSQL access layer, using explicit SQL and versioned SQL migrations.
- The browser UI may use IndexedDB as a local cache and outbox for offline drafts and sync metadata. IndexedDB is not authoritative for posted accounting records.
- Application ports are runtime-agnostic async contracts. `async-trait` is used where object-safe async transaction ports are required; Application does not depend on Tokio, Axum or SQLx.

## Accounting and synchronization invariants

- A journal may be created or edited offline as a local draft, with a client-generated stable identifier and local status distinct from server posting status.
- A draft sync request is idempotent. Retries must not create duplicate server drafts or duplicate postings.
- Server posting re-loads and locks the authoritative journal, chart and fiscal period inside one PostgreSQL transaction; it re-runs Domain validation before posting.
- The posting transaction must atomically persist the posted journal, ledger effects, document-number reservation, audit event and idempotency result. If any step fails, all changes roll back.
- Concurrent edits use explicit version checks and conflict responses. Posted journals are immutable; corrections use separately authorized reversal/correction workflows.
- A device must not merge or overwrite a posted server journal through generic field-level conflict resolution.
- Offline drafts remain visibly pending until the server confirms the relevant operation. Conflict and permission failures must be surfaced, not silently discarded.
- Tenant/workspace scope is derived from authenticated server identity and enforced in every repository query and mutation. Client-supplied tenant IDs or roles are not authorization evidence.
- The old Supabase sync SQL contains permissive RLS policies with unconditional `using (true)` / `with check (true)` rules. Those policies must not be copied.

## Technology rationale and alternatives

- Axum + Tokio + SQLx is selected for an asynchronous Rust HTTP service, native async database access, explicit SQL, and clear transaction control.
- SQLx is preferred over a generic JSONB-only workspace store for core accounting tables: relational constraints, unique indexes, foreign keys, row locks and explicit migrations are required for ledger integrity.
- A separate offline outbox is preferred over multi-master merging of posted accounting data. Accounting posting is a server-authoritative command, not a last-write-wins synchronization event.
- Authentication provider remains undecided. The current Hesab2 Firebase/local-session implementation is evidence only; it is not automatically carried forward.
- Hosting, backup/recovery targets, encryption/key management and deployment topology remain to be designed before production deployment.

## Async Application port migration

Application read, authorization and transaction ports and their use cases now use async contracts. The posting command explicitly begins a transaction, commits only after validation and persistence succeed, and explicitly rolls back on command errors. The Infrastructure adapter must implement the same contract with a real PostgreSQL transaction and keep the journal lock through commit.

No PostgreSQL adapter, API server, browser sync implementation or runtime seed data has been introduced yet.
