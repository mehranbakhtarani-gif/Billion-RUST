# Target Architecture

## Product direction

Billion-RUST is a local-first, multi-user, multi-device company accounting system. It must remain usable without internet: each enrolled device keeps a durable local accounting store, runs permitted workflows and locally commits validated journals, then synchronizes with the central service when connectivity returns. Hesab2 is a behavioral reference for discovering accounting rules and workflows; it is not a source-code template and does not dictate the new architecture.

Local commit and central acceptance are distinct states. A disconnected device cannot know about remote changes, revocations or exclusive actions performed elsewhere. Conflicts must be preserved and resolved explicitly; accounting history must never be silently overwritten. See [Offline-First Accounting and Synchronization](offline-first-accounting-and-sync.md) and [ADR-0007](../adr/0007-local-first-offline-accounting.md).

The central PostgreSQL service remains authoritative for cross-device uniqueness, current permissions, globally exclusive actions and accepted central history. It is not a prerequisite for local data entry, local journal commit or locally computed reports.

## Dependency direction

```text
Presentation
    |
    v
Application  <------ Infrastructure adapters
    |
    v
Domain
```

- Domain has no dependency on Application, Infrastructure, Presentation, a database, a network client, a clock, or a UI framework.
- Application depends on Domain and owns use cases, commands, queries, application DTOs, authorization decisions, local transaction ports and synchronization contracts.
- Infrastructure implements Application-owned ports for local SQLite persistence, central PostgreSQL persistence, device security, sync transport and external integrations.
- Presentation depends on Application contracts only. It must not query persistence directly or reproduce accounting calculations.
- Composition/bootstrap is the only place allowed to wire concrete adapters to application use cases.
- Tokio, Axum and SQLx belong in API/Infrastructure adapters, not in Domain. Application async traits remain runtime-agnostic.

## Planned workspace boundaries

| Crate / directory | Responsibility | Current status |
|---|---|---|
| crates/accounting-domain | Accounting entities, value objects, invariants, validation and pure calculations | Started |
| crates/accounting-application | Local and central use cases; read/write commands; offline authorization and sync ports; presentation-neutral DTOs | Initial read and central posting slices implemented; local-first contracts pending |
| crates/accounting-infrastructure | SQLite local store, PostgreSQL server adapter, SQL migrations, device security and sync adapters | PostgreSQL adapter and OIDC verifier implemented; SQLite/sync pending |
| crates/accounting-api | Axum HTTP adapter, identity boundary, tenant authorization and sync endpoints | Protected trial-balance read endpoint implemented; sync endpoints pending |
| crates/accounting-server | Composition root for API, Application, PostgreSQL and identity adapters | Initial runtime bootstrap implemented |
| apps/accounting-ui | Replaceable UI consuming Application/API contracts; offline state and local data access | Not started |
| ui-spec/ | Versioned tool-neutral screen, component, field, action and design-token contract | Not started |

These are responsibility boundaries, not a requirement to create empty crates prematurely. A crate is added when there is a concrete capability to place in it.

## Application boundary

Application use cases must not assume that a network request is available. Local journal creation, editing, validation and commit use a local repository and local transaction boundary. The journal and its immutable outbox operation are persisted atomically. Sync use cases push immutable operations and pull server changes through explicit ports.

The existing central post_draft command remains a server-side acceptance operation. It must not be misrepresented as the only way a user can commit locally while offline. Local commit and central acceptance have separate states and idempotency boundaries. Server acceptance rechecks current membership, permission and global accounting invariants.

The current read-only slice exposes trial-balance, GL-derived financial-statement and control-account party-attribution queries. The party-attribution result is not an independent invoice/payment subledger reconciliation. The financial-statement query currently uses one trial-balance snapshot for both balance sheet and P&L; a distinct pre-closing P&L snapshot remains future work.

## Data and accounting integrity

- No demo, sample, seed, or fabricated business records are installed in production/runtime application data.
- Automated tests may use isolated in-memory fixtures, but those fixtures must never be loaded by the application at startup or copied into production storage.
- Money uses exact fixed-scale arithmetic; floating point is prohibited for accounting amounts.
- Currency and scale are explicit. Cross-currency operations require a separately designed exchange-rate/valuation capability.
- Date-range inclusivity, Jalali calendar conversion, fiscal-period locks, draft visibility, opening snapshots and closing-voucher policies must be explicit.
- No silent rounding, balancing repair, account-code heuristic, or display-name-based entity identity.
- Local commits are durable and immutable once committed. Every local commit and its sync outbox item are written atomically.
- No last-write-wins or generic field-level merge may rewrite an accounting journal. Conflicts preserve both histories and require explicit resolution.
- Centrally accepted journals are immutable; corrections use authorized reversal/correction entries.
- Technical IDs are globally unique. Human-facing document numbers are provisional offline unless a server-preallocated unique range is used.
- Local reports expose last successful sync watermark, pending operation count and conflict status.
- Tenant scope and permissions are enforced server-side from authenticated identity. Offline mutations require a valid device-bound, tenant-scoped and time-bounded authorization grant; server permissions are rechecked during sync.

## UI replaceability

The UI is an adapter, not the owner of business rules. Its authoritative handoff contract lives in versioned ui-spec/ files and includes:
- shell/navigation and page catalog;
- component and field catalog;
- action identifiers and Application command/query mapping;
- loading, empty, validation, error, permission and confirmation states;
- design tokens, RTL, accessibility, keyboard behavior and reduced motion;
- Persian labels, Jalali date display, digit conventions and currency formatting;
- offline/local-commit/pending-sync/server-accepted/conflict/rejected states;
- data freshness, last sync, pending outbox and local storage/backup status.

A tool such as Google Stitch may generate or redesign the UI from this contract. Generated code may implement Presentation but may not alter Domain or Application behavior.

## Quality gates

Every capability must include:
1. a legacy behavior note and explicit compatibility decisions;
2. a domain/application boundary decision and technology rationale;
3. unit tests for invariants and edge cases, with test data isolated from runtime;
4. application contract tests for use-case behavior;
5. adapter integration tests, including local crash recovery, transaction rollback, sync idempotency and multi-device conflicts;
6. CI checks for formatting, tests, linting and dependency boundaries.

A UI-only redesign must not require changes to Domain or Application tests.
