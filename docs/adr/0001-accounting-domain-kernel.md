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

## ADR-0002: General Ledger Trial Balance

- Status: Implemented in feature branch; review pending
- Scope: pure general-ledger reporting inside the accounting-domain crate

### Decision
- Add a pure trial-balance service using the typed chart of accounts and fixed-scale Money.
- Require an explicit inclusive Jalali date range, currency and scale.
- Separate opening balances, period turnover and closing balances.
- Exclude drafts and closing vouchers by default; preview drafts and closing vouchers require explicit query policies.
- Treat the latest opening voucher on or before the period start as a snapshot superseding earlier ledger history. Reject multiple snapshots on the same date.
- Validate every included journal line: known active account, non-empty account code, non-negative one-sided non-zero amount, matching currency/scale, and balanced journal totals.
- Do not infer account groups from account-code prefixes and never substitute a missing account code.

### Consequences and boundaries
- The caller/application adapter must classify legacy vouchers as Regular, Opening or Closing; the domain service does not infer type from descriptions or document numbers.
- Reversal vouchers are represented by their actual debit/credit lines and are processed as regular ledger activity.
- This slice computes a single-currency trial balance; FX translation, persistence, API and UI remain out of scope.
- Opening snapshot semantics are explicit and deterministic. A migration adapter must map legacy isOpeningEntry/isClosingEntry flags correctly.

 
## ADR-0003: General-Purpose Financial Statements

- Status: Implemented in feature branch; CI validation pending
- Scope: GL-driven Balance Sheet, Profit & Loss and cash/bank movement summary

### Decision
- Compute statements only from the typed trial-balance report and journal entries; do not read invoices, inventory, payroll or UI state.
- Classify accounts using ChartOfAccounts metadata and explicit mapping roots for cash/bank, non-current assets/liabilities, cost of goods sold and sales returns. No account-prefix or title heuristics are used.
- Support a separate pre-closing trial-balance snapshot for Profit & Loss when a closed fiscal year needs performance reporting.
- Use checked fixed-scale Money arithmetic throughout. A balance sheet is balanced only when the accounting equation difference is exactly zero; no hidden rounding tolerance is applied.
- Cash movement is calculated from regular journal lines in the report's inclusive date range. Opening and closing vouchers are not treated as period cash flows; draft inclusion is explicit.

### Consequences and boundaries
- The application adapter must provide accurate account mapping roots and the appropriate pre-closing snapshot when required.
- The report remains single-currency and pure. Cash flow here is a cash/bank movement summary, not a full indirect-method statement of cash flows.
- Persistence, API, export formatting and UI rendering remain outside the domain service.


## ADR-0004: Control-Account Party Attribution

- Status: Implemented in feature branch; CI passed
- Scope: attribute receivables/payables control-account journal balances to stable party IDs

### Decision
- Use stable `party_id` values as the only party identity in the domain; display names are resolved outside the domain.
- Require explicit receivables and payables control-account codes. Validate that both accounts exist, are active, are distinct, and belong to Asset and Liability groups respectively.
- Calculate party totals from the same selected, validated journal population and apply the same date-range, opening-snapshot, draft and closing-entry policies as the trial balance.
- Report missing party IDs as unassigned balances and non-empty IDs absent from the supplied party catalogue as unknown-party balances. Preserve per-party totals and source journal-line detail for auditability.
- Use fixed-scale checked Money arithmetic. Do not apply the legacy 10 IRR tolerance or silently round/repair differences.

### Important limitation
This is a GL party-attribution report, not an independent reconciliation against invoices, receipts, payments or a separately persisted subsidiary ledger. Because the party totals are derived from the same journal lines as the control-account balance, the aggregate equality check is not independent evidence that a separate subledger agrees with the GL. The report is useful for data-quality attribution (missing/unknown party IDs) and audit tracing only. A true independent reconciliation requires a separately defined source of subsidiary balances and its own application/infrastructure ports.

### Consequences and boundaries
- The application adapter must provide the authoritative party-ID catalogue and map legacy party names to stable IDs before calling the domain service.
- This slice is single-currency and GL-journal based. It does not read invoices, payments, persistence, or UI state.
- Party labels and localization remain application/presentation responsibilities.
