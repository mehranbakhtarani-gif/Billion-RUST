# ADR-0007: Server-Readable Tenant Data Keys for Central Accounting Sync

- Status: Accepted
- Date: 2027-01-01
- Scope: Offline operation envelopes and central accounting acceptance

## Context

The local store encrypts business payloads with AES-256-GCM using a tenant workspace DEK. The current per-device Argon2id wrapping protects a local copy of that DEK with a user passcode. The central sync API receives only ciphertext and a device signature.

That is sufficient for opaque archival and forwarding, but it is not sufficient for a central accounting ledger. The server must inspect the submitted journal, resolve account and party references against authoritative tenant state, re-run Domain invariants, enforce period closure and uniqueness, and persist the accepted central record. Marking opaque ciphertext as accepted would bypass those invariants and is prohibited.

## Decision

Use envelope encryption with a server-managed tenant key-encryption key (KEK) in a KMS/HSM and a tenant data-encryption key (DEK):

1. Generate a random 256-bit DEK per tenant/workspace. The DEK encrypts local business snapshots with AES-256-GCM. Each ciphertext envelope carries a format version, key identifier, nonce and authenticated tenant/device/operation context.
2. Store only a KMS-wrapped copy of the tenant DEK in central key metadata. The KMS KEK is non-exportable; only the narrowly scoped sync-validation service identity may request unwrap/decrypt operations. KMS access is audited and rate-limited.
3. During authenticated device enrollment or key rotation, deliver the tenant DEK to the device over authenticated TLS after current tenant membership, device enrollment and key-delivery permission checks. The client immediately wraps its copy using its OS keystore or local passcode-derived KEK. Never persist plaintext DEKs in application databases, logs, crash reports or backups.
4. Keep device-specific local wrapping separate from server KMS wrapping. A device passcode must not be used as the central KMS key, and the server must never receive the passcode or a device's local wrapping key.
5. The sync envelope includes an explicit encryption key ID and cipher-format version. Unknown, revoked or retired key IDs fail closed and are routed to a retryable key-management state, not accepted.
6. The server validation worker obtains the DEK through the KMS provider, authenticates/decrypts the payload, validates the strict versioned schema, checks tenant/device/operation bindings and re-runs Application/Domain rules against authoritative state. Only a successful transaction may persist the central draft/revision, append its audit event, record an immutable accepted result and assign the accepted pull sequence.
7. Central acceptance does not mean journal posting. Offline local commits synchronize as centrally accepted drafts unless a separate, explicitly authorized online posting command succeeds through the normal journal-posting use case.

## Security and operational requirements

- KMS unwrap permission is restricted to the validation worker's workload identity and tenant key scope. API request handlers and general read endpoints do not receive unwrap permission.
- DEK rotation is versioned. New writes use the active key; historical ciphertext remains decryptable during a controlled migration window. Revocation and retirement require a verified re-encryption or retention plan.
- Recovery and backup preserve KMS-wrapped DEK metadata and encrypted payloads only. Restore must verify key identity, tenant binding, ciphertext authentication and schema compatibility before activation.
- A compromised device can expose data already cached on that device; server-side device revocation blocks future sync and key delivery but cannot retroactively erase disconnected copies.
- Server-readable encryption means the service can process tenant plaintext. This is necessary for authoritative central accounting validation and must be reflected in the threat model, access controls, audit policy and customer-facing security documentation.
- The design does not permit blind acceptance of client-provided validation results or posted status.

## Consequences

The current passcode-wrapped workspace key remains useful for local unlock, but it is not the server key-management mechanism. The target branch now contains a versioned ciphertext envelope with key IDs, tenant key metadata and validation-job migrations, a provider-neutral KMS unwrap port/AES-GCM decryptor, the Application validation use case, and a tenant-scoped PostgreSQL validation repository. CI also includes an isolated validator database role and an integration path for decrypt -> Domain validation -> central draft persistence.

Still required are a concrete cloud KMS/HSM provider, production key metadata provisioning and delivery/rotation/recovery endpoints, a separately deployed worker process with operational retry/lease supervision, and full multi-device/rotation tests. The PostgreSQL adapter currently accepts only initial aggregate revision 1; later revisions remain conflicts until a revision-history protocol is delivered.

Until the worker is deployed with a real tenant-key provider and key delivery is configured, pushed operations remain pending_validation and are excluded from accepted-only pull.
