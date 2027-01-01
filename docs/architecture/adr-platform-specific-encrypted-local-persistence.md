# ADR: PWA encrypted local persistence

- Status: Accepted for the PWA client architecture; initial record-encryption and IndexedDB transaction foundation implemented; key lifecycle and production security validation remain pending.
- Date: 2027-01-01
- Scope: Billion-RUST installable Progressive Web App (PWA), browser storage, offline runtime and local data protection.

## Context

The product target confirmed by the user is a PWA. Desktop and mobile usage therefore means supported browsers running the same responsive, installable web application; separate native desktop/mobile binaries are not current targets. The client must remain usable for permitted workflows without network access and synchronize securely with the central authoritative server after connectivity returns.

The current Rust workspace contains a SQLx/SQLite local-store adapter. That adapter is not the browser persistence implementation and must not be treated as directly usable by a PWA. The current adapter encrypts operation payloads and wraps a workspace data-encryption key (DEK), but it does not encrypt the SQLite database file as a whole. Browser persistence requires a distinct implementation.

## Decision

1. **PWA is the target client.** Design and validate the client for supported desktop and mobile browsers with PWA installation, service-worker-controlled application-shell caching and offline launch. Do not add native-only storage requirements as product blockers unless the target changes.
2. **Use IndexedDB as the primary durable browser store.** Keep the Application-facing local persistence contract independent of IndexedDB and browser APIs. Evaluate OPFS only if measured performance, transaction or capacity requirements justify it; it is not the initial default.
3. **Use WebCrypto for browser cryptography.** Use authenticated encryption (AES-GCM) for every persisted sensitive record and metadata envelope, not only operation payloads. Define explicit AAD binding tenant, device, record/operation identity, schema version and purpose. Use cryptographically secure random nonces with strict non-reuse guarantees.
4. **Treat metadata and indexes as sensitive.** Encrypt tenant/device identifiers, aggregate IDs, revisions, operation states, timestamps where sensitive, cursors, snapshots, inbox/outbox entries and backup manifests. Where lookup is required, use reviewed keyed indexes/tokens or accept a documented leakage profile; do not silently index plaintext sensitive values.
5. **Define browser key lifecycle before production use.** Specify first-use key generation, unlock, wrapping, persistence, recovery, rotation, logout/lock, multi-tab coordination and device replacement. Non-extractable CryptoKey storage may be used where supported, but it is not by itself protection against same-origin script compromise or XSS. Never persist bearer or refresh tokens in the offline database.
6. **No plaintext fallback.** If IndexedDB, WebCrypto, required key material or integrity validation is unavailable, protected operations must fail closed with an explicit recoverable error. Do not fall back to localStorage or unencrypted IndexedDB.
7. **Handle browser durability honestly.** Request persistent storage where supported and handle quota exhaustion, eviction, private-browsing restrictions, browser data clearing and interrupted writes. Browser storage persistence is not an absolute guarantee; communicate backup/recovery requirements and test supported browser versions.
8. **Preserve atomic local-first semantics.** A locally committed accounting operation and its durable encrypted outbox entry must be committed atomically in one IndexedDB transaction. Local commit is not central acceptance or posting. Server acceptance/posting remains authoritative.
9. **PWA offline delivery.** Cache only versioned application shell assets and explicitly approved static resources in the service worker. Do not cache authenticated API responses or sensitive accounting data in the Cache API as an unencrypted substitute for the encrypted IndexedDB store. Define safe update/activation behavior so an application update cannot strand or reinterpret pending operations.
10. **Encrypted backup and restore.** Export a consistent, versioned snapshot, encrypt it independently with authenticated encryption, authenticate its manifest, and validate it fully before restore. Restore must be atomic or use a staging-and-swap strategy with rollback; never overwrite existing local data before validation succeeds.

## Consequences

- IndexedDB + WebCrypto is the PWA persistence direction. An initial TypeScript AES-GCM record-envelope and atomic revision/outbox write foundation exists under `apps/pwa`; this does not implement full metadata/index encryption, key lifecycle, recovery, backup/restore or production offline readiness.
- The existing SQLite local-store crate remains a reference/possible future adapter and must not be wired directly into browser runtime.
- Application and Domain remain free of browser APIs; browser-specific code belongs behind Infrastructure/platform ports.
- The frontend must bundle all critical runtime assets locally; CDN-only fonts, scripts or icons would break reliable offline launch.
- The PWA needs explicit service-worker versioning, update coordination, storage quota/eviction handling and multi-tab locking.
- Browser storage is exposed to same-origin script execution risks. CSP, dependency hygiene, XSS prevention, origin isolation and secure session design are part of the storage threat model.
- This ADR does not declare full encryption, key recovery, backup/restore, offline parity or production PWA support implemented.

## Alternatives considered

- **SQLCipher/SQLite as the PWA default:** rejected because a browser PWA does not have the same filesystem and native SQLite integration model as desktop/mobile binaries.
- **localStorage:** rejected for accounting persistence because it lacks the transactional and structured storage model required for durable atomic outbox writes.
- **Cache API for accounting records:** rejected as the primary data store; it is intended for cacheable resources, not transactional encrypted accounting state.
- **Payload-only encryption:** rejected because sensitive identifiers, revisions, state, indexes and sync metadata would remain exposed.
- **Plaintext fallback:** rejected because it would silently violate the product's data-protection boundary.

## Required validation before production readiness

- Define the supported browser/version matrix and PWA installation/offline behavior.
- Specify and review key lifecycle, recovery, device replacement and same-origin compromise threat model; proposed design is recorded in `adr-pwa-key-lifecycle.md` and is not yet accepted.
- Implement encrypted IndexedDB records, metadata and leakage-reviewed indexes.
- Test nonce uniqueness, wrong-key, tampering, interrupted transactions, quota exhaustion, eviction and multi-tab concurrency.
- Test service-worker cold start and offline launch after installation, safe application updates and pending-outbox compatibility.
- Define and test encrypted backup, validation, restore and rollback.
- Verify full offline workflows without network access and subsequent idempotent synchronization with the central server.
