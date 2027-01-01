# Hesab2 Feature-Parity Inventory

- Status: baseline inventory completed; detailed behavioral extraction and implementation remain in the feature slices below.
- Source repository: `mehranbakhtarani-gif/Hesab2`, branch `main`.
- Source tree reviewed at: `main` (2027-01-01).
- Target repository: `mehranbakhtarani-gif/Billion-RUST`, working branch `feat/accounting-domain-kernel`.
- Rule: this inventory is additive. No listed capability is approved for removal, simplification, or behavioral change.
- Rule: each capability must retain its observable business behavior, validation, calculations, import/export, reports, permissions, audit trail, and offline behavior unless the owner explicitly approves a change after a documented comparison.
- Rule: test fixtures are not production seed data. No sample company, account, invoice, journal, stock or transaction may be inserted into runtime stores.

## Status legend

- **Inventory complete**: the capability family is identified from source navigation, types, modules or tests.
- **Behavior extraction pending**: detailed rules, edge cases, workflows and parity tests must be extracted before implementation.
- **Target partial**: some foundational pieces exist in Billion-RUST, but this does not mean feature parity.
- **Not started**: no corresponding production use case is implemented in the target.

## Capability matrix

| ID | Capability family | Source evidence in Hesab2 | Required behavior to preserve | Billion-RUST status |
|---|---|---|---|---|
| CORE-01 | Company/workspace and fiscal-year setup | `src/core/domain/types.ts`, `src/hooks/useAccountingApp.ts`, `src/ui/AuthenticatedAppShell.tsx` | Company profile, fiscal-year selection/history, initial setup, settings and company-scoped data | Behavior extraction pending |
| CORE-02 | Chart of accounts | `src/core/domain/accountingCore.ts`, `src/ui/pages/ExtraModulesWorkspace.tsx`, accounting integrity tests | Group/ledger/subsidiary/detail hierarchy, parent constraints, nature, active state, party requirements, Excel/Holoo import | Target partial: typed chart and validation |
| CORE-03 | Journals and vouchers | `src/ui/pages/LedgerWorkspace.tsx`, `src/ui/components/modals/NewJournalModal.tsx`, `src/core/domain/types.ts` | Draft/edit/copy/reverse/post, voucher types, multi-line entries, attachments, cost center/project/party, opening/closing vouchers, print and search | Target partial: journal domain and posting |
| CORE-04 | Approval workflow | `src/ui/components/ledger/ApprovalWorkflowPanel.tsx`, `src/core/domain/types.ts` | Pending/approved/rejected states, approver identity/time, permissions and auditability | Not started |
| CORE-05 | General ledger and subsidiary ledger | `src/ui/pages/ReportsWorkspace.tsx`, `src/core/domain/accountingCore.ts` | Account movements, opening/turnover/closing, party detail, date filters, traceability and exports | Target partial: GL/trial balance |
| CORE-06 | Financial statements and closing | `src/core/services/enterpriseParityChecks.ts`, `src/ui/pages/ReportsWorkspace.tsx` | Balance sheet, P&L, direct/indirect cash flow, ratios, closing checklist, fiscal-year close/open and retained earnings | Target partial: basic statements only |
| CORE-07 | Audit and integrity | `src/core/diagnostics/`, `src/core/__tests__/accountingIntegrity.test.ts`, `src/ui/components/DiagnosticsPanel.tsx` | Integrity scans, audit log, traceability, anomaly detection and safe correction paths | Target partial: posting audit events |
| SALES-01 | Sales invoices | `src/ui/pages/InvoicesWorkspace.tsx`, `src/ui/components/invoices/` | Invoice types, line pricing, discounts, VAT, payment terms, due dates, statuses, price tiers, returns, print/PDF/thermal receipt, send/share | Not started |
| SALES-02 | Purchase invoices | `src/ui/pages/InvoicesWorkspace.tsx`, `src/core/services/holooExcelImport.ts` | Purchase entry, supplier balances, landed cost, returns, payment settlement, stock and journal effects | Not started |
| SALES-03 | Proforma, returns and waste | `InvoiceType` in `src/core/domain/types.ts`, invoice workspace | Proforma, sale/purchase returns, waste, references and inventory/accounting consequences | Not started |
| SALES-04 | Tax and Moadian | `src/core/domain/types.ts`, `src/core/services/payrollStatutoryExport.ts`, invoice workspace | Tax invoice types/patterns, identifiers, corrective references, submission states, confirmation and rejection details | Not started |
| SALES-05 | Customer pricing and commissions | `src/core/services/enterpriseEngines.ts`, `src/core/domain/types.ts` | Wholesale/partner/retail/VIP price tiers, broker, commission, discounts and effective pricing | Not started |
| SALES-06 | Sales pipeline and orders | `src/ui/components/invoices/SalesPipelineBoard.tsx`, `src/ui/pages/EnterpriseSuiteWorkspace.tsx` | Sales orders, cartable, pipeline stages and conversion to invoices | Not started |
| PARTY-01 | Parties and contacts | `src/ui/pages/PartiesWorkspace.tsx`, `src/core/domain/types.ts` | Customer/vendor/both/broker, identity/contact/address, opening balance, credit limits, blocked/limited status | Not started |
| PARTY-02 | Customer account statements and confirmations | `src/ui/pages/PartiesWorkspace.tsx`, party components | Detailed statement, balance certificate, printable/shareable confirmation and aging | Not started |
| PARTY-03 | CRM and support | `src/ui/components/parties/`, `src/core/services/crmAndProcurementEngine.ts` | CRM pipeline, customer/supplier portal, support tickets, credit risk and follow-up | Not started |
| INV-01 | Items and catalog | `src/ui/pages/InventoryWorkspace.tsx`, `src/core/domain/types.ts` | Item master, categories, SKU/barcode, units, alternate units, product attributes and price catalog | Not started |
| INV-02 | Warehouses and stock movements | `src/ui/pages/InventoryWorkspace.tsx`, `src/ui/pages/OperationsWorkspaces.tsx` | Multiple warehouses, receipts/issues/transfers, warehouse slips, stocktaking and stock balances | Not started |
| INV-03 | Costing and traceability | `src/ui/pages/InventoryWorkspace.tsx`, `src/core/services/enterpriseEngines.ts` | FIFO layers, cost of goods, lots/batches, serials, cardex and historical traceability | Not started |
| INV-04 | Inventory planning | `src/ui/pages/InventoryWorkspace.tsx`, inventory components | Reorder point, low-stock alerts, stock filters, barcode labels and catalog pricing | Not started |
| INV-05 | Production and subcontracting | `src/ui/pages/OperationsWorkspaces.tsx`, `src/ui/components/EnterpriseInventoryOpsPanels.tsx` | BOM/formulas, raw materials, WIP, production batches/dye lots, subcontract jobs, yield and cost | Not started |
| TREAS-01 | Cash, bank, POS and petty cash | `src/ui/pages/AssetsWorkspace.tsx`, `src/ui/pages/OperationsWorkspaces.tsx` | Cash accounts, bank accounts, POS, petty cash funds, receipts/payments, replenishment and reconciliation | Not started |
| TREAS-02 | Cheques and promissory notes | `src/ui/pages/AssetsWorkspace.tsx`, `src/ui/components/EnterpriseTreasurySmsPanels.tsx` | Receivable/payable, Sayad ID, status lifecycle, endorsement, deposit, discount, replacement, reminders and printing | Not started |
| TREAS-03 | Loans and installments | `src/ui/pages/OperationsWorkspaces.tsx`, `src/core/domain/types.ts` | Bank loans, schedules, installment plans, settlement and accounting effects | Not started |
| TREAS-04 | Bank reconciliation and cashflow | `src/core/domain/accountingBankReconcile.ts`, `src/ui/components/modals/BankReconcileModal.tsx` | Statement import, matching, unmatched items, reconciliation and cashflow calendar | Not started |
| ASSET-01 | Fixed assets | `src/ui/pages/AssetsWorkspace.tsx`, `src/ui/components/assets/` | Asset register, acquisition, depreciation, disposal, lifecycle, location and audit | Not started |
| FX-01 | Foreign currencies and revaluation | `src/core/services/fxRevaluationEngine.ts`, `src/ui/components/FxRevaluationModal.tsx` | Currency balances, rates, realized/unrealized FX, revaluation and gain/loss journals | Not started |
| HR-01 | Employees and payroll | `src/ui/pages/ExtraModulesWorkspace.tsx`, `src/core/services/enterpriseEngines.ts` | Employee files, statutory payroll tables, benefits/deductions, overtime/leave, payroll journals and exports | Not started |
| HR-02 | Statutory exports | `src/core/services/payrollStatutoryExport.ts`, payroll components | Required official formats, validation, period-specific statutory parameters and export history | Not started |
| COM-01 | Procurement and RFQ | `src/ui/components/commercial/`, `src/core/services/crmAndProcurementEngine.ts` | Supplier management, RFQ, purchase orders, quotation comparison and receiving | Not started |
| COM-02 | Import/customs and landed costs | `ImportDossier`, `src/ui/pages/ExtraModulesWorkspace.tsx` | Cotage/import dossiers, customs, foreign currency, duties, freight, clearance and landed-cost allocation | Not started |
| COM-03 | Contracting and consignment | `src/ui/components/EnterpriseContractsSalesPanels.tsx`, Enterprise Suite | Contracts, progress statements, contractor costs, consignment inventory and settlement | Not started |
| COST-01 | Cost centers, budgets and projects | `CostCenterRecord`, reports and extra modules | Cost-center hierarchy, budget vs actual, project/contract allocation and reporting | Not started |
| REPORT-01 | Financial and operational reports | `src/ui/pages/ReportsWorkspace.tsx`, `src/ui/components/reports/` | Trial balance, statements, aging, cashflow, ratios, ABC, account review, dynamic report builder and BI | Target partial: core financial reports |
| REPORT-02 | Analytics and forecasting | `src/core/services/aiBusinessInsights.ts`, `src/core/services/portalSchemaBiEngine.ts` | Dashboards, trend analysis, predictive BI, drill-down and source traceability | Not started |
| AI-01 | AI assistant and business insights | `src/core/services/aiAdvancedCopilot.ts`, `src/core/services/aiOmniscientBridge.ts`, AI UI components | Assistant, explainable insights, safe commands, Excel assistance and permission-aware data access | Not started |
| AUTH-01 | Users, roles and permissions | `src/core/auth/`, `src/core/domain/types.ts`, `src/ui/pages/LoginGate.tsx` | User lifecycle, roles, granular permissions, PIN/authentication, active/inactive state and authorization | Target partial: tenant identity and permission foundation |
| AUTH-02 | Audit log and device sessions | `src/ui/components/GlobalModals.tsx`, `src/core/auth/` | Operator actions, device identity, session/device management and security events | Target partial: server posting audit only |
| OFF-01 | Local-first storage and offline use | `src/core/storage/`, `src/core/sync/`, `src/hooks/useOnlineStatus.ts` | Local data access and allowed workflows while disconnected; no online dependency for local work | Partial: durable SQLite local journal + outbox vertical slice exists; full offline reads/writes across all workspaces and browser IndexedDB integration remain open |
| OFF-02 | Encrypted vault and local backup | `src/core/auth/authVault.ts`, `src/core/auth/vaultCrypto.ts`, `src/core/storage/indexedDbVault.ts`, `src/core/sync/supabaseBackup.ts` | Encryption at rest, key lifecycle, encrypted backup/restore, recovery and integrity checks | Partial: AES-256-GCM payload encryption, Argon2id local key wrapping, Ed25519 device keys and KMS metadata/unwrap ports exist; OS keystore, production KMS, key delivery/recovery/rotation and encrypted backup/restore remain open |
| SYNC-01 | Outbox/inbox and multi-device sync | `src/core/sync/syncDb.ts`, `src/core/sync/syncManager.ts`, `src/core/services/cloudSyncService.ts` | Durable outbox/inbox, idempotent delivery, cursors, retries, acknowledgements, crash recovery and device identity | Partial: signed device enrollment, PostgreSQL pending ingress, server Domain validation, immutable decisions, accepted-only pull, bounded retry/backoff, tenant scheduler and reusable worker runtime; concrete KMS provider, deployed worker, client integration, lease renewal and crash/recovery scenarios remain open |
| SYNC-02 | Conflict detection and resolution | `src/core/sync/mergeEngine.ts`, `src/ui/components/CloudConflictModal.tsx`, `src/ui/components/ParityOverlays.tsx` | Preserve conflicting drafts/events, explicit resolution, no blind last-write-wins for accounting | Partial foundation: immutable terminal conflict decisions and append-only local revisions exist; full conflict-resolution commands/UI, revision-history acceptance and cross-device resolution tests remain open |
| SYNC-03 | Peer-to-peer and local-folder modes | `src/core/sync/p2pWebRtcMode.ts`, `src/core/sync/localFolderMode.ts`, `src/ui/components/settings/SettingsP2PTab.tsx` | Device pairing, peer transport, local-folder backup/sync and operational diagnostics | Behavior extraction pending |
| SYNC-04 | Supabase/cloud sync and invitations | `src/core/sync/supabaseMode.ts`, `src/core/sync/types.ts`, `src/core/services/cloudSyncService.ts` | Cloud sync, invitations, per-device state, backup and recovery; provider-specific behavior must be documented before adapter selection | Behavior extraction pending |
| SYNC-05 | Three-device mesh and relay | `docs/roadmap.md`, `docs/mesh-pairing-protocol.md`, `server.ts`, `src/server/cloudRoutes.ts` | Symmetric peer topology, encrypted batches, signed device identity, relay, ACK routing, pairing and restart recovery | Prototype behavior; production acceptance pending |
| IO-01 | Excel/Holoo import and export | `src/core/services/holooExcelImport.ts`, `src/core/services/exportUtils.ts` | Templates, parsing, validation, error reporting, mapping and import/export for all supported record families | Not started |
| IO-02 | Printing, PDF and thermal receipts | Workspace and `src/ui/components/PrintableDocumentSheet.tsx`, `ThermalReceiptSheet.tsx` | Persian layouts, paper sizes, invoice/voucher/cheque/report print, PDF and thermal output | Not started |
| UI-01 | User experience and accessibility | `src/ui/`, `src/ui/theme/tokens.css`, `src/index.css` | All workspaces, responsive desktop/mobile, RTL, keyboard shortcuts, search, filters, table preferences, motion and accessibility | UI specification pending |
| SYS-01 | Settings, customization and schema | `src/ui/components/SettingsModal.tsx`, `src/ui/components/CustomizationStudioDrawer.tsx`, settings components | Company preferences, document templates, custom fields, configurable schemas, RBAC and layout preferences | Not started |
| SYS-02 | Diagnostics and system health | `src/core/diagnostics/`, `src/ui/components/DiagnosticsPanel.tsx`, `SystemUtilityModals.tsx` | Health checks, repair guidance, logs, safe utilities and data integrity diagnostics | Not started |

## Cross-cutting compatibility requirements

These apply to every applicable feature and are not optional extras:

1. Persian and Arabic digit normalization, Persian labels, RTL layout, Jalali dates and fiscal-year boundaries.
2. Exact currency, rounding, tax, discount, commission, cost and quantity semantics. Every legacy tolerance or automatic adjustment must be documented and tested; it must not be silently changed.
3. Stable IDs, tenant isolation, role/permission checks, auditability and data provenance.
4. Offline behavior, local durability, encryption, backup/restore, synchronization and explicit conflict states where applicable.
5. Search, filters, sort, saved presets, bulk operations, Excel/Holoo import/export, print/PDF/thermal output where present in the source workflow.
6. Responsive desktop/mobile operation, keyboard shortcuts, accessibility and user customization.
7. No production sample/demo data. Tests and fixtures must be isolated from runtime startup and production migrations.

## Migration gates

A feature is not considered migrated merely because a similarly named Rust type or database table exists. Before marking any row complete, its slice must include:

- Source-file and test review, including all related helper/service modules.
- A written legacy behavior specification and an explicit list of intentional differences (normally empty).
- Domain invariants and edge-case tests, including Persian/Jalali, precision, currency, permissions and offline cases as applicable.
- Application contracts and authorization rules.
- Infrastructure migrations/adapters and integration tests where persistence or external systems are involved.
- Offline/local transaction and synchronization behavior where the feature is usable offline.
- API/UI contract and presentation-independent tests.
- CI passing on the working branch.

## Source review index

Primary source areas inspected for this baseline:

- `src/core/domain/` and `src/core/domain/types.ts`
- `src/core/services/` including accounting, enterprise, FX, CRM/procurement, AI, import/export and sync services
- `src/core/storage/`, `src/core/auth/`, `src/core/sync/`, `src/core/diagnostics/`
- `src/ui/pages/`, `src/ui/components/`, `src/ui/shell/`
- `src/hooks/`, `src/db/`, `src/server/`, `server.ts`
- `src/core/__tests__/` including accounting, parity, security, sync, payroll, import/export and enterprise tests
- `docs/roadmap.md` and `docs/mesh-pairing-protocol.md`

This baseline is a navigation-level inventory, not a claim that every individual rule in all source files has already been extracted. Detailed extraction is performed as each feature slice is migrated.
