# ADR: PWA AES-GCM nonce lifecycle and rollback safety

- Status: Proposed; design decision required before production encryption.
- Date: 2027-01-02
- Scope: AES-GCM record encryption and DEK-wrapping nonce allocation in the PWA.

## Problem

The current record encryption implementation calls `crypto.getRandomValues` for every 96-bit AES-GCM nonce. The DEK is long-lived and shared by multiple records, tabs and asynchronous operations. Random 96-bit nonces have a non-zero collision probability; the implementation has no per-DEK invocation accounting, durable allocator, restore rule or hard usage limit. The current key-envelope rewrap also generates random wrapping nonces.

A successful round-trip test does not establish nonce uniqueness. IndexedDB transaction serialization and BroadcastChannel locking do not by themselves prove that a nonce is never reused across crashes, restored backups, multiple tabs or concurrent writers.

## Proposed record-nonce design

Use a per-DEK nonce namespace with a random 32-bit prefix and a monotonically increasing unsigned 64-bit counter:

- Generate the 32-bit prefix from the platform CSPRNG when a new DEK generation is created.
- Construct each 96-bit GCM nonce as `prefix[4] || counter_be[8]`.
- Bind the prefix and key-generation identifier to the wrapped DEK metadata and authenticate them through the envelope AAD. Do not treat unauthenticated local metadata as authoritative.
- Allocate counter values through one IndexedDB read-write transaction over a dedicated nonce-state object store. The transaction must atomically read the current counter, advance it, and commit before the corresponding encryption is started.
- Cross-tab allocations rely on IndexedDB read-write transaction serialization, not BroadcastChannel messages. A failed encryption may burn a counter value; gaps are safe and must never be reused.
- Reject counter exhaustion before wraparound. Never reset a counter while retaining the same DEK.
- Keep the allocator API internal to the encrypted-store boundary. Callers must not provide, override or reuse a nonce.

A block-reservation optimization may be considered later only if every reserved value is durably committed before use and crash recovery permanently burns unused values in that block.

## Restore, rollback and generation rules

- A restored backup must not resume encryption with a DEK if its nonce high-water state may be older than any nonce already used with that DEK.
- The safe default after restore is to unlock the restored source generation for read-only validation, create a fresh DEK generation and complete a verified staged re-encryption before enabling new writes.
- If the system cannot establish that a nonce counter is at least as high as every prior allocation, it must fail closed for encryption under that DEK.
- Never repair a suspected rollback by guessing a counter from observed records: deleted records, failed writes and interrupted operations may have consumed nonces.
- Device replacement, cloned browser profiles and copied IndexedDB databases must be treated as potential nonce-state forks. A copied DEK must not be used by two independently writable replicas.
- Key-generation identity and nonce-state migration must be part of the future crash-safe DEK rotation design.

## Wrapping nonce rules

- A wrapping nonce must be unique for every AES-GCM encryption performed under the same KEK.
- The current rewrap flow derives a fresh KEK using a fresh KDF salt and creates a new wrapped envelope. This reduces repeated use of the same KEK but is not a substitute for a documented per-key nonce rule.
- Keep wrapping and record-encryption nonce domains separate.
- Validate nonce length and envelope version before cryptographic operations.
- A rewrap retry that uses the same KEK must obtain a fresh nonce; it must never replay a prior encryption nonce.

## Usage limits and algorithm constraints

- Define a conservative per-DEK encryption/invocation budget and maximum plaintext size based on the selected AES-GCM security analysis and supported browser implementations.
- Enforce the budget in the nonce allocator; reaching the budget requires DEK rotation, not counter reset.
- Keep the 96-bit nonce and 128-bit authentication tag unless a reviewed cryptographic design explicitly changes them.
- Do not claim that a random nonce strategy provides deterministic uniqueness.
- The exact counter width, prefix construction, usage budget and metadata authentication layout require independent cryptographic review before acceptance.

## Required implementation and tests

- Version the IndexedDB schema and add a nonce-state store with an atomic allocator.
- Bind nonce namespace/key generation to authenticated wrapped-key metadata.
- Add tests for concurrent allocations from multiple connections/tabs, uniqueness across records, transaction aborts, burned counter gaps, counter exhaustion and malformed state.
- Add crash/reopen tests proving that committed counter values are not reused.
- Add restore/rollback tests proving that stale nonce state cannot enable encryption with an existing DEK.
- Add tests for multiple concurrent writers and cloned-store detection/operational restrictions.
- Add AES-GCM usage-budget tests and fail-closed behavior.
- Add migration tests from the current random-nonce envelope/record format without reinterpreting existing ciphertext.
- Keep source ciphertext intact during any required DEK migration; use the staged generation and atomic active-pointer strategy in `adr-pwa-dek-rotation.md`.

## Consequences

- Current `crypto.ts` random nonce generation is prototype-only and must not be described as production-safe nonce management.
- An isolated IndexedDB nonce namespace allocator prototype now exists in schema v3. It reserves a prefix and counter atomically and commits the increment before returning a nonce, but it is not connected to record encryption and its namespace is not authenticated by the current v1 DEK envelope.
- The current KEK envelope format does not yet authenticate a record-nonce namespace or key-generation identifier.
- No production readiness claim is made for encrypted persistence, recovery, backup/restore or DEK rotation.
- UI contract remains unchanged; `ui-spec/PRESENTATION.md` is not affected.


## Prototype implementation note (2027-01-02)

An isolated allocator prototype has been added to IndexedDB schema v3. Its namespace initialization now requires the four-byte prefix from the caller's key-generation descriptor:

- `createNonceNamespace(generationId, noncePrefix)` inserts the exact four-byte prefix supplied by the key-generation descriptor and counter state with insert-only semantics. The allocator no longer generates its own prefix.
- `allocateNonce(generationId)` reserves one prefix||big-endian-uint64 value in a read-write transaction and returns it only after transaction completion. Failed reservations issue no nonce; committed gaps are allowed.
- The counter is stored as a canonical decimal string to avoid depending on IndexedDB BigInt structured-clone behavior. Exhaustion is represented explicitly and fails closed.
- Unit coverage exercises concurrent allocation from two database connections, close/reopen persistence, missing namespaces, duplicate initialization and exhausted state.

This is deliberately not wired into `encryptRecord()` or key wrapping. Current DEK envelope v1 does not authenticate `generationId` or the random prefix, and existing records have no key-generation AAD. Therefore this prototype demonstrates the storage primitive only; it does not yet establish nonce uniqueness for production encryption or protect against rollback/restore. Envelope v2, authenticated generation metadata, allocator lifecycle integration and anti-rollback/restore policy remain prerequisites.


## Required v2 integration and migration sequence (design clarification, 2027-01-02)

The allocator prototype must not be attached to the current DEK in place. Existing v1 records were encrypted with random nonces and record AAD that does not contain a key-generation identifier. Starting a deterministic counter namespace under the same DEK could overlap with a previously used random nonce. Therefore the v1 DEK cannot simply be assigned a new prefix/counter and continue encrypting.

The safe migration boundary is a fresh DEK generation:

1. Introduce a versioned key-generation descriptor containing an opaque, immutable `generationId` and a four-byte nonce prefix. Generate both before wrapping the new DEK. The prefix is not generated independently by the IndexedDB allocator.
2. Define envelope v2 so the descriptor is included in canonical AAD alongside tenant, device, envelope identity, KDF identifier and parameters. Validate exact lengths, canonical identifiers and version before KDF/decrypt work. Envelope v1 remains a read-only compatibility format; do not silently rewrite its meaning.
3. Initialize the IndexedDB nonce namespace with the exact `generationId` and prefix from the descriptor using insert-only semantics. Reject an existing namespace whose prefix differs. The envelope authentication must succeed before that generation can be activated for writes.
4. Define record envelope v2 and include `generationId` in record AAD. The record encryption boundary receives an opaque generation-bound allocator capability, not a caller-supplied nonce or arbitrary generation string. Decryption dispatches by record version and preserves v1 AAD exactly for legacy reads.
5. Migrate by staged DEK rotation: keep the v1 generation read-only; create and persist the v2 envelope and nonce namespace; decrypt each legacy record under v1 and encrypt it under the fresh v2 DEK with an allocated v2 nonce; verify every migrated record and all revision/outbox/metadata coverage; atomically switch the active-generation pointer only after verification. Retain the old generation and recovery manifest until cutover is durable and rollback policy permits retirement.
6. A crash before cutover resumes or discards the staged generation without enabling writes on it until its nonce state and manifest are verified. A crash after cutover must never reactivate the old generation for writes. If rollback/restore makes the v2 counter high-water uncertain, v2 writes remain disabled and a fresh generation plus staged re-encryption is required.
7. KEK rewrap of a v2 envelope must preserve the exact generation descriptor and DEK while authenticating the descriptor again under the new KEK. It must not reset or recreate nonce state. Rewrap retries must use a fresh wrapping nonce under the new KEK.

The migration is not complete until tests cover mixed v1/v2 reads, v2 writes, envelope tampering, mismatched namespace prefix, duplicate generation creation, crash at every staging/cutover boundary, quota failure, restore rollback, concurrent tabs, and exact preservation of source records. This design still requires independent cryptographic review, an approved per-DEK invocation budget, and real-browser durability testing before implementation can be called production-safe.

## Envelope v2 implementation slice (2027-01-02)

- The v1 AAD serialization remains byte-for-byte unchanged and v1 envelopes remain readable through the compatibility path.
- Added a v2 envelope variant with an immutable descriptor: a 128-bit CSPRNG generation ID encoded as lowercase hex and a four-byte nonce prefix.
- Both descriptor fields are authenticated in the v2 AES-GCM wrapping AAD; malformed IDs and prefix lengths are rejected before decrypt/KDF work.
- Added v2 creation and unlock support while retaining the legacy v1 creation API for compatibility.
- KEK rewrap preserves the exact v2 generation descriptor and DEK; it does not create, reset, or mutate the IndexedDB nonce namespace.
- IndexedDB envelope compare-and-swap now compares generation ID and prefix as well as ciphertext and wrapping metadata.
- This slice does not yet create the namespace as part of lifecycle enrollment, bind record encryption to generation IDs, activate the nonce allocator, or migrate v1 data. v1 is not yet mechanically restricted to read-only by every public caller; that policy remains an integration task.
- KDF parameters and the current wrapping nonce generation remain prototype-only pending independent cryptographic review and an approved usage budget.