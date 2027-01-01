# PostgreSQL Initial Schema — Design Notes

This migration creates the initial relational foundation for the multi-tenant, multi-user accounting service. It contains schema only: no company, user, account, journal, party, sample or seed rows are inserted.

## Core modeling decisions

- Every tenant-owned business row carries `tenant_id`; composite primary/foreign keys prevent cross-tenant references between accounts, parties, journals, roles and journal lines.
- Application use cases now require an `AuthenticatedContext` containing tenant and actor IDs. The API must construct it only after verifying the identity and active tenant membership; raw browser-supplied tenant/actor/role values are not trusted.
- Users are external identities keyed by issuer + subject. Memberships and roles are tenant-specific, allowing one identity to belong to more than one company.
- Roles map to permission keys. Authentication provider is deliberately not selected by this migration.
- Fiscal period boundaries and journal dates are stored as sortable Jalali `YYYYMMDD` integers, preserving the Domain calendar representation. Calendar validity and fiscal-period membership remain Domain/Application validation responsibilities.
- Money is stored as non-negative integer minor units in `NUMERIC(39,0)`, not floating point or PostgreSQL `BIGINT`, because Rust `i128` may exceed signed 64-bit range. Currency and scale are explicit on the journal header; each journal is single-currency. The currency constraint includes all Domain codes, including four-character `USDT`, and scale is constrained to the Domain maximum of 9.
- A posted journal and its lines are the general-ledger source. There is intentionally no duplicated mutable ledger table in this first schema. `entry_kind` explicitly distinguishes regular, opening and closing entries for ledger calculations; existing rows default to `regular`.
- The unique document number constraint is scoped to tenant + fiscal year. A separate row-locked sequence table supports concurrent number allocation.
- Database triggers prevent updates/deletes of posted journal headers and changes to posted journal lines. Reversal/correction workflows must create new journals.
- Idempotency keys and audit events are separate operational records. They must be written in the same database transaction as posting.
- Cost-centre and project IDs are reserved in the line model but their master tables are not introduced until those domains are reviewed.

## Transaction contract for posting

The SQLx adapter must execute the following in one PostgreSQL transaction:

1. Set trusted tenant context using transaction-local settings. Actor identity is retained in the transaction adapter and checked against the authenticated application context; it is not used as an RLS substitute.
2. Resolve and verify active membership and the `journal.post` permission.
3. Insert or claim the idempotency key and verify the request hash.
4. Lock the target journal with `SELECT ... FOR UPDATE`; reject stale versions or already-posted state.
5. Lock/read the relevant fiscal period and authoritative account chart; lock the account rows used by the journal against concurrent deactivation or reclassification.
6. Reconstruct the Domain journal, run posting validation and verify all lines belong to the same tenant.
7. Atomically update status/version/posted_by/posted_at, append the audit event, and persist the idempotent result.
8. Commit. Any failure rolls back every write.

Document number allocation must use an atomic `UPDATE ... RETURNING` or row lock on `document_sequences`; never use `MAX(document_number) + 1`.

## Row-level security

Journal headers also enforce that `fiscal_year` matches the year component of `jalali_date`. The SQLx adapter reconstructs exact `i128` amounts from PostgreSQL numeric text, maps explicit entry kinds, and establishes transaction-local tenant scope for every read and write. Posting re-checks the permission inside its transaction, locks the draft journal, its lines, the fiscal period and chart accounts, then atomically marks the journal posted and appends an audit event.

The migration enables RLS on tenant-owned tables and compares each row's `tenant_id` to transaction-local `app.tenant_id`. The SQLx adapter sets the tenant scope with `set_config(..., true)` inside every transaction, so PostgreSQL resets it at transaction end before the pooled connection can be reused. Posting uses transaction-scoped PostgreSQL advisory locks rather than `SELECT ... FOR SHARE/UPDATE`, because row-locking clauses require UPDATE privileges and would over-authorize the runtime role. The lock-key contract is `billion-rust:membership:{tenant}:{actor}`, `billion-rust:role-permissions:{tenant}:{role}`, `billion-rust:journal:{tenant}:{journal}`, `billion-rust:chart:{tenant}:all`, and `billion-rust:fiscal-period:{tenant}:{year}`. All future commands that mutate these aggregates must acquire the matching key in this order: membership, role permissions, journal, chart, fiscal period. The CI adapter integration test uses a dedicated LOGIN role that is not a table owner, superuser, role creator, database creator or `BYPASSRLS` role. That role receives only the table privileges required for reads, draft posting, idempotency and audit insertion; it has no delete privileges and no update privileges on membership, permission, chart, fiscal-period or journal-line tables.

These policies provide tenant row isolation, not a complete authorization system. The Application boundary requires an explicit `AuthenticatedContext` for reads and posting; the future API middleware must derive it from verified identity and active membership. Posting permission is rechecked inside the write transaction while holding membership and role-permission advisory locks. The API and all future membership/role administration commands must use those same locks to serialize revocation with posting. Do not trust tenant IDs, user IDs or role claims supplied directly by the browser. Integration tests exercise tenant A/B visibility and pooled-connection context reset under the restricted role. A custom PostgreSQL setting is still trusted server context, not a cryptographic identity boundary: never expose database credentials or arbitrary SQL execution to clients.

## Deliberate scope limits

The first SQLx adapter slice implements tenant-scoped reads, party directory reads, server-side posting authorization, transactional journal posting and persisted idempotency with exact replay. PostgreSQL 17 CI tests run the adapter using the restricted runtime LOGIN role, verify tenant A/B chart isolation, verify unscoped queries return no tenant rows after transaction completion, and verify tenant context is reset when a single pooled connection is reused. The test role is created only in the disposable CI database and is not a production credential. Production role provisioning and secret rotation remain deployment tasks. The API routes, authentication provider, reversal workflow, approval workflow, full cost-centre/project domains, backup/restore and numeric boundary tests remain future work.
