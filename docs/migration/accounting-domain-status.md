# Accounting Domain Migration Status

Last updated: 2027-01-01

| Area | Status | Notes |
|---|---|---|
| Source review: journal primitives and integrity tests | Completed | Hesab2 accounting primitives and accounting integrity tests reviewed |
| Rust target crate scaffold | Implemented | `crates/accounting-domain` |
| Exact money representation | Implemented | `i128` fixed-scale; no floating point |
| Account chart model and hierarchy | Implemented | Typed account groups and hierarchy validation |
| Journal model and posting validation | Implemented | Stable party IDs; single currency per journal; no silent 10 IRR adjustment |
| Jalali date and fiscal-period lock | Implemented | Legacy 33-year leap rule; tests cover 1403/1404 |
| General ledger / trial balance | Implemented; CI previously passed | Opening/turnover/closing balances; explicit draft and closing policies |
| Financial statements | Implemented; CI previously passed | GL-driven balance sheet, P&L and cash/bank movement summary |
| Subsidiary control reconciliation | Implemented; CI validation pending | AR/AP controls, stable party IDs, unassigned/unknown balances, exact arithmetic and source-line audit detail |
| Presentation boundary | Architecture documented | UI remains replaceable; operational `ui-spec/` and screen inventory are future work |
| Application layer / use cases | Not started | Must be introduced independently of Domain |
| Infrastructure / persistence / API | Not started | Ports and adapters required before production integration |
| Presentation implementation | Not started | UI specification and screen/component inventory precede implementation |
| Invoice, inventory, payroll | Not started | Separate migration slices |

## Known decisions

1. The legacy 10 IRR balancing tolerance is not carried into the Rust domain. Reconciliation is exact.
2. Legacy party display names must be mapped to stable party IDs by an application/migration adapter.
3. The application must supply the authoritative party-ID catalogue to distinguish unknown IDs from valid parties.
4. The control accounts are explicit configuration, not hardcoded account numbers.
5. The reconciliation service reuses the trial-balance selection and validation rules.
6. Multi-currency journals and exchange-rate valuation remain out of scope.
