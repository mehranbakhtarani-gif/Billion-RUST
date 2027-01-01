# ADR: PWA workspace DEK rotation and crash-safe migration

- Status: Proposed; design only, not implemented.
- Date: 2027-01-01
- Scope: Rotation of the PWA's local data-encryption key (DEK), including encrypted IndexedDB records and the sync outbox.

## Context and terminology

Two operations must not be conflated:

1. **KEK rewrap** changes the passphrase or KDF parameters while preserving the DEK. Only the wrapped DEK envelope changes; record ciphertext does not.
2. **DEK rotation** creates a new random DEK and re-encrypts every record protected by the old DEK. This is a data migration and must be crash-safe.

The current prototype stores one wrapped envelope per envelope ID and encrypted records in one IndexedDB object store. Record AAD binds the tenant, device, record ID, schema version and purpose, but does not yet bind a key-generation identifier. Therefore current records cannot safely support overlapping old/new DEK generations without a format extension.

## Decision proposed

Do not implement in-place or best-effort DEK replacement. Implement an explicit, resumable, staged generation migration with an atomic active-generation pointer.

### Required metadata and format changes

- Introduce a monotonically increasing local key-generation identifier. It is an opaque non-secret value, not a key fingerprint.
- Persist the generation identifier with each encrypted record and include it in record AAD. A mismatch between stored generation and expected generation must fail authentication.
- Persist a workspace manifest containing the active generation, rotation state, source generation, target generation and a migration cursor/checkpoint. The manifest is integrity-protected by a separately specified mechanism; it must not be trusted merely because it is local metadata.
- Store wrapped DEK envelopes by generation, retaining both source and target envelopes while migration is in progress.
- Version the IndexedDB schema and record envelope format. Never reinterpret old records as if they were written under the new AAD format; provide an explicit compatibility reader and migration.

### Rotation protocol

1. Acquire a workspace-wide rotation lease across tabs. If the lease cannot be established or its owner becomes ambiguous, stop and require recovery rather than allowing two writers.
2. Lock ordinary protected writes and sync-outbox mutation for the duration of the migration. Reads may continue against the source generation. All tabs must acknowledge the rotation lock; a tab that cannot be reached is not considered safely quiesced.
3. Derive the KEK and create a fresh target DEK and wrapped envelope using a fresh salt and fresh wrapping nonce. Persist the target envelope and a preparing manifest state before copying any records.
4. Copy each source record into a separate staging generation. Decrypt with the source DEK, validate the record context and schema, then encrypt with the target DEK using a fresh nonce and AAD that includes the target generation. Do not overwrite or delete source records. Include aggregate revisions, pending outbox entries, locally committed journals, encrypted indexes and all other protected metadata in the inventory.
5. Persist migration progress only after each staged batch transaction commits. The operation must be idempotent: a retry can verify or replace an incomplete staged item without mutating source data.
6. Verify completeness and integrity by comparing the source inventory with the staged inventory, decrypting staged records with the target DEK, checking record IDs/purposes/schema versions, and validating outbox/revision linkage. Any missing, extra, malformed or unauthenticated item aborts cutover.
7. In one IndexedDB read-write transaction, atomically change the active-generation pointer to the target generation and mark migration committed. Readers must resolve the active generation from this manifest; they must never infer it by scanning whichever records exist.
8. Keep the source generation and its wrapped envelope as rollback material until a post-cutover verification and an explicit retention/backup checkpoint succeed. Only then may garbage collection remove the old generation in bounded transactions.
9. Release the rotation lease and re-enable writes only after every live tab has observed the committed generation and reopened its session against the target DEK.

## Crash and recovery rules

- Crash before the atomic pointer switch: source generation remains authoritative; discard or resume staging after validating the persisted checkpoint.
- Crash during the pointer-switch transaction: IndexedDB transaction atomicity means recovery sees either the old active generation or the new one, never a partial pointer update.
- Crash after switch but before cleanup: target remains authoritative; source generation is retained and cleanup resumes later.
- If the target fails verification after cutover, enter a locked recovery state. Rollback is permitted only while the complete source generation and source envelope remain intact and no post-cutover writes have been accepted. Otherwise do not silently revert; require an explicit reconciliation/recovery procedure.
- Never delete the source envelope or source records as part of the cutover transaction.
- If quota is insufficient for a full staged copy, abort before cutover and preserve the source generation. Do not fall back to in-place mutation.
- If a tab is suspended, crashes, or does not acknowledge the rotation lock, block rotation or require the user to close/reopen that tab. BroadcastChannel alone is not a distributed lock or proof of tab liveness.

## Security and cryptographic requirements

- Every new DEK is generated from the platform CSPRNG; no DEK is derived deterministically from the passphrase.
- Every AES-GCM encryption uses a nonce unique under its specific DEK. The current random 96-bit nonce prototype is not yet approved for production volume. A separate nonce allocation and restore/rollback policy is a prerequisite.
- Never reuse a wrapping nonce with the same KEK. KEK rewrap uses a fresh salt and fresh nonce and updates the envelope version/parameters explicitly.
- Keep old and new DEKs non-extractable in WebCrypto where possible; raw key bytes must not be exposed to application callers. Memory clearing remains best-effort.
- AAD must bind tenant, device, record identity, purpose, schema version and key generation. Context mismatch fails closed.
- Do not persist bearer/refresh tokens or plaintext keys. Do not add a server-held universal master key or plaintext fallback.
- Rotation does not mitigate same-origin XSS while the application is unlocked; CSP, dependency integrity, origin isolation and safe application lifecycle remain required.

## Required tests before implementation is accepted

- KEK rewrap leaves every record ciphertext and record generation unchanged and rejects old/new context mismatch.
- DEK rotation covers every record class, including pending outbox operations and encrypted metadata/indexes.
- Crash injection at every persisted phase: after target envelope, during each batch, before/after manifest switch, and during garbage collection.
- Concurrent-tab rotation attempts, tab lock acknowledgment, suspended/crashed tab behavior and lock/unlock races.
- Quota exhaustion, malformed source records, authentication failure, missing/duplicate staged records and interrupted cleanup.
- Atomic active-generation switch and proof that readers never mix generations.
- Backup/restore and rollback tests proving nonce state and generation state cannot be reset while a key remains in use.
- Browser tests on supported desktop and mobile engines, with realistic large datasets and memory/performance limits.

## Consequences and current status

- No rotation code is authorized by this ADR; the current single-envelope prototype remains enrollment/unlock infrastructure only.
- Current record AAD and IndexedDB schema are insufficient for safe staged DEK rotation. A format/schema migration and key-generation-aware store must precede implementation.
- The KEK rewrap primitive, vault orchestration, atomic IndexedDB compare-and-swap replacement, and locked workspace lifecycle/runtime integration are implemented as a prototype with unit coverage. Cross-tab coordination currently relies on the existing lock BroadcastChannel plus IndexedDB transaction serialization; dedicated two-tab concurrent-rewrap browser coverage and production security review remain outstanding.
- Recovery, backup/restore, nonce allocation, tab liveness and independent security review remain blockers for production use.
- This document does not change the PWA UI contract; ui-spec/PRESENTATION.md remains unchanged.