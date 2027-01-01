# ADR-0005: Central Ledger and Asynchronous Rust Service

- Status: Accepted
- Date: 2027-01-01
- Scope: multi-user, multi-device deployment direction and Application async ports

## Context

Billion-RUST is intended for multiple company users on multiple devices. Posted accounting data must have one authoritative source, while disconnected devices may need to capture drafts. A generic multi-master merge model is unsafe for posted accounting records.

## Decision

- PostgreSQL is the authoritative store for posted journals, chart of accounts, fiscal periods, document numbering, permissions and audit events.
- The backend is a Rust asynchronous service using Axum on Tokio.
- SQLx is selected for asynchronous PostgreSQL access, explicit SQL and versioned SQL migrations.
- Browser IndexedDB is limited to offline draft cache/outbox and sync metadata. It is not authoritative for posted data.
- Application ports use async contracts and remain independent of Tokio, Axum and SQLx. `async-trait` is used for object-safe async ports.
- The server alone validates and posts journals. Posting must lock and reload authoritative state, validate through Domain and atomically persist the journal, ledger effects, audit event and idempotency result.
- Posted journals are immutable. Corrections use separately authorized reversal/correction workflows.
- Authentication provider and hosting platform remain undecided.

## Consequences

The Application ports and use cases must be asynchronous before Infrastructure is built. SQLx transaction integration must provide explicit commit/rollback, row locking and rollback safety. Offline synchronization needs idempotent commands, stable client-generated draft IDs, optimistic version checks and visible conflict states. Tenant scope and authorization must be enforced server-side.

No Infrastructure adapter, API server, authentication integration, UI sync worker or runtime seed data is introduced by this decision.
