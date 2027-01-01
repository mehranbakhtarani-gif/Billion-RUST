# PRESENTATION — Billion-RUST UI Design & Application Contract

**Document type:** Canonical design-tool handoff (Design Brief + UI Specification)  
**Repository:** mehranbakhtarani-gif/Billion-RUST  
**Specification baseline:** feat/accounting-domain-kernel, 2027-01-01  
**Audience:** product designers, Google Stitch, Figma, Canva, UI-generation tools, frontend engineers  
**Product locale:** Persian-first, RTL, Jalali accounting dates, exact monetary values

## 1. Purpose and implementation status

This document defines the intended user interface for Billion-RUST and the strict boundary between Presentation and the accounting application. It is tailored to the current Rust workspace, not copied wholesale from the Hesab2 frontend.

**Important status distinction:** the reviewed Billion-RUST branch contains Rust domain, application, infrastructure, server and local-store crates; it does not yet contain a completed frontend or a UI component framework. Therefore this file is a design contract and staged target specification, not a claim that every listed screen or workflow is already implemented.

The current branch exposes accounting capabilities for chart of accounts, journal posting, general-ledger queries, trial balance, financial statements, party/subsidiary reconciliation, and local-first offline operations with synchronization contracts. Additional ERP capabilities known from the source Hesab2 application are migration candidates only; they must not be rendered as fully functional screens until Billion-RUST has explicit domain and application contracts for them.

## 2. Non-negotiable architecture boundary

The presentation layer may:
- render pages, forms, tables, charts, navigation and status;
- capture and normalize user input for transport;
- invoke documented Application commands and queries;
- render DTOs, validation errors, authorization errors and operation states;
- manage transient UI state and presentation preferences.

The presentation layer must not:
- calculate balances, totals, financial statements, exchange conversions or posting eligibility;
- decide whether a journal is balanced or a period is open;
- infer account groups from account-code prefixes or account titles;
- write directly to persistence or bypass Application ports;
- trust client-supplied tenant, actor, role or authorization claims;
- treat local commit, sync submission, server acceptance and central posting as equivalent;
- invent fields, workflow transitions, permissions or API endpoints.

**Layer ownership:** Domain owns accounting concepts, invariants, validation and calculations. Application owns stable commands, queries, DTOs and use-case orchestration. Infrastructure implements persistence, transport and external services behind ports. Presentation renders the result and calls Application contracts. Replacing the UI must not require changing Domain or Application.

## 3. Product and interaction goals

Billion-RUST is intended to become a comprehensive multi-user, multi-device company accounting system with a central authoritative ledger and full offline usability for permitted operations. The UI must be:
- accounting-first, not a generic dashboard;
- exact, auditable and traceable to source journal/ledger records;
- Persian-first and RTL with Jalali date workflows;
- responsive across supported client classes;
- designed for reliable offline use and later secure synchronization;
- clear about local and central state;
- permission-aware and tenant-isolated;
- visually replaceable without changing accounting behavior.

The system must remain usable without internet for locally permitted workflows. The UI must not disable all work merely because connectivity is absent. Conversely, offline local persistence must never be presented as central acceptance or authoritative posting.

## 4. Current capability inventory — screens that can be designed against existing contracts

### 4.1 Application shell and authenticated workspace

Design a neutral, professional application shell with:
- company/workspace identity;
- tenant and current operator context supplied by authenticated application/session state;
- device identity/status;
- current fiscal period;
- global navigation and page title;
- connectivity and synchronization status;
- local pending-operation count;
- notifications and user/session menu;
- quick search only when backed by a defined query;
- lock/sign-out and device/session controls.

Do not invent a tenant switcher, company creation flow, user invitation flow or profile editor unless corresponding Application commands/queries are added. Multi-tenant and multi-user support does not mean that every administrative workflow is already implemented.

### 4.2 Chart of accounts

The current domain includes typed Account and ChartOfAccounts concepts. Account data includes code, title, level, parent code, account group, normal side, requires-party and active state.

Design a hierarchical chart view with:
- account code and title;
- hierarchy/parent-child structure;
- level;
- account group (Asset, Liability, Equity, Revenue, Expense);
- normal side (Debit/Credit);
- requires-party indicator;
- active/inactive state.

The chart view may include search, filtering and detail inspection. Do not design create/edit/delete actions as working functionality until corresponding Application commands exist. Never classify an account from its code prefix or title.

### 4.3 Journal entry and posting workflow

The current domain includes JournalEntry, JournalLine and JournalStatus. The reviewed command surface includes JournalCommands.post_draft.

The journal detail/editor contract includes:
- journal identifier;
- document number;
- Jalali date;
- description;
- status;
- line items;
- each line's account code;
- line description;
- debit and credit Money values;
- optional party, cost center and project identifiers.

Use a structured line-item grid with account lookup, row add/remove while editing a draft, exact debit/credit inputs, total debit, total credit and a visible balance/validation result. These totals are display projections only; authoritative validation comes from Domain/Application.

Posting is a high-impact action. It must:
1. require an authenticated context;
2. call the Application posting command;
3. display pending/busy state;
4. render validation/authorization/not-found/already-posted/idempotency errors accurately;
5. show success only after the command returns successfully;
6. display the returned posting result (journal ID, document number, date, status, line count).

The current command rechecks authorization, uses a transaction, validates the journal against the chart of accounts and fiscal period, and uses an idempotency key. Do not bypass these semantics or create a client-side “post” shortcut.

### 4.4 General ledger and trial balance

The current query surface includes TrialBalanceRequest and AccountingQueries.trial_balance. The request uses Jalali date_from/date_to, currency, scale, include_drafts and include_closing_entries.

The report DTO includes:
- date range, currency and scale;
- rows with account code, account title and account group;
- opening debit and opening credit;
- turnover debit and turnover credit;
- closing debit and closing credit;
- corresponding debit/credit totals.

Design date-range and currency filters, explicit draft-preview and closing-entry options, a readable table, totals row, export affordance only if a transport/export contract is provided, and drill-down to the underlying journal records only when that query is available. Drafts must be visually identified as preview data and must not be confused with posted ledger balances.

### 4.5 Financial statements

The current Application query surface includes FinancialStatementsRequest and AccountingQueries.financial_statements. It derives statements from the general ledger and typed ChartOfAccounts mappings.

Current report outputs:
- **Balance sheet:** current assets, non-current assets, total assets, current liabilities, non-current liabilities, total liabilities, equity before income, current-period income, total equity, difference and is_balanced.
- **Profit and loss:** gross revenue, sales returns, net revenue, cost of goods sold, gross profit, operating expenses and net income.
- **Cash-flow summary:** opening cash and bank, total inflow, total outflow, net change and closing cash and bank.
- report date range and currency.

The report uses explicit account mapping roots. The UI must not ask a design tool to infer classifications. If mapping administration is not exposed by an Application contract, present mapping as an unavailable/configuration-required capability rather than inventing an editable screen.

### 4.6 Party and subsidiary reconciliation

The current DTO contract includes party balances and reconciliation detail:
- party ID;
- receivables balance;
- payables balance;
- net debit balance;
- line count;
- receivables/payables control account codes and balances;
- unassigned receivables/payables;
- unknown-party receivables/payables and unknown parties;
- source journal/document lines;
- expected net debit, attributed net debit, difference and reconciliation-match boolean.

Design a reconciliation summary with control-account totals, attributed/unassigned/unknown balances, party-level table and source-line detail. The difference and match state must be prominent and accessible. Do not hide unassigned or unknown balances to make the report appear reconciled.

### 4.7 Offline workspace and synchronization monitor

The current Application offline contracts define local drafts, committed operations, outbox items, push/pull results, cursors and sync summaries.

Render distinct operation states:
- Draft;
- CommittedPendingSync;
- SyncInProgress;
- SubmittedPendingValidation;
- ServerAccepted;
- Conflict;
- Rejected.

The local outbox item includes operation envelope, state, attempts and optional last error code. The envelope includes tenant, actor, device, operation ID, aggregate type/ID/revision, device sequence, schema version, creation timestamp, payload hash, encrypted payload, device signature and dependencies. These are technical/security metadata; do not expose ciphertext, signatures, keys or raw payload in normal user views.

The synchronization monitor may show operation/document identity, aggregate type, revision, device, created time, state, attempts, safe error description and available retry/conflict actions. Show only data authorized for the current tenant/operator.

Important semantics:
- local draft is editable and is not automatically an outbox submission;
- a local commit atomically stores the encrypted aggregate revision and durable outbox item;
- push may return pending validation, accepted, conflict, rejected or retryable;
- central accepted records are pulled with a cursor;
- pulled records and cursor advance atomically;
- server acceptance is not the same as central journal posting unless the relevant posting workflow confirms it.

Never present a locally committed operation as “posted” or “approved”.

## 5. Capabilities not yet exposed as Billion-RUST UI contracts

The Hesab2 source product contains broader ERP modules such as sales/purchase invoices, inventory and warehouse, cheques and treasury, foreign currencies, fixed assets, parties/CRM, payroll, cost centers, procurement, production/BOM, audit dashboards, advanced analytics, AI assistant and enterprise operations.

These are important product-parity targets, but they are **not automatically available Billion-RUST screens** merely because they exist in Hesab2. For every such module:
- keep it in the product roadmap/capability map;
- do not draw a fully functional data-entry workflow until Domain/Application models, commands, queries, DTOs, authorization and persistence contracts exist;
- if a design prototype needs to show future navigation, mark the item visibly as “planned / contract pending”;
- do not invent field names, calculations, posting effects, statuses or integration behavior;
- do not remove a source capability from the migration plan without explicit product approval.

This prevents a design tool from creating plausible-looking but unimplementable accounting workflows.

## 6. Shared form, table and field rules

For every future or current form:
- bind each field to an existing Application request/DTO or a specifically approved future contract;
- state field type, Persian label, requiredness, allowed values, formatting, validation source, read-only state and error mapping;
- preserve optional dimensions as distinct fields;
- separate user input from canonical transport values;
- never use floating-point values for monetary amounts;
- never let the frontend decide posting eligibility or accounting classification.

For every table:
- identify the source DTO property for every column;
- preserve stable row identity;
- support sorting/filtering only where meaningful and contract-backed;
- show totals only when returned by a query or derived by a safe, explicitly documented display projection;
- keep debit and credit as separate columns;
- provide an accessible mobile detail view when a wide table cannot fit.

## 7. Accounting presentation and localization

- Default locale: Persian; application root direction RTL.
- Use Jalali date display and input. The current domain JalaliDate validates and formats dates; do not replace it with browser-local Gregorian date semantics.
- Use Persian digits for Persian-facing labels and formatted values, but preserve canonical codes, IDs and transport strings.
- Currency is explicit. Current domain Money carries integer minor_units, currency and scale; it must never be converted to JavaScript floating-point for display or calculations.
- Format Money from exact integer/scale values using a reviewed formatter. Display currency code/unit and scale consistently.
- Debit and credit remain distinct. Show debit/credit totals and differences explicitly; do not rely only on color or signed values.
- Negative values must retain their sign and accounting meaning. Zero, missing, unavailable and not-applicable are distinct states.
- Account group and normal side come from typed domain values, never code-prefix heuristics.
- Use LTR isolation for account codes, IDs, document numbers, currency codes and other technical identifiers inside RTL layouts.
- Persian text must not break numeric alignment or table column order.

## 8. Visual design direction and tokens

Billion-RUST does not yet have a committed frontend design-token file on the reviewed branch. Do not claim that Hesab2 CSS tokens are already part of Billion-RUST. Establish a neutral, reusable token set in the eventual Presentation implementation.

Recommended visual direction:
- serious, modern accounting workstation;
- calm neutral surfaces and limited semantic accents;
- high legibility for tables, monetary figures and identifiers;
- compact density for ledgers and reconciliation;
- comfortable density for forms;
- consistent cards, borders, radii, focus rings and spacing;
- no excessive glassmorphism, glow, gradient or decorative motion;
- semantic colors for success, warning, error, pending and conflict, always paired with text/icon.

Token roles to define:
- color: canvas, surface, elevated surface, text, muted text, border, focus, primary, success, warning, danger, pending, conflict;
- typography: Persian body, headings, labels, numeric/tabular values, technical identifiers;
- spacing: 4-point base scale;
- radius: control, card, dialog;
- elevation: subtle card, popover, modal;
- motion: none, subtle, standard;
- density: compact, comfortable.

Use a locally bundled Persian-capable font for offline reliability (Vazirmatn is a reasonable candidate, not an existing Billion-RUST decision). Avoid CDN-only fonts, icons or critical assets. The visual design must be implementable in a replaceable frontend technology without changing Application contracts.

## 9. Responsive and platform behavior

The product target is a single installable PWA. Desktop, tablet and mobile sections below describe responsive layouts and interaction adaptations within supported browsers. Do not design native-only file-system, OS-keystore or SQLite assumptions into the UI. Critical fonts, icons and runtime assets must be bundled locally so the installed PWA can launch offline.

**Target platform: installable PWA.** Desktop, tablet and mobile are responsive form factors of the same browser application, not separate native binaries. The PWA must launch offline after its application shell has been installed/cached. The UI must not assume direct filesystem access or a universal SQLite database. Browser persistence is IndexedDB with WebCrypto-backed encryption as specified in the storage ADR; this direction is not yet implemented.

Desktop:
- persistent navigation;
- wide ledger/journal tables;
- split-pane list/detail where useful;
- keyboard-first workflows.

Tablet:
- collapsible navigation;
- adaptive grids;
- horizontally scrollable tables with persistent row identity;
- touch-sized controls.

Mobile:
- compact navigation and page headers;
- bottom sheets for focused data entry;
- stacked summaries and detail panels;
- sticky totals/actions where safe;
- no hover-only functionality;
- preserve all essential information through drill-down.

Support safe-area insets, virtual keyboard resizing, long Persian labels, portrait/landscape changes and reduced motion.

## 10. Offline-first UX and security

Offline is a core product requirement, not an optional banner. The UI must make permitted local work available without network access and clearly separate it from central actions.

Show:
- online/offline state;
- last successful synchronization time when known;
- local unsynced count;
- operation lifecycle state;
- conflict/rejection details safe for the current user;
- device identity and enrollment state;
- storage/key availability failures as recoverable, explicit errors.

Security constraints:
- no plaintext fallback when protected storage or cryptographic key material is unavailable;
- never expose credentials, bearer tokens, raw encryption keys, decrypted operation envelopes or cryptographic signatures;
- never infer authorization from hidden UI;
- no cross-tenant data leakage in search, cached lists, notifications or offline queues;
- destructive restore/recovery operations require explicit confirmation and clear consequences;
- distinguish local persistence durability from central acceptance.

The PWA storage ADR accepts IndexedDB + WebCrypto as the browser architecture direction, but implementation is pending. It does not declare full record/metadata encryption, key lifecycle, backup/restore or production offline parity implemented. Do not design a “fully encrypted backup” success state as implemented unless a real API contract exists.

## 11. Interaction states and error handling

Every screen must include:
- initial loading and refresh;
- empty state with a relevant next action;
- field-level validation errors;
- request-level validation errors;
- authorization denied;
- not found;
- conflict;
- retryable infrastructure failure;
- offline/unavailable transport;
- stale data indication where applicable;
- success receipt only after confirmed Application result.

For journal posting, specifically represent unbalanced/invalid journal, inactive/unknown account, closed or missing fiscal period, unauthorized actor, journal not found, already posted, idempotency key conflict/in progress, and infrastructure failure when returned by Application. Never translate all errors into a generic “failed” toast.

Use accessible focus management for dialogs and preserve unsaved draft input when an operation fails.

## 12. Accessibility and quality

- WCAG AA contrast target.
- Full keyboard navigation, visible focus, logical RTL tab order.
- Semantic labels and descriptions for inputs.
- Accessible table headers and row context.
- Announced status/error updates.
- Status never conveyed by color alone.
- Reduced-motion support.
- Touch targets appropriate for mobile.
- Numeric and code fields remain selectable/copyable.
- Screen-reader labels for icon-only actions.

## 13. Design-tool handoff requirements

Generate:
1. the global application shell;
2. authentication/session surfaces only to the extent supported by current contracts;
3. chart of accounts, journal editor/detail, trial balance, financial statements and party reconciliation;
4. offline queue/sync monitor with all defined operation states;
5. desktop/tablet/mobile variants;
6. form, table, dialog, drawer, notification, error and empty-state components;
7. Persian RTL examples with Jalali dates and exact money formatting;
8. a reusable design system and component variants;
9. future ERP module placeholders clearly marked “planned / application contract pending”.

Do not implement domain calculations, authorization, persistence or synchronization inside the design file. Do not invent routes, endpoints, DTO properties or business rules. Every functional button must map to an existing Application use case; otherwise mark it as a non-functional placeholder pending contract definition.

## 14. Acceptance checklist

- [ ] UI respects Domain / Application / Infrastructure / Presentation boundaries.
- [ ] Every current screen is tied to a real command, query or DTO.
- [ ] No client-side accounting calculation or posting decision is introduced.
- [ ] Chart of accounts uses typed group/normal-side metadata, not heuristics.
- [ ] Journal posting uses the authoritative command and idempotency behavior.
- [ ] Trial balance and financial statements use Application DTOs.
- [ ] Party reconciliation exposes unassigned and unknown balances.
- [ ] Local draft, local commit, sync submission, server acceptance and conflict remain distinct.
- [ ] Offline workflows do not require network access for permitted local operations.
- [ ] Persian RTL, Jalali dates, exact Money, currency scale and debit/credit are correct.
- [ ] Planned ERP modules are not presented as implemented without contracts.
- [ ] No secret, tenant boundary or authorization rule is exposed to presentation logic.
- [ ] UI replacement does not require Domain/Application changes for visual-only work.
