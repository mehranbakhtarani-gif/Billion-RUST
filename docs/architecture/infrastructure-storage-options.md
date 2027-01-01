# Infrastructure and Persistence Decision — Pending

Last reviewed: 2027-01-01

## Legacy evidence from Hesab2

The existing application does not have one simple persistence mechanism:

- Browser application state is stored through `localStorage` keys and mirrored/recovered through IndexedDB. The vault uses an IndexedDB database named `billion_hesab_vault_v1`.
- Synchronization has a separate IndexedDB database (`billion_hesab_sync_v1`) with records, an operation outbox and metadata.
- Sync operations use per-field Hybrid Logical Clock metadata, deterministic merge ordering and soft deletes. Optional paths include local-folder backup, Supabase sync and peer-to-peer sync.
- A server path also exists: Express, Firebase/local-session authentication and PostgreSQL accessed through Drizzle. Its current schema includes workspace collections stored as JSONB, sync operations, invitations and backups.
- The legacy system therefore combines local-first browser storage, optional device sync and a server-side workspace store. These are behavioral references, not an instruction to copy the old persistence design.

## Accounting-specific implications

- Posted journal entries need a single authoritative transactional boundary. A sync merge must never bypass Domain posting validation or silently rewrite a posted journal.
- Concurrent posting requires locking or optimistic concurrency with explicit conflict handling, unique document identity and an audit trail.
- Offline draft capture can be supported separately from authoritative posting. An offline device must not label a journal Posted until the authoritative posting transaction succeeds.
- Backups, sync operation logs and accounting records have different retention, security and recovery requirements; they should not be collapsed into one generic JSON collection.
- The old Supabase sync SQL contains permissive RLS policies with unconditional `using (true)` / `with check (true)` rules. Those policies must not be copied into a new deployment.

## Candidate designs

### A. Server-authoritative PostgreSQL + Rust API + browser offline cache

- PostgreSQL is the source of truth for posted accounting records, fiscal periods, chart versions, permissions and audit events.
- Rust owns application/domain orchestration and the transaction boundary; the browser's IndexedDB is a cache/outbox for offline drafts and sync metadata.
- Best fit when multiple company users/devices must share the same ledger and concurrent posting must be strongly consistent.
- Requires a defined hosting model, identity provider, offline conflict workflow and a production security model.

### B. Browser-local IndexedDB + Rust/WASM accounting core

- The browser stores the authoritative local data; Rust domain logic is compiled to WebAssembly and invoked from the UI.
- Best fit for a single-user or single-device offline application.
- Multi-device collaboration, centralized authorization, reliable shared backups and cross-device document numbering become additional systems rather than native database capabilities.

### C. Local SQLite + Rust application/backend

- SQLite provides ACID transactions and durable local persistence without a database server.
- Best fit for one workstation or a single local installation that must work offline.
- Multi-device concurrent writes and remote collaboration require a separate replication/synchronization design.

## Provisional recommendation

If the intended product remains a company accounting system used by multiple people/devices, candidate A is the strongest default: PostgreSQL as the authoritative ledger, a Rust backend for application use cases, and IndexedDB only as an offline cache/outbox. If the intended deployment is one local workstation, candidate C is simpler and avoids introducing a server.

No persistence technology or Infrastructure adapter is selected or implemented by this document.

## Port compatibility work required before Infrastructure

The current Application ports are synchronous and were validated with in-memory test adapters. A network-backed PostgreSQL adapter is naturally asynchronous; before implementing it, the Application read/write ports and use cases must be revised to an async contract (or an explicitly selected synchronous database strategy must be adopted). Do not build an Infrastructure adapter against the current sync ports and then retrofit async behavior later.

## Decision required

Confirm the intended operating model before selecting the adapter:

1. Multi-user / multi-device with a central shared ledger, including offline draft capture.
2. One local workstation with offline-first local accounting.
3. Another deployment model, such as a private local network installation.

No real company data, demo data or runtime seed data was introduced during this analysis.
