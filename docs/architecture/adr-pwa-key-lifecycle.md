# ADR: PWA workspace key lifecycle

- Status: Proposed; implementation is blocked on security review and a browser/WASM KDF prototype.
- Date: 2027-01-01
- Scope: Workspace data-encryption keys (DEKs) used by the installable PWA's IndexedDB records.

## Problem

The PWA currently generates a non-extractable AES-256-GCM key for tests and accepts a key supplied by its caller. It does not persist, unlock, lock, recover, rotate or replace that key. Persisting a non-extractable CryptoKey in IndexedDB would improve key handling but is not an unlock mechanism: same-origin JavaScript can retrieve and use it, and an XSS compromise can operate on data while the application is unlocked.

The native SQLite adapter already has a version-1 passcode wrapping format using Argon2id and AES-256-GCM. It accepts passcodes of only 4–64 characters and uses Argon2id parameters of 19 MiB, two iterations and one lane. That format is a useful implementation reference, not a policy to copy blindly into the browser. The PWA must not silently inherit its four-character minimum or its plaintext envelope metadata.

## Proposed key hierarchy

1. Generate a random 256-bit DEK for each tenant/device local workspace. The DEK encrypts record envelopes through WebCrypto AES-GCM.
2. Derive a key-encryption key (KEK) from a user passphrase using Argon2id with a versioned, recorded parameter set and a fresh 128-bit salt. The browser's WebCrypto API does not provide Argon2id.
3. Import the derived KEK into WebCrypto as a non-extractable AES-GCM key, and use it to encrypt the DEK. The wrapping envelope contains only format/KDF version, salt, nonce and ciphertext. Do not store tenant IDs, device IDs, passphrase hints or a DEK fingerprint in plaintext metadata.
4. Bind the wrapping ciphertext with AAD containing tenant ID, device ID, key-envelope ID, envelope schema version and purpose. The caller must supply the expected context during unlock; context mismatch fails closed.
5. After successful unwrap, import the DEK as a non-extractable AES-GCM CryptoKey for record operations. Keep only the CryptoKey handle in the active session; do not persist a plaintext DEK.
6. Clear transient byte arrays on a best-effort basis after import/unwrap. JavaScript runtimes do not provide a reliable guarantee that all copies or garbage-collected buffers have been zeroized; document this limitation.

## KDF and WASM boundary

- Keep AES-GCM, key import/export/wrapping and record encryption in browser-native WebCrypto.
- Do not implement AES-GCM in WASM.
- Evaluate a narrow Rust/WASM Argon2id derivation function so the browser can reuse the project's existing Argon2id implementation and parameter semantics. This is a concrete, bounded KDF use case, not a reason to move storage, WebCrypto or the whole Application layer into WASM.
- Before accepting this direction, isolate the KDF into a small pure-Rust crate without SQLx/SQLite dependencies, add native/WASM known-answer parity tests, test memory limits and execution time on supported mobile devices, and verify that the WASM artifact is bundled locally for offline use.
- Compare that option with a maintained, audited browser Argon2id implementation. Do not ship an ad-hoc JavaScript KDF or silently downgrade to PBKDF2.
- The KDF parameters and passphrase policy must be versioned in the envelope. Parameter upgrades require rewrapping, not reinterpretation of old envelopes.

## Envelope validation before KDF

The PWA unlock orchestration validates the complete supported envelope shape and fixed prototype KDF parameters before invoking the KDF worker. This rejects malformed salt, nonce, ciphertext length, format version or unsupported KDF parameters before expensive derivation begins. Authentication and AAD verification still occur during AES-GCM unwrap after KDF completion. This is input/resource validation, not a production approval of the prototype KDF parameters.

## Passphrase policy

- The native v1 minimum of four characters is not acceptable as a new browser security policy.
- Proposed new enrollment policy: require a strong passphrase of at least 12 characters; allow long passphrases and Unicode. Decide normalization explicitly and test it across Rust/WASM and browser implementations. Do not trim or normalize characters implicitly unless the policy explicitly defines that behavior.
- Do not change the existing native v1 envelope in place. A future stronger policy must use a new envelope version and an explicit migration/reenrollment flow.
- Client-side attempt throttling is only a usability control; it cannot prevent offline brute-force attacks against a copied envelope. KDF cost and passphrase entropy remain essential.

## Lock, recovery and device lifecycle

- Lock clears the active key-provider reference, rejects new protected operations, aborts cancellable work, closes the local database handle where practical, and broadcasts a lock event to other tabs. This is best-effort memory hygiene, not a guarantee of zeroization.
- Unlock must authenticate the wrapped DEK before enabling protected reads/writes. Wrong passphrase, malformed envelope, wrong tenant/device, unsupported version or failed authentication all fail closed with non-oracular user-facing errors.
- Recovery and device replacement are not yet decided. A passcode-wrapped key tied to one device is not, by itself, a recovery mechanism. Recovery must be a separate, explicit, user-controlled process and must not introduce a server-held plaintext key or a hidden master key.
- Rotation must rewrap the DEK when only the passphrase/KDF policy changes. If the DEK itself rotates, re-encrypt all records into a staged generation, verify the staged data, and atomically switch the active generation; retain rollback material until verification succeeds.
- Logout, tenant switching, account removal and device revocation need explicit lock/cleanup semantics. Never persist bearer or refresh tokens in the local database.

## Nonce and record-key lifecycle

- This ADR does not declare the current random 96-bit record nonce strategy production-ready. AES-GCM nonce uniqueness per key must be enforced across tabs, crashes, restores and backup imports.
- Wrapping a DEK again must use a fresh salt and fresh nonce. Never reuse a nonce with the same KEK.
- A separate nonce-allocation design and volume limits are required before production. A durable per-key counter may be evaluated, but its allocation must be atomic across tabs and safe under restore/rollback; counter state must not be reset while the same key remains active.

## Threat model and limits

- Passphrase wrapping protects a copied offline database against straightforward key disclosure, subject to passphrase strength and KDF cost.
- It does not protect an unlocked application from same-origin XSS, malicious extensions, compromised dependencies, developer tools, keylogging or a hostile device.
- A non-extractable CryptoKey reduces accidental key export but is not an origin security boundary.
- CSP, strict dependency review, output encoding, safe session design, origin isolation and update integrity remain mandatory controls.
- Browser storage can be evicted or copied. Persistent-storage requests and backups improve resilience but do not guarantee durability.
- Recovery must be tested separately from ordinary unlock. No plaintext fallback is permitted.

## Required validation before acceptance

- Security review of key hierarchy, passphrase policy, AAD, envelope versioning and error behavior.
- Native/WASM Argon2id known-answer parity and mobile performance tests, or documented selection of an audited browser KDF.
- Wrong passphrase, wrong tenant/device, tampered salt/nonce/ciphertext, malformed envelope, unsupported version and interrupted unlock tests.
- Multi-tab lock/unlock, tenant switching, logout, device replacement, key rotation and crash recovery tests.
- Nonce uniqueness tests across concurrent tabs, process restarts and backup/restore.
- Browser support matrix and XSS/same-origin threat-model review.
- End-to-end encrypted backup/recovery drill before any production-readiness claim.

## Consequences

- The current PWA key API remains a test/foundation primitive only; it is not a production key vault.
- No persistent CryptoKey, passphrase wrapping, recovery or rotation behavior is implemented by this ADR.
- The current native wrapping envelope v1 remains unchanged.
- The ADR remains Proposed until the KDF choice, recovery model and security review are complete.


## Prototype evaluation — 2027-01-01

A narrow implementation now exists at `crates/accounting-kdf`:

- It isolates RustCrypto Argon2 0.5.3 from the SQLite/SQLx local-store crate and uses only caller-supplied password bytes and a 16-byte salt.
- The initial parameter set (19 MiB, two iterations, one lane, 32-byte output) mirrors the existing native helper solely to make parity measurable. It is not a production recommendation or accepted passphrase policy.
- A fixed known-answer test was cross-checked against the reference libargon2 implementation. A WASM-only `wasm-bindgen` bridge returns derived bytes; WebCrypto remains responsible for salt generation, AES-GCM, DEK wrapping and CryptoKey import.
- The KDF crate does not depend on `getrandom`; this avoids adding a browser RNG backend to the shared KDF. The browser supplies salt from `crypto.getRandomValues`.
- CI now includes a compile check for `wasm32-unknown-unknown`. This check has not yet been observed passing for the prototype commit.

Alternative reviewed: `hash-wasm` 4.13.0 is a current browser/Node package with Argon2id v1.3, a reported 11 KiB gzipped Argon2 module, no runtime dependencies, TypeScript declarations, Web Worker support and published tests. Its project describes a transparent build process, but the reviewed material does not establish an independent security audit. It remains a serious comparison candidate rather than an approved dependency. The RustCrypto crate offers source-level reuse with the native adapter and a no_std-capable pure-Rust implementation, but still requires WASM build, mobile performance and memory-hygiene validation.

The prototype keeps the ADR Proposed. It does not implement passphrase normalization, enrollment policy, key persistence, lock/unlock, recovery, rotation, envelope format or production nonce management. JavaScript-visible WASM output must be imported into WebCrypto and cleared best-effort; neither WASM nor JavaScript can promise complete zeroization of all runtime copies.


### Follow-up: WASM secret-buffer handling and real artifact build

The WASM bridge now accepts an owned password `Vec<u8>` and wraps that WASM-memory copy in `Zeroizing`. The derived Rust key is copied into a JavaScript-owned `Uint8Array`; the Rust-side `Zeroizing` key buffer is cleared on return. The JavaScript caller must clear its typed array after importing the bytes into a non-extractable WebCrypto key, on a best-effort basis. This does not prove complete erasure of all engine/runtime copies.

CI now performs a real optimized `cargo build` for `wasm32-unknown-unknown`, reports raw and gzip artifact sizes, and uploads the resulting WASM binary. This is stronger than `cargo check`, but it is not yet a browser integration test: wasm-bindgen JS glue generation, Worker execution, WebCrypto key import, end-to-end known-answer parity and mobile-device timing/memory tests remain open.


## Initial DEK envelope implementation — prototype only

A first PWA implementation slice now exists in `apps/pwa/src/key-envelope.ts`:

- Defines a versioned DEK envelope with an explicit Argon2id prototype identifier and recorded prototype parameters (19 MiB, two iterations, one lane).
- Accepts the exact 16-byte salt used by the caller to derive the KEK; the envelope stores that salt. It does not silently generate a different salt after KEK derivation.
- Wraps a randomly generated 256-bit DEK using WebCrypto AES-256-GCM and AAD binding the format/KDF parameters, tenant, device, envelope ID and purpose.
- Imports the active DEK as a non-extractable AES-GCM CryptoKey. Raw DEK byte arrays are cleared best-effort after wrapping/unwrapping.
- Rejects unsupported parameters, malformed envelopes, extractable KEKs and authentication/context tampering. Unit tests cover round-trip, tenant/device/envelope mismatch and ciphertext tampering.

This is not an approved production envelope or completed key lifecycle. The KEK derivation is still a separate KDF Worker operation; no passphrase enrollment/unlock orchestration, persistent envelope storage, lock propagation, recovery, rotation, nonce-volume policy or security review is complete. The fixed KDF parameters remain prototype-only. Do not use this primitive for production data until those items and independent review are complete.

- The initial IndexedDB adapter now has a version-2 `key_envelopes` object store. It persists the wrapped envelope keyed by an opaque envelope ID and does not persist tenant/device identifiers alongside it; those values are supplied again as expected AAD context during unwrap.
- Upgrade coverage creates a legacy version-1 database, opens it through the version-2 adapter, writes/reads/deletes a wrapped envelope and verifies the envelope contains no tenant/device metadata. This remains prototype storage, not a recovery or backup mechanism.

- Added `apps/pwa/src/key-vault.ts` to orchestrate enrollment and unlock against the existing KDF Worker contract: enrollment generates a fresh 16-byte salt, derives the KEK, wraps a new DEK and returns a non-extractable active DEK; unlock derives the KEK from the envelope's stored salt and authenticates the expected tenant/device/envelope context before returning a non-extractable DEK.
- The orchestration accepts UTF-8 passphrase bytes and caps input at 1024 bytes. It intentionally does not finalize Unicode normalization or enforce the proposed 12-character enrollment policy; those remain policy decisions. Unit tests use a clearly test-only SHA-256 KDF substitute to exercise orchestration and wrong-passphrase behavior; production KDF remains the Rust/WASM Argon2id Worker.
- The caller must persist the returned envelope through `IndexedDbLocalStore.putKeyEnvelope` and supply its expected context on unlock. Automatic persistence, session lock state, multi-tab lock propagation, recovery and rotation are not yet implemented.


## In-memory session prototype — 2027-01-01

A narrow session holder now exists at `apps/pwa/src/key-session.ts`:

- Holds the active non-extractable AES-GCM DEK handle only in memory; no passphrase, KEK or raw DEK bytes are retained by the session object.
- Exposes explicit `locked`, `unlocking` and `unlocked` states, an access gate for the active key, and an explicit `lock()` operation that drops the active reference.
- Uses a monotonically increasing generation token so a lock or newer unlock invalidates stale asynchronous unlock completions. A late result is rejected and cannot reactivate the session.
- Supports activation of a newly enrolled non-extractable DEK without persisting the CryptoKey.
- Unit tests cover access while locked, explicit lock, lock-during-unlock invalidation and overlapping unlock requests.

This is an in-memory coordination primitive, not a complete application session/security boundary. Dropping a JavaScript reference is best-effort memory hygiene, not guaranteed zeroization; already-started operations using a copied key reference are not revoked. Idle timeout, abortable operation scopes, multi-tab lock broadcast, logout/tenant-switch integration, recovery, rotation, nonce policy and independent security review remain open. The ADR remains Proposed and the KDF parameters remain prototype-only.


## Cross-tab lock notification prototype — 2027-01-01

A lock-only coordinator now exists in `apps/pwa/src/key-tab-coordinator.ts`:

- Uses the browser BroadcastChannel API with a channel name derived only from a validated opaque workspace scope identifier; tenant IDs, user IDs and business metadata are not accepted as channel identifiers.
- Sends a minimal versioned `{ version: 1, type: "lock" }` message only. No CryptoKey, passphrase, KEK, DEK bytes, tenant identifier or other secret is transmitted.
- A valid lock notification clears the receiving tab's active session key reference. Malformed, unknown-version and non-lock messages are ignored.
- Explicit coordinator lock closes the local session and broadcasts the lock to peer tabs; disposal removes the handler and closes the channel.
- Unit tests cover two-tab propagation, malformed messages, opaque channel naming and disposal.

This is best-effort same-origin coordination, not a security boundary: any same-origin context able to join the channel can force a denial-of-service lock. Broadcast delivery is not guaranteed across suspended, crashed or terminated tabs. A delayed lock message may conservatively lock a subsequently unlocked tab. All application lock paths must call the coordinator rather than the bare session method for propagation. Multi-tab unlock coordination, tab liveness, crash recovery, operation cancellation and independent security review remain open. No key material is broadcast. The ADR remains Proposed.


## Revocable operation leases — prototype

WorkspaceKeySession.withKey now scopes protected work to the current session generation:

- A lease captures the active DEK and generation and supplies an AbortSignal to the operation.
- lock() invalidates the generation, drops the session's active key reference and aborts all registered operation signals.
- A lease result is rejected if the session was locked, replaced or otherwise superseded before the operation completed.
- Callers must observe the signal and stage work so that no protected write or other irreversible side effect is committed after abort. WebCrypto calls already started cannot be forcibly cancelled; an operation that ignores the signal may continue internally, although its result is rejected.
- The legacy getKey() remains available for compatibility and returns a key handle that cannot be revoked. New protected workflows should use withKey() and avoid retaining key handles.

This is cooperative cancellation and result invalidation, not hard revocation or guaranteed memory zeroization. The ADR remains Proposed; production use still requires integration at every protected-operation boundary, browser lifecycle wiring and independent security review.


## Session-bound IndexedDB revision/outbox commit — prototype

- Added `commitRevisionAndOutboxWithSession` so callers do not pass or retain a raw DEK handle for the normal local-commit path.
- The store receives the session lease's AbortSignal. It checks cancellation after WebCrypto encryption and before opening the IndexedDB transaction.
- If the session locks while the IndexedDB transaction is active, the store aborts the transaction. Revision and outbox remain an atomic pair.
- A delayed-encryption regression test locks the session before transaction creation and verifies that neither record is persisted.

This closes the session-to-local-commit path for callers using the new method. The legacy raw-key method remains for compatibility and must not be used by new protected workflows. Read/decrypt paths, key-envelope writes/deletes and application lifecycle wiring still need session-bound wrappers. IndexedDB abort is best-effort once a transaction has completed; this is not hard revocation or a guarantee against hostile same-origin code.


## Session-bound local record read — prototype

The IndexedDB adapter now exposes `readDecryptedWithSession`. It loads the encrypted envelope without retaining a key, then obtains the active DEK through `WorkspaceKeySession.withKey` only for decryption. If the session is locked before key acquisition, the read fails closed; if it is locked during WebCrypto, the late plaintext result is rejected by the lease. The raw `read()` method remains available for encrypted-envelope maintenance and compatibility.

## Persist-before-activate workspace lifecycle — prototype

The PWA now has a narrow `WorkspaceKeyLifecycle` orchestration layer:

- Enrollment derives the KEK and creates a wrapped DEK, then inserts the envelope using IndexedDB `add()` semantics. An existing envelope ID is never overwritten by this path.
- The session is activated only after the insert transaction completes. The lock coordinator first locks this tab and broadcasts a lock notification to sibling tabs before the newly created DEK is activated locally.
- If activation is superseded or fails after persistence, the just-inserted envelope is deleted best-effort. If cleanup also fails, the operation reports that the persisted envelope may require manual cleanup; it does not claim successful activation.
- Unlock reads the envelope by opaque ID and delegates authentication to the existing session unlock flow. Missing envelopes and failed authentication leave the session locked.
- Lifecycle generation checks prevent a delayed enrollment from activating after a later lock. Unlock is rejected while a create for the same envelope ID is pending.

This is still a prototype. The KDF test double is not production cryptography; the production path must use the Rust/WASM Argon2id Worker. Recovery, rotation, passphrase policy, durable multi-tab delivery, application logout/tenant switching, nonce-volume policy and independent security review remain unresolved. No UI workflow has been added; `ui-spec/PRESENTATION.md` remains unchanged.