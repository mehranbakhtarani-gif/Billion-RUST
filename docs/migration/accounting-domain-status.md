# Accounting Domain Migration Status

Last updated: 2027-01-01

| Area | Status | Notes |
|---|---|---|
| Source review: journal primitives and integrity tests | Completed | Hesab2 accountingPrimitives.ts and accountingIntegrity.test.ts reviewed |
| Rust target crate scaffold | Implemented | crates/accounting-domain |
| Exact money representation | Implemented; review pending | i128 fixed-scale; no floating point |
| Account chart model and hierarchy | Implemented; review pending | Typed enums; no Persian UI labels in domain |
| Journal model and posting validation | Implemented; review pending | Requires chart and party IDs; single currency per journal; no silent 10 IRR adjustment |
| Jalali date and fiscal-period lock | Implemented; review pending | Legacy 33-year leap rule; tests cover 1403/1404 |
| CI compile/test | Passing through trial-balance slice; financial-statements CI pending | Rust fmt, tests and clippy workflow |
| Production integration / persistence / API | Not started | Explicitly out of scope |
| Trial balance / general ledger | Implemented; CI passed | Exact Money, opening/turnover/closing balances, typed account metadata, explicit draft/closing policies |
| Financial statements | Implemented; CI validation pending | GL-driven Balance Sheet, P&L and cash/bank movement; explicit typed-chart mappings; exact Money arithmetic |\n| Invoice, inventory, payroll | Not started | Future migration slices |\n| Presentation/UI contract | Architecture requirement documented | UI specification will define pages, components, fields, actions, states, tokens, RTL and accessibility; domain/application remain UI-framework independent |

## Known decisions
1. The old 10 IRR balancing tolerance is not carried into the kernel. Any rounding policy must be explicit, auditable and currency-aware.
2. The old allowDrafts parameter is unused; Rust exposes explicit policy.
3. The old validator may skip account-code checks when no chart is passed; Rust requires a chart.
4. The crate has no persistence, API or UI dependency.
5. Legacy party display names must be resolved to stable party IDs by a migration/application adapter.
6. Multi-currency journals and exchange-rate valuation remain out of scope; the current validator intentionally rejects mixed currency/scale lines.
