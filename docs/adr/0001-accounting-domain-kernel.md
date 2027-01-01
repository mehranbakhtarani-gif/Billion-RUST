# ADR-0001: Accounting Domain Kernel

- Status: Implemented in feature branch; review pending
- Date: 2027-01-01
- Scope: first migration slice

## Context
Hesab2 combines journal validation, fiscal dates, reports, inventory, payroll and invoice workflows in a large TypeScript module. The target needs a stable domain boundary independent of UI, persistence and transport.

## Decision
Create a pure Rust crate named accounting-domain. Use integer-backed fixed-scale Money (i128 minor units), avoiding binary floating point and external decimal dependencies in this slice. Currency and account classifications are typed enums; Persian labels remain presentation concerns. The crate owns account-chart hierarchy validation, journal data structures, posting validation and Jalali fiscal-period primitives.

No database, HTTP, invoice, inventory, payroll, reporting or FX settlement behavior is included.

## Compatibility decisions
- Legacy normalization rounds and silently adjusts imbalances up to 10 IRR. The new kernel never silently repairs journal lines; rounding must be explicit, auditable and currency-aware upstream.
- Legacy allowDrafts is currently unused. Rust exposes an explicit drafts_may_be_posted policy.
- Legacy account validation is conditional on receiving an accounts list. Rust requires a chart, so unknown or inactive accounts are rejected.
- Jalali leap-year behavior follows the 33-year rule present in the legacy primitive; tests cover 1403 as leap and 1404 as common.

## Consequences
Exact arithmetic and explicit validation are deterministic and dependency-free. The crate is pure domain logic with no persistence, API or UI coupling. Production integration is not implied by this ADR.
