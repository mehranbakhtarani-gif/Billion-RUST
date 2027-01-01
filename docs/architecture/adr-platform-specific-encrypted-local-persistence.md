# ADR: Platform-specific encrypted local persistence

- Status: Proposed
- Date: 2027-01-01
- Scope: Billion-RUST local/offline persistence only

## Context

The current Rust workspace contains a SQLx/SQLite local-store adapter, but it does not yet define a shipped desktop, mobile, or browser client. The source Hesab2 application has multiple persistence surfaces, including localStorage and IndexedDB, as well as separate synchronization storage. The migration must preserve offline workflows and must not assume that one physical database engine is available or optimal on every client.

The current local-store adapter encrypts operation payloads before persistence and wraps a workspace data-encryption key (DEK) with Argon2id-derived key material and AES-256-GCM. It does not encrypt the SQLite database file as a whole. Metadata such as tenant/device identifiers, revisions, states, cursors, indexes and outbox envelope JSON therefore remains outside payload encryption.

## Decision

1. Keep the application-facing local persistence contract storage-engine-neutral. Domain and Application layers must not depend on SQLite, IndexedDB, SQLCipher, browser APIs, or filesystem paths.
2. Treat native desktop/mobile and browser as separate storage capability profiles:
   - Native clients may use SQLite with full database encryption (SQLCipher or an equivalently reviewed encrypted SQLite build) when the product's platform and distribution/licensing decisions are confirmed.
   - Browser clients must use browser-native durable storage (IndexedDB initially; evaluate OPFS only if required) and encrypt every persisted sensitive record and metadata envelope with WebCrypto AES-GCM. Keys must be non-extractable where supported and derived/unwrapped through a reviewed browser-compatible key lifecycle. Do not claim browser storage is equivalent to SQLCipher file encryption.
3. Do not silently fall back from encrypted storage to plaintext storage. If the required cryptographic provider or key is unavailable, fail closed for protected operations and expose a recoverable, explicit error.
4. Keep payload-level authenticated encryption as defense in depth, but define coverage for all sensitive metadata, indexes, outbox/inbox entries, cursors, snapshots, and backup manifests. Indexing must use keyed tokens or other leakage-reviewed mechanisms where plaintext lookup would disclose sensitive values.
5. Backups must be produced through a database-consistent snapshot/export API, encrypted independently with authenticated encryption, versioned, integrity-checked, and restorable only after validation. Copying a live SQLite main file without coordinating WAL is prohibited.
6. Preserve local-first transaction semantics: a locally committed accounting operation and its durable outbox record must be committed atomically. Server acceptance/posting remains a separate authoritative workflow.

## Consequences

- The current SQLite adapter remains a native-platform candidate, not a universal client storage implementation.
- A storage port and platform adapters are required before wiring a real UI/client.
- SQLCipher integration may require replacing or isolating the current SQLx SQLite driver; SQLx's current SQLite feature configuration does not itself prove SQLCipher support.
- SQLCipher distribution/licensing, platform packaging, key storage, recovery, and upgrade compatibility must be reviewed before selecting a concrete native build.
- Browser persistence needs its own threat model, quota/eviction handling, transaction model, key persistence/recovery and migration tests.
- No plaintext fallback is permitted for production data.
- This ADR does not declare encryption, backup, restore, or cross-platform offline parity implemented.

## Alternatives considered

- One SQLite implementation for all clients: rejected because browser persistence and native filesystem access have different platform constraints.
- Payload-only encryption: rejected as the final security boundary because sensitive metadata and indexes remain visible.
- Plain SQLite protected only by OS disk encryption: rejected as the sole application-level control because it does not provide consistent portable database-level protection or controlled backup encryption.
- Immediate adoption of SQLCipher everywhere: deferred because there is no confirmed client matrix, and browser support, SQLx integration, packaging and licensing have not been resolved.

## Required validation before implementation is considered complete

- Confirm target clients and supported OS/browser versions.
- Select and review native encrypted SQLite implementation and its license/distribution obligations.
- Specify browser key lifecycle, durable storage, quota and recovery behavior.
- Define encrypted backup format, versioning, key recovery and atomic restore procedure.
- Test crash consistency, tampering, wrong-key behavior, migration, restore and offline operation without network access.
