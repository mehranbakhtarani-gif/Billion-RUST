# PostgreSQL Initial Schema — Design Notes

This migration creates the initial relational foundation for the multi-tenant, multi-user accounting service. It contains schema only: no company, user, account, journal, party, sample or seed rows are inserted.

## Core modeling decisions

- Every tenant-owned business row carries `tenant_id`; composite primary/foreign keys prevent cross-tenant references between accounts, parties, journals, roles and journal lines.
- Application use cases now require an `AuthenticatedContext` containing tenant and actor IDs. The API must construct it only after verifying the identity and active tenant membership; raw browser-supplied tenant/actor/role values are not trusted.
- Users are external identities keyed by issuer + subject. Memberships and roles are tenant-specific, allowing one identity to belong to more than one company.
- Roles map to permission keys. Authentication provider is deliberately not selected by this migration.
- Fiscal period boundaries and journal dates are stored as sortable Jalali `YYYYMMDD` integers, preserving the Domain calendar representation. Calendar validity and fiscal-period membership remain Domain/Application validation responsibilities.
- Money is stored as non-negative integer minor units in `NUMERIC(39,0)`, not floating point or PostgreSQL `BIGINT`, because Rust `i128` may exceed signed 64-bit range. Currency and scale are explicit on the journal header; each journal is single-currency.
- A posted journal and its lines are the general-ledger source. There is intentionally no duplicated mutable ledger table in this first schema.
- The unique document number constraint is scoped to tenant + fiscal year. A separate row-locked sequence table supports concurrent number allocation.
- Database triggers prevent updates/deletes of posted journal headers and changes to posted journal lines. Reversal/correction workflows must create new journals.
- Idempotency keys and audit events are separate operational records. They must be written in the same database transaction as posting.
- Cost-centre and project IDs are reserved in the line model but their master tables are not introduced until those domains are reviewed.

## Transaction contract for posting

The SQLx adapter must execute the following in one PostgreSQL transaction:

1. Set trusted tenant and actor context using transaction-local settings.
2. Resolve and verify active membership and the `journal.post` permission.
3. Insert or claim the idempotency key and verify the request hash.
4. Lock the target journal with `SELECT ... FOR UPDATE`; reject stale versions or already-posted state.
5. Lock/read the relevant fiscal period and authoritative account chart; lock the account rows used by the journal against concurrent deactivation or reclassification.
6. Reconstruct the Domain journal, run posting validation and verify all lines belong to the same tenant.
7. Atomically update status/version/posted_by/posted_at, append the audit event, and persist the idempotent result.
8. Commit. Any failure rolls back every write.

Document number allocation must use an atomic `UPDATE ... RETURNING` or row lock on `document_sequences`; never use `MAX(document_number) + 1`.

## Row-level security

The migration enables RLS on tenant-owned tables and compares each row's `tenant_id` to transaction-local `app.tenant_id`. The server must set this context only after authenticating the caller and validating membership. The runtime database role must not own these tables and must not have `BYPASSRLS`; migrations use a separate owner role.

These policies provide tenant isolation, not a complete authorization system. The Application boundary now requires an explicit `AuthenticatedContext` for reads and posting; the future API middleware must derive it from verified identity and membership. The service must still verify membership status and permission keys for every operation. Do not trust tenant IDs, user IDs or role claims supplied directly by the browser. RLS policies must be exercised by integration tests using the actual restricted runtime role.

## Deliberate scope limits

This migration does not yet implement the SQLx adapter, API routes, authentication provider, posting transaction, reversal workflow, approval workflow, full cost-centre/project domains, backup/restore or production role grants. The migration is executed against PostgreSQL 17 in CI. A restricted non-owner runtime role is also used in a disposable CI database to verify tenant-scoped row visibility and rejection of cross-tenant inserts. Broader RLS coverage across every tenant-owned table, posted-journal trigger behavior, transaction rollback and connection-pool context reset remain required before production use. It is the first schema slice and must be validated against PostgreSQL integration tests before production use.
