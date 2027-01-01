# PWA browser persistence foundation

This package is the browser-specific persistence boundary for the installable PWA. It is independent of React, Rust Domain, Rust Application and the server.

## Implemented in this slice

- WebCrypto AES-256-GCM record encryption with authenticated context binding for tenant, device, opaque record ID, schema version and purpose.
- Non-extractable AES-GCM key generation for tests and future key-provider integration.
- IndexedDB storage of opaque record IDs and encrypted envelopes only; no plaintext tenant/device identifiers or business indexes are written.
- Revision and sync-outbox envelopes are encrypted before a single IndexedDB read-write transaction and then written together atomically.
- Tampering and authenticated-context mismatch fail closed.

## Explicit limitations

This is a foundation, not production-ready offline storage. Key persistence, wrapping, unlock/recovery/rotation, nonce lifecycle across key restore, keyed indexes, multi-tab coordination, quota/eviction recovery, migrations, backup/restore, service worker, offline UI and sync integration are not implemented. Random 96-bit GCM nonces are generated with WebCrypto; production key lifecycle and nonce-use limits require a separate reviewed design before high-volume use. No plaintext fallback is provided.

The caller must supply canonical serialized bytes. Monetary values must remain exact strings/integer representations; callers must not serialize money through JavaScript floating point.

Run npm install, npm run check and npm test from this directory.
