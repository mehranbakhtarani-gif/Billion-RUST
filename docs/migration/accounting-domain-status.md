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
| General ledger / trial balance | Implemented; CI passed | Opening/turnover/closing balances; explicit draft and closing policies |
| Financial statements | Implemented; CI passed | GL-driven balance sheet, P&L and cash/bank movement summary |
| Control-account party attribution report | Implemented; CI passed | AR/AP journal-line attribution by party ID; identifies unassigned and unknown IDs; not an independent invoice/payment subledger |
| Presentation boundary | Architecture documented | UI remains replaceable; operational `ui-spec/` and screen inventory are future work |
| Target architecture and repository hygiene | Documented | Layer boundaries, no runtime demo data, file-removal criteria and technology selection principles |
| Application layer / use cases | Not started | Next architecture implementation slice |
| Infrastructure / persistence / API | Not started | Ports and adapters required before production integration |
| Presentation implementation | Not started | UI specification and screen/component inventory precede implementation |
| Invoice, inventory, payroll | Not started | Separate migration slices |

## Known decisions

1. The legacy 10 IRR balancing tolerance is not carried into the new domain. Reconciliation differences are exact.
2. Legacy party display names must be mapped to stable party IDs by an application/migration adapter.
3. The application must supply the authoritative party-ID catalogue to distinguish unknown IDs from valid parties.
4. The control accounts are explicit configuration, not hardcoded account numbers.
5. The current party-attribution report reuses the GL journal population. It does not independently compare against invoices, receipts, payments or a separately persisted subsidiary ledger; that capability must be designed separately if the business requires it.
6. Multi-currency journals and exchange-rate valuation remain out of scope.
7. No runtime demo/sample business data is permitted. Synthetic values are allowed only in isolated automated tests.
