# Target Architecture

## Product direction

Billion-RUST is a clean implementation of a company accounting system. Hesab2 is a behavioral reference for discovering accounting rules and existing workflows; it is not a source-code template and does not dictate the new architecture.

The target is a layered Rust application with an independently replaceable user interface. Each capability is reviewed against the legacy behavior, then implemented in the layer that owns its responsibility. A capability is not moved to Rust automatically: language and technology are selected based on correctness, operational constraints, maintainability and integration needs.

Persistence and deployment choices are intentionally pending. See [Infrastructure and Persistence Decision](infrastructure-storage-options.md) for the reviewed Hesab2 storage paths and candidate designs. No database or Infrastructure adapter is selected until the operating model is confirmed.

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
- Application depends on Domain and owns use cases, commands, queries, application DTOs, authorization decisions and ports.
- Infrastructure implements Application-owned ports for persistence, external integrations, import/export and messaging. Domain and Application do not depend on concrete infrastructure implementations.
- Presentation depends on Application contracts only. It must not query persistence directly or reproduce accounting calculations.
- Composition/bootstrap is the only place allowed to wire concrete adapters to application use cases.

## Planned workspace boundaries

| Crate / directory | Responsibility | Current status |
|---|---|---|
| `crates/accounting-domain` | Accounting entities, value objects, invariants, validation and pure calculations | Started |
| `crates/accounting-application` | Trial-balance, financial-statement and GL party-attribution queries; journal-posting command; repository, authorization and unit-of-work ports; presentation-neutral DTOs | Initial read use cases and atomic-posting contract implemented; other commands remain |
| `crates/accounting-infrastructure` | Database repositories, migrations, file storage and external adapters | Not started |
| `crates/accounting-api` | Transport/API adapter, request validation and serialization | Not started |
| `apps/accounting-ui` | Replaceable UI implementation consuming application/API contracts | Not started |
| `ui-spec/` | Versioned tool-neutral screen, component, field, action and design-token contract | Not started |

These are responsibility boundaries, not a requirement to create empty crates prematurely. A crate is added when there is a concrete capability to place in it.

## Application boundary

Application use cases orchestrate domain services. The current read-only slice exposes trial-balance, GL-derived financial-statement and control-account party-attribution queries through explicit repository ports. The party-attribution result is not an independent invoice/payment subledger reconciliation. The financial-statement query currently uses one trial-balance snapshot for both balance sheet and P&L; a distinct pre-closing P&L snapshot remains future work. Application owns the input/output contract presented to API and UI adapters. Ports are declared inward (in Application) and implemented outward (in Infrastructure). Domain types may be used internally by use cases, but UI-facing DTOs must be explicit, stable, versionable and independent of persistence models.

Commands that mutate accounting state must validate through Domain and persist atomically through an application-owned unit-of-work/transaction port. The initial `post_draft` command requires an authorization port, locks and reloads the draft, chart of accounts and fiscal period inside the transaction, runs Domain posting validation, and persists the Posted state. The Infrastructure implementation must guarantee rollback on any callback error and hold the journal aggregate lock through commit. Posting, reversal, period closing and other irreversible actions must have explicit policies and audit records. The current posting command does not yet persist actor/timestamp audit metadata or implement a separate approval workflow; these are required before production rollout. Read queries must not mutate state.

## Data and accounting integrity

- No demo, sample, seed, or fabricated business records are installed in production/runtime application data.
- Automated tests may use isolated in-memory fixtures, but those fixtures must never be loaded by the application at startup or copied into production storage.
- Money uses exact fixed-scale arithmetic; floating point is prohibited for accounting amounts.
- Currency and scale are explicit. Cross-currency operations require a separately designed exchange-rate/valuation capability.
- Date-range inclusivity, Jalali calendar conversion, fiscal-period locks, draft visibility, opening snapshots and closing-voucher policies must be explicit.
- No silent rounding, balancing repair, account-code heuristic, or display-name-based entity identity.
- Every import or legacy adapter must validate and map legacy identifiers before data reaches Domain.

## UI replaceability

The UI is an adapter, not the owner of business rules. Its authoritative handoff contract lives in versioned `ui-spec/` files and includes:
- shell/navigation and page catalog;
- component and field catalog;
- action identifiers and application command/query mapping;
- loading, empty, validation, error, permission and confirmation states;
- design tokens, RTL, accessibility, keyboard behavior and reduced motion;
- Persian labels, Jalali date display, digit conventions and currency formatting.

A tool such as Google Stitch may generate or redesign the UI from this contract. Generated code may implement Presentation but may not alter Domain or Application behavior.

## Quality gates

Every capability must include:
1. a legacy behavior note and explicit compatibility decisions;
2. a domain/application boundary decision and technology rationale;
3. unit tests for invariants and edge cases, with test data isolated from runtime;
4. application contract tests for use-case behavior;
5. adapter integration tests when Infrastructure is introduced;
6. CI checks for formatting, tests, linting and dependency boundaries.

A UI-only redesign must not require changes to Domain or Application tests.
