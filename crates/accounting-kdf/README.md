# accounting-kdf (prototype)

A deliberately narrow Argon2id v1.3 key-derivation component for native and browser-WASM parity experiments.

- Uses RustCrypto `argon2` 0.5.3, the same version line already used by the native local-store adapter.
- Has no SQLx, SQLite, filesystem, random-number-generator, AES-GCM, or browser-storage dependency.
- Accepts caller-supplied password bytes and a 16-byte salt. It performs no implicit trimming or Unicode normalization.
- Returns 32 bytes in a zeroizing native wrapper. The WASM bridge necessarily copies the result to a JavaScript-visible byte array; callers must import it into WebCrypto and clear that array on a best-effort basis.
- Uses 19 MiB / 2 iterations / 1 lane only to reproduce the current native KDF settings for an initial parity experiment. These parameters are not approved for production.
- Salt generation belongs to WebCrypto `crypto.getRandomValues`; AES-GCM wrapping and all record encryption remain WebCrypto responsibilities.

This prototype is not a key vault and must not be used for production enrollment/unlock until passphrase normalization/policy, memory clearing, mobile performance, browser compatibility, envelope/AAD design, recovery and independent security review are complete.
