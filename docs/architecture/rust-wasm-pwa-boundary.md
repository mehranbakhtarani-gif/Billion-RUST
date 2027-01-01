# Rust and WebAssembly boundary for the PWA

- Status: Accepted architectural direction; no WASM package or browser adapter is implemented yet.
- Date: 2027-01-01
- Scope: Billion-RUST installable PWA and shared accounting logic.

## Decision

Rust remains the primary implementation language for accounting invariants and trusted business logic. React + TypeScript is the presentation/runtime integration layer, not a replacement for Rust.

### Rust ownership

- `accounting-domain`: canonical accounting types, invariants, validation and deterministic calculations (Money, journal validation, ledger, financial statements and reconciliation).
- `accounting-application`: use-case orchestration, authorization boundaries, DTOs and ports. Keep it independent of browser APIs and UI frameworks.
- Server crates: authoritative authentication/authorization, database transactions, idempotency, final journal posting, tenant isolation and sync acceptance decisions.
- A future narrow WASM facade may expose selected deterministic domain operations to the browser. It must call the same `accounting-domain` implementation used by the server, not fork accounting rules in TypeScript.

### Browser ownership

- React + TypeScript owns rendering, navigation, forms, accessibility, responsive layout and transient presentation state.
- IndexedDB owns durable browser-local persistence through a browser infrastructure adapter.
- WebCrypto owns browser-native cryptographic primitives and CryptoKey handling. Do not reimplement WebCrypto through WASM merely to use Rust.
- Service Worker owns application-shell caching, offline launch and safe asset-version transitions. It must not become an accounting rules engine.
- Browser networking invokes documented API contracts; it does not bypass Application/server authorization or claim local state is centrally posted.

## WASM inclusion criteria

Use WASM only where shared Rust execution materially improves correctness or performance, such as deterministic accounting previews, complex domain validation, or reusable domain calculations. Keep simple formatting, form state, routing, browser APIs, IndexedDB, WebCrypto and service-worker lifecycle in TypeScript/browser APIs.

Do not expose database connections, server secrets, signing keys, tenant authorization decisions or privileged posting capabilities to WASM. A browser WASM result is advisory until the server independently validates and commits the operation.

## Interface constraints

- Expose a small, versioned facade with explicit input/output DTOs; do not bind the entire Application or Infrastructure workspace to JavaScript.
- Keep serialization stable and validate all untrusted browser inputs at the Rust boundary.
- Avoid blocking the browser main thread for expensive work; use a Web Worker for substantial WASM computation where justified.
- Keep the WASM artifact and all critical runtime assets locally bundled for offline use; no CDN-only runtime dependency.
- Use feature-gated target dependencies so native server builds do not acquire browser-only dependencies.
- Define error codes suitable for localization in the UI; do not make UI logic depend on Rust debug strings.
- Maintain parity tests proving that browser/WASM domain results match native Rust domain results for the same fixtures and edge cases.

## Security and accounting invariants

- WASM is not a security boundary against a compromised browser origin.
- Never trust client-side authorization, account balances, posting eligibility or calculated reports as authoritative.
- The server remains the sole authority for final journal posting and central ledger mutation.
- No sensitive local records are stored in Cache API or plaintext browser storage. IndexedDB + WebCrypto remains the persistence design.
- Keep secrets and key lifecycle operations in the browser's WebCrypto/platform boundary; do not embed long-lived secrets in the WASM binary.

## Delivery sequence

1. Keep Domain and Application free of browser dependencies and maintain native CI.
2. Add a minimal `accounting-wasm` facade only after choosing the first concrete shared use case.
3. Add WASM-target compilation and parity tests in CI without weakening native checks.
4. Integrate the facade through a typed TypeScript adapter; keep IndexedDB/WebCrypto in separate browser adapters.
5. Measure bundle size, startup cost and worker overhead before expanding WASM coverage.

## Non-goals

- Rewriting the PWA frontend in Rust.
- Replacing React/TypeScript with a Rust UI framework.
- Replacing IndexedDB or WebCrypto with a custom WASM storage/crypto implementation.
- Performing authoritative posting or privileged server operations inside the browser.
