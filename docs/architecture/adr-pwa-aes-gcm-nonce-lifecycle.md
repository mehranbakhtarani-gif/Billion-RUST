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

An isolated allocator prototype has been added to IndexedDB schema v3:

- `createNonceNamespace(generationId)` inserts a random 32-bit prefix and counter state with insert-only semantics.
- `allocateNonce(generationId)` reserves one prefix||big-endian-uint64 value in a read-write transaction and returns it only after transaction completion. Failed reservations issue no nonce; committed gaps are allowed.
- The counter is stored as a canonical decimal string to avoid depending on IndexedDB BigInt structured-clone behavior. Exhaustion is represented explicitly and fails closed.
- Unit coverage exercises concurrent allocation from two database connections, close/reopen persistence, missing namespaces, duplicate initialization and exhausted state.

This is deliberately not wired into `encryptRecord()` or key wrapping. Current DEK envelope v1 does not authenticate `generationId` or the random prefix, and existing records have no key-generation AAD. Therefore this prototype demonstrates the storage primitive only; it does not yet establish nonce uniqueness for production encryption or protect against rollback/restore. Envelope v2, authenticated generation metadata, allocator lifecycle integration and anti-rollback/restore policy remain prerequisites.
