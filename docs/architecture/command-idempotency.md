# Command Idempotency Contract

## Purpose

Network retries must not create duplicate accounting effects. A client may lose the response after the server commits a journal posting and retry the same command. The server must return the original result rather than attempt a second posting.

Idempotency is an Application command contract backed by Infrastructure persistence. A database table alone is not sufficient: the key claim, accounting mutation, audit event, and stored response must share one PostgreSQL transaction.

## Scope and key

- Require an idempotency key for every externally retriable state-changing command.
- Scope uniqueness by tenant, authenticated actor, operation key, and idempotency key, matching the `command_idempotency` primary key.
- Never accept tenant or actor scope from the request body; derive both from verified `AuthenticatedContext`.
- The operation key is a stable versioned identifier, initially `journal.post.v1`.
- Reject blank keys and keys longer than the API contract's fixed maximum (recommended 128 UTF-8 bytes).
- Compute a SHA-256 request fingerprint from a canonical, versioned representation of all semantically relevant command inputs. For posting v1 this includes the operation version and journal UUID. Do not hash arbitrary JSON serialization whose property order or formatting may vary.

## Transaction protocol

Within the same tenant-scoped PostgreSQL transaction:

1. Insert the idempotency row with `request_hash` and `ON CONFLICT DO NOTHING`.
2. If inserted, this transaction owns execution and continues with in-transaction authorization, row locks, Domain validation, posting, audit insertion, and response persistence.
3. If not inserted, read the existing row under `FOR UPDATE`.
4. Compare request fingerprints using constant-time comparison where practical:
   - Different fingerprint: return an idempotency-key-reuse conflict. Do not execute the command.
   - Same fingerprint and completed response: return the stored original response without repeating accounting or audit writes.
   - Same fingerprint but incomplete record: treat as an in-progress/conflicted command; never take it over or execute a second posting.
5. On success, persist the complete stable response payload and status in the idempotency row, set `completed_at`, then commit once.
6. On any failure, roll back the entire transaction, including the newly inserted idempotency row. A later retry may safely attempt the command again.

PostgreSQL's unique-key conflict handling serializes concurrent requests for the same scope. A concurrent insert waits for the first transaction; after it commits, the second request reads and replays the completed result. If the first transaction rolls back, the waiting request can acquire the key and execute.

## Response replay

Persist only the stable Application response contract, not transport headers, cookies, access tokens, or volatile diagnostics. The first implementation stores the posting result fields and an HTTP-neutral status code. A future API adapter may map this stable result to its own wire representation.

Replay must not:
- run authorization as a substitute for the original authorization decision and then mutate state;
- append a second audit event;
- increment journal versions;
- re-read mutable accounting state to reconstruct a different response.

The command must still enforce current authentication and tenant membership before exposing a stored result. The idempotency lookup itself is tenant-scoped and actor-scoped.

## Failure and retention policy

- Validation, authorization, missing-journal, and persistence failures roll back the claim; they are not cached as successful command results.
- Reuse of a key with a different request fingerprint is a conflict and must be observable in security/audit telemetry without recording secrets.
- Completed records must be retained for at least the maximum supported client retry/offline-outbox window. Do not delete records while a client may still replay the command.
- Retention cleanup must be tenant-scoped, bounded, and must never delete authoritative journals or audit events.

## Required tests

Application contract tests:
- first request acquires the key and executes exactly once;
- same key and same request replays the exact prior result;
- same key with a different request fingerprint is rejected;
- a failed command rolls back its idempotency claim;
- retries do not append duplicate audit events.

PostgreSQL integration tests:
- two concurrent identical requests result in one posting and identical responses;
- same key with different request data is rejected;
- transaction rollback removes an uncompleted claim;
- actor and tenant scoping prevents cross-tenant/cross-user replay;
- a connection-pool checkout after rollback cannot inherit a prior tenant context.

No runtime sample companies, accounts, journals, or transaction fixtures are introduced by this design. Synthetic records remain isolated in disposable automated test databases.
