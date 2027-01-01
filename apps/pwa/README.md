# Billion-RUST PWA browser foundation

This package currently provides browser-side persistence and workspace-key lifecycle primitives. It is a library foundation, not yet a complete PWA application shell: there is no React entry point, router, login/logout flow, tenant selector or service-worker bootstrap in this package.

## Implemented

- WebCrypto AES-256-GCM record encryption with authenticated context binding.
- IndexedDB storage for encrypted records and wrapped DEK envelopes.
- Atomic local revision/outbox writes, with a session-bound commit API.
- Session-bound encrypted-record reads.
- Rust Argon2id KDF compiled to browser WASM and generated wasm-bindgen glue in CI.
- A module Worker that derives the KEK and imports it as a non-extractable AES-GCM CryptoKey.
- Versioned DEK envelope creation and unwrap, with tenant/device/envelope AAD binding.
- In-memory workspace key session with locked/unlocking/unlocked states and cooperative operation leases.
- Lock-only BroadcastChannel coordination across tabs.
- `WorkspaceKeyLifecycle` enrollment and unlock orchestration: persist-before-activate, insert-only envelope creation, cross-tab lock before activation, and unlock from stored envelope.

## Current API flow

- Open `IndexedDbLocalStore` using `IndexedDbLocalStore.open(databaseName)`.
- Create one `WorkspaceKeySession` per active workspace context.
- Create a `WorkspaceKeyTabCoordinator` with an opaque, non-identifying channel scope.
- Construct `WorkspaceKeyLifecycle(store, session, coordinator)`.
- Use `createAndActivate(...)` for enrollment and `unlockFromStore(...)` for unlock.
- Route every lock, logout and tenant-switch transition through `WorkspaceKeyLifecycle.lock()` (or the same mandatory coordinator) before changing active workspace context. Do not call the bare session lock where cross-tab propagation is required.
- Close the IndexedDB store, KDF worker client and tab coordinator when disposing the owning runtime.

The application-level composition root and its logout/tenant-switch integration do not exist yet; the steps above describe the intended integration contract, not an already wired application flow.

## Security and production limitations

The key lifecycle ADR remains Proposed. The current Argon2id parameters (19 MiB, two iterations, one lane) mirror the native implementation only for parity evaluation; they are not an approved browser production policy. The tests that substitute SHA-256 are test doubles only; production KDF must use the Rust/WASM Argon2id Worker.

The active DEK is a non-extractable CryptoKey held in memory. This does not mitigate XSS or malicious same-origin scripts. Buffer clearing is best-effort, not guaranteed zeroization. Lease cancellation is cooperative: already-started WebCrypto work cannot be forcibly cancelled.

Recovery, rotation, device replacement, finalized passphrase policy, nonce uniqueness across tabs/restarts/restores, encrypted metadata/indexes, backup/restore, quota recovery, service worker, offline UI, application bootstrap, server sync and independent security review remain outstanding. No plaintext fallback is provided.

Monetary values must be serialized exactly and must never pass through JavaScript floating point.

CI builds the WASM glue into `src/generated` before TypeScript checks, unit tests, Playwright browser tests and Vite bundling. Run `npm install`, `npm run check`, `npm test`, `npm run test:browser` and `npm run build` from this directory.


## Workspace runtime composition root

A browser-side composition root is now available:

```ts
import { createWorkspacePwaRuntime } from "@billion-rust/pwa";

const runtime = await createWorkspacePwaRuntime({
  databaseName: "billion-rust-local",
  // Generate/provision an opaque, non-identifying scope shared by tabs
  // belonging to this workspace. Never put tenant/user secrets here.
  opaqueWorkspaceChannelId: opaqueWorkspaceScope
});

// Enrollment:
await runtime.createAndActivate(passphraseBytes, keyEnvelopeContext);

// Later unlock:
await runtime.unlockFromStore(passphraseBytes, keyEnvelopeContext);

// Before logout or changing the active tenant/workspace:
runtime.lock();

// When disposing the browser runtime:
runtime.dispose(); // locks, broadcasts lock, terminates KDF worker, closes IDB
```

The runtime exposes the local store and a least-privilege session lease view. It keeps key activation and lock coordination inside the composition root. A received cross-tab lock also invalidates pending lifecycle operations, including an enrollment waiting on IndexedDB persistence. The opaque channel scope must be stable across tabs for the same workspace and different across unrelated workspaces; it is not an authentication or authorization boundary.

This is the composition root for the encrypted local-store/key subsystem only. It does not implement a React app shell, login/identity provider, server session, tenant selector, navigation, Service Worker, online sync, or production logout flow. The host application must call `runtime.lock()` before changing authenticated identity or active tenant, then dispose/recreate the runtime for the new context. The envelope is retained on ordinary logout/lock so the workspace can be unlocked again; account/device revocation and secure deletion require separate workflows.

Tests use a SHA-256 test KDF double only. Production use must use the generated Rust/WASM Argon2id KDF Worker; the runtime's default factory does this.
