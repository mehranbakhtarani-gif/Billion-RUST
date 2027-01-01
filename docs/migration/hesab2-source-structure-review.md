# Hesab2 Source Repository — Structural Review

**Review date:** 2027-01-01  
**Source repository:** `mehranbakhtarani-gif/Hesab2`  
**Reviewed ref:** `main`  
**Purpose:** Stage 1 only — map the source repository's structure and technical boundaries.  
**Explicitly out of scope:** detailed accounting-rule extraction, legacy behavior specifications, reference-test derivation, target architecture design, and implementation.

## 1. Repository snapshot

The source repository is a private-company accounting/ERP application implemented primarily in TypeScript and React. The inspected Git tree contains **277 files** (excluding directory entries). The root contains Vite/TypeScript configuration, an Express server entry point, package metadata and a small documentation folder. There is no root README.

The package scripts identify these main execution paths:

- `dev`: run `server.ts` through `tsx`.
- `build`: Vite production build.
- `start`: run the Express server in production mode.
- `lint`: TypeScript compiler check with `tsc --noEmit`.
- `test`: Node test runner through `tsx --test`.

The test command explicitly includes all **34** files currently present under `src/core/__tests__/`.

## 2. Top-level application structure

| Area | Observed location | Responsibility visible from structure |
|---|---|---|
| Browser entry | `src/main.tsx` | React root, PWA service-worker registration, install capture |
| Application composition | `src/App.tsx` | Login gate, lazy loading of authenticated shell, session boundary |
| Authenticated shell | `src/ui/AuthenticatedAppShell.tsx` | Main workspace navigation, global UI state, overlays and application hook composition |
| UI pages | `src/ui/pages/` | Overview, ledger, invoices, inventory, assets, parties, reports, operations and enterprise workspaces |
| UI components | `src/ui/components/` | Shared shell, dialogs, tables/panels, printing, sync, settings and feature-specific UI |
| Core domain | `src/core/domain/` | Shared types, accounting core/data/primitives and bank reconciliation module |
| Core services | `src/core/services/` | Application services and feature engines |
| Local persistence | `src/core/storage/` | localStorage persistence and IndexedDB vault |
| Synchronization | `src/core/sync/` | HLC, merge engine, sync database/manager, local-folder, Supabase and P2P modes |
| Authentication | `src/core/auth/`, `src/middleware/`, `src/lib/` | Local vault/RBAC, server request authentication and Firebase integration |
| Backend | `server.ts`, `src/server/` | Express server and HTTP route modules |
| Database | `src/db/` | Drizzle schema, PostgreSQL connection and cloud/workspace persistence |
| Tests | `src/core/__tests__/` | Core, security, synchronization, integration and feature regression tests |

## 3. UI and application composition

The browser starts in `src/main.tsx`, which mounts React and registers the production service worker. `src/App.tsx` composes the login gate and loads the authenticated shell dynamically. The shell delegates workspace loading through `src/ui/shell/lazyWorkspaces.ts` and the prefetch registry.

The tree contains 11 page/workspace modules and 92 component files under `src/ui/components/` (including nested feature folders). The UI is organized by broad workspaces and some feature-specific subfolders such as invoices, ledger, reports, parties, assets, commercial, header and settings.

The largest observed UI/application coordination files are:

- `src/ui/AuthenticatedAppShell.tsx`: approximately 53 KB.
- `src/hooks/useAccountingApp.ts`: approximately 105 KB.

These sizes indicate that shell orchestration and shared application state are concentrated in a small number of large files. This is a structural observation, not a judgment about individual accounting behaviors.

## 4. Core code organization

The `src/core/` tree separates domain, services, storage, synchronization, authentication and diagnostics at the folder level.

Notable file counts:

- Domain: 6 files.
- Services: 23 files.
- Storage: 2 files.
- Sync: 10 files.
- Auth: 4 files.
- Diagnostics: 3 files.
- Core tests: 34 files.

The largest domain file is `src/core/domain/accountingCore.ts` (approximately 214 KB). The central shared type catalogue is `src/core/domain/types.ts` (approximately 23 KB), while `accountingData.ts` and `accountingPrimitives.ts` are separate modules.

The folder layout suggests intended separation, but the import graph is not fully layered: `accountingCore.ts` imports `fxRevaluationEngine.ts` from the services folder. UI/application orchestration also imports core services directly. Therefore, the current folder names should not be treated as proof of strict dependency boundaries.

## 5. Persistence, synchronization and authentication surfaces

The source has more than one persistence/synchronization surface:

- Browser key/value persistence in `src/core/storage/localStorage.ts`.
- IndexedDB-backed vault and related device/mesh records in `src/core/storage/indexedDbVault.ts`.
- A separate synchronization data model and manager under `src/core/sync/`.
- Cloud workspace persistence through Drizzle/PostgreSQL in `src/db/`.
- Firebase client/admin integration under `src/lib/`, plus request middleware in `src/middleware/auth.ts`.

The sync folder contains distinct modules for HLC timestamps, merge handling, local-folder mode, Supabase mode/backup and WebRTC peer-to-peer mode. The server exposes cloud and rates route modules. The existence of these modules establishes the available integration surfaces; it does not, by itself, establish complete offline behavior or production readiness.

## 6. Backend and external dependencies

The backend entry point is `server.ts` (approximately 52 KB). It imports Express, Firebase/local-session authentication, Google GenAI and the cloud/rates routers. Database access is organized through Drizzle and PostgreSQL in `src/db/`.

The package manifest also includes React 19, Vite, Tailwind, PWA tooling, Motion, Firebase, Drizzle, PostgreSQL, Excel import/export, PDF generation and QR-code dependencies. This is a mixed browser application plus Node server repository, not a Rust-only or frontend-only project.

## 7. Tests and documentation inventory

The 34 core test files cover a broad range of named areas, including accounting data/integrity, audit rounds, authentication/vault, cloud sync, sync engine, ERP/CRM/procurement, FX, payroll/statutory exports, Excel, diagnostics, reports/BI and UI feedback.

The source `docs/` folder currently contains:

- `docs/roadmap.md`
- `docs/mesh-pairing-protocol.md`

There is no dedicated repository-level architecture guide or root README in the inspected tree. The roadmap is an implementation-progress document; it should not be mistaken for a complete architectural specification.

## 8. Structural findings and risks to carry into later stages

1. **Large central modules:** `accountingCore.ts`, `useAccountingApp.ts`, `AuthenticatedAppShell.tsx` and `server.ts` concentrate substantial responsibilities and will need careful boundary analysis before any port or rewrite.
2. **Cross-folder dependencies:** at least one domain-to-service import exists, so folder boundaries do not currently guarantee dependency direction.
3. **Multiple persistence paths:** browser storage, IndexedDB, sync storage and cloud PostgreSQL coexist; their ownership and consistency contracts must be mapped before changing persistence.
4. **Multiple authentication contexts:** local device/vault authentication, Firebase identity and Express request middleware coexist and should not be conflated.
5. **Multiple sync transports:** local-folder, Supabase and P2P modules are distinct integration surfaces, not one interchangeable transport.
6. **UI composition is workspace-oriented but state-heavy:** the main shell and shared application hook are large coordination points.
7. **Documentation gap:** the source tree has limited architecture documentation relative to the number of subsystems.

## 9. Stage 1 completion boundary

This document completes the **structural inventory** portion of Stage 1. It does not claim that legacy accounting rules, detailed feature parity, transaction invariants, or test expectations have been fully extracted. Those belong to the next stage and have deliberately not been performed in this review.

No source-repository files were modified as part of this review.
