# PWA browser persistence foundation

This package is the browser-specific persistence boundary for the installable PWA. It is independent of React, Rust Domain, Rust Application and the server.

## Implemented

- WebCrypto AES-256-GCM record encryption with authenticated context binding.
- IndexedDB storage of encrypted envelopes and atomic revision/outbox writes.
- Rust Argon2id KDF compiled to browser WASM and generated wasm-bindgen glue in CI.
- A module Worker initializes the WASM module, derives the KEK, imports it as a non-extractable AES-GCM CryptoKey using WebCrypto, clears transient typed arrays best-effort, and returns only the CryptoKey handle.
- Typed Worker client transfers private copies of passphrase/salt buffers and validates the returned CryptoKey.
- Vite bundles the Worker and WASM module for the browser package.

## Key lifecycle status

The proposed key lifecycle and threat model are documented in [`adr-pwa-key-lifecycle.md`](../../docs/architecture/adr-pwa-key-lifecycle.md). That ADR remains Proposed. The Worker now performs KDF and KEK import, but DEK generation/wrapping, persistent key envelope, unlock, lock, recovery, rotation and device replacement are not implemented.

## Security and production limitations

The current Argon2id parameters (19 MiB, two iterations, one lane) mirror the native implementation only for parity evaluation; they are not an approved browser production policy. Mobile performance and memory benchmarks, supported-browser testing and an independent security review remain required.

The returned CryptoKey is non-extractable but can still be used by same-origin code while unlocked. This does not mitigate XSS or malicious same-origin scripts. JavaScript/WASM buffer clearing is best-effort, not guaranteed zeroization. No plaintext fallback is provided.

This is not production-ready offline storage. Nonce lifecycle across tabs/restarts/restores, full key lifecycle, encrypted backup/restore, metadata/index leakage review, quota recovery, Service Worker, offline UI and server sync integration remain outstanding. Monetary values must be serialized exactly and must never pass through JavaScript floating point.

CI builds the WASM glue into `src/generated` before TypeScript checks and Vite bundling. Run `npm install`, `npm run check`, `npm test` and `npm run build` from this directory.
