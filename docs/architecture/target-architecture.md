# Target Architecture

## Product direction

Billion-RUST is a clean implementation of a multi-user, multi-device company accounting system. Hesab2 is a behavioral reference for discovering accounting rules and existing workflows; it is not a source-code template and does not dictate the new architecture.

The central server owns the authoritative accounting ledger. Devices may capture and edit offline drafts, but only a successful server-side transaction can mark a journal Posted. The UI remains independently replaceable. Each capability is reviewed against legacy behavior, then implemented in the layer that owns its responsibility. Language and technology are selected based on correctness, operational constraints, maintainability and integration needs.

See [Infrastructure and Persistence Decision](infrastructure-storage-options.md) for the selected direction and remaining operational decisions. The runtime composition and deployment contract is documented in [Server Runtime](server-runtime.md). The provider-neutral OIDC and tenant authorization proposal is documented in [Authentication and Tenant Authorization](authentication-and-tenant-authorization.md) and ADR-0006; no identity vendor has been selected.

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
- Application depends on Domain and owns use cases, commands, queries, application DTOs, authorization decisions and async ports.
- Infrastructure implements Application-owned ports for PostgreSQL persistence, external integrations, import/export and messaging. Domain and Application do not depend on concrete infrastructure implementations.
- Presentation depends on Application contracts only. It must not query persistence directly or reproduce accounting calculations.
- Composition/bootstrap is the only place allowed to wire concrete adapters to application use cases.
- Tokio, Axum and SQLx belong in API/Infrastructure adapters, not in Domain. Application async traits remain runtime-agnostic.

## Planned workspace boundaries

| Crate / directory | Responsibility | Current status |
|---|---|---|
| `crates/accounting-domain` | Accounting entities, value objects, invariants, validation and pure calculations | Started |
| `crates/accounting-application` | Trial-balance, financial-statement and GL party-attribution queries; journal-posting command; async repository, authorization and transaction ports; presentation-neutral DTOs | Initial read and posting slices implemented |
| `crates/accounting-infrastructure` | PostgreSQL repositories, SQL migrations, file storage and external adapters | PostgreSQL adapter, tenant permission adapter and provider-neutral OIDC JWT/JWKS verifier implemented |
| `crates/accounting-api` | Axum HTTP adapter, provider-neutral authentication contract, tenant authorization, request validation and serialization | Protected trial-balance read endpoint implemented; runtime dependency is Application only |
| `crates/accounting-server` | Composition root: wire API, Application, PostgreSQL and identity adapters; runtime configuration, health checks and graceful shutdown | Initial runtime bootstrap implemented; deployment provider configuration, TLS gateway and browser session remain open |
| `apps/accounting-ui` | Replaceable UI implementation consuming application/API contracts; IndexedDB draft cache/outbox | Not started |
| `ui-spec/` | Versioned tool-neutral screen, component, field, action and design-token contract | Not started |

These are responsibility boundaries, not a requirement to create empty crates prematurely. A crate is added when there is a concrete capability to place in it.

## Application boundary

Application use cases orchestrate domain services through async ports. The current read-only slice exposes trial-balance, GL-derived financial-statement and control-account party-attribution queries. The party-attribution result is not an independent invoice/payment subledger reconciliation. The financial-statement query currently uses one trial-balance snapshot for both balance sheet and P&L; a distinct pre-closing P&L snapshot remains future work. Application owns stable input/output contracts for API and UI adapters.

The initial `post_draft` command requires an authorization port, begins an explicit transaction, locks and reloads the draft, chart of accounts and fiscal period, runs Domain posting validation, persists the Posted state, then commits. Command errors trigger explicit rollback. The Infrastructure implementation must guarantee database rollback on failures and hold the journal aggregate lock through commit. Posting, reversal, period closing and other irreversible actions require explicit policies and audit records. Actor/timestamp audit persistence and a separate approval workflow are not implemented yet.

## Data and accounting integrity

- No demo, sample, seed, or fabricated business records are installed in production/runtime application data.
- Automated tests may use isolated in-memory fixtures, but those fixtures must never be loaded by the application at startup or copied into production storage.
- Money uses exact fixed-scale arithmetic; floating point is prohibited for accounting amounts.
- Currency and scale are explicit. Cross-currency operations require a separately designed exchange-rate/valuation capability.
- Date-range inclusivity, Jalali calendar conversion, fiscal-period locks, draft visibility, opening snapshots and closing-voucher policies must be explicit.
- No silent rounding, balancing repair, account-code heuristic, or display-name-based entity identity.
- No generic offline merge may mutate a posted journal. Offline drafts sync through idempotent server commands with explicit conflict handling.
- Tenant scope and permissions are enforced server-side from authenticated identity, never trusted from UI-supplied role or workspace fields. Sensitive writes re-check membership and permission inside the same transaction as the accounting mutation.

## UI replaceability

The UI is an adapter, not the owner of business rules. Its authoritative handoff contract lives in versioned `ui-spec/` files and includes:
- shell/navigation and page catalog;
- component and field catalog;
- action identifiers and application command/query mapping;
- loading, empty, validation, error, permission and confirmation states;
- design tokens, RTL, accessibility, keyboard behavior and reduced motion;
- Persian labels, Jalali date display, digit conventions and currency formatting;
- offline draft, pending-sync, conflict and reconnect states.

A tool such as Google Stitch may generate or redesign the UI from this contract. Generated code may implement Presentation but may not alter Domain or Application behavior.

## Quality gates

Every capability must include:
1. a legacy behavior note and explicit compatibility decisions;
2. a domain/application boundary decision and technology rationale;
3. unit tests for invariants and edge cases, with test data isolated from runtime;
4. application contract tests for use-case behavior;
5. adapter integration tests when Infrastructure is introduced, including transaction rollback and concurrent posting;
6. CI checks for formatting, tests, linting and dependency boundaries.

A UI-only redesign must not require changes to Domain or Application tests.
