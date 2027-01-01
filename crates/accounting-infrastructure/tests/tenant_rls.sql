-- PostgreSQL integration checks for tenant RLS.
-- All fixture rows are inserted into the disposable CI database only.
INSERT INTO tenants (id, legal_name, status) VALUES
('00000000-0000-0000-0000-0000000000a1', 'CI tenant A', 'active'),
('00000000-0000-0000-0000-0000000000b2', 'CI tenant B', 'active');

-- A real LOGIN role is used by the SQLx adapter tests. It is deliberately
-- not the schema owner and has no elevated PostgreSQL attributes.
CREATE ROLE billion_runtime_test LOGIN PASSWORD 'ci_runtime_only'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;
GRANT CONNECT ON DATABASE billion_rust_test TO billion_runtime_test;
GRANT USAGE ON SCHEMA public TO billion_runtime_test;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO billion_runtime_test;
-- The API needs only the stable OIDC mapping; do not expose profile fields to
-- the runtime SQL role until a concrete use case requires them.
REVOKE SELECT ON app_users FROM billion_runtime_test;
GRANT SELECT (id, identity_issuer, identity_subject) ON app_users TO billion_runtime_test;
GRANT INSERT ON tenants TO billion_runtime_test;
GRANT UPDATE (status, posted_by, posted_at, updated_at, version)
    ON journal_entries TO billion_runtime_test;
GRANT INSERT ON audit_events TO billion_runtime_test;
GRANT INSERT, UPDATE ON command_idempotency TO billion_runtime_test;
GRANT SELECT, INSERT ON tenant_devices, sync_operations, sync_operation_results TO billion_runtime_test;
REVOKE SELECT ON sync_validation_jobs, tenant_data_keys FROM billion_runtime_test;
GRANT INSERT (tenant_id, operation_id) ON sync_validation_jobs TO billion_runtime_test;
GRANT UPDATE (revoked_at) ON tenant_devices TO billion_runtime_test;
GRANT SELECT, INSERT ON device_enrollment_challenges TO billion_runtime_test;
GRANT UPDATE (consumed_at) ON device_enrollment_challenges TO billion_runtime_test;

DO $$
DECLARE
    is_superuser BOOLEAN;
    bypasses_rls BOOLEAN;
    can_create_roles BOOLEAN;
    can_create_databases BOOLEAN;
    owns_relations BOOLEAN;
BEGIN
    SELECT rolsuper, rolbypassrls, rolcreaterole, rolcreatedb
      INTO is_superuser, bypasses_rls, can_create_roles, can_create_databases
      FROM pg_roles WHERE rolname = 'billion_runtime_test';
    SELECT EXISTS (
        SELECT 1 FROM pg_class c
        JOIN pg_roles r ON r.oid = c.relowner
        WHERE r.rolname = 'billion_runtime_test'
    ) INTO owns_relations;
    IF is_superuser OR bypasses_rls OR can_create_roles OR can_create_databases OR owns_relations THEN
        RAISE EXCEPTION 'runtime role has forbidden PostgreSQL privileges or owns relations';
    END IF;
END;
$$;

SET ROLE billion_runtime_test;
SET app.tenant_id = '00000000-0000-0000-0000-0000000000a1';

DO $$
DECLARE visible_count INTEGER;
BEGIN
    SELECT count(*) INTO visible_count FROM tenants;
    IF visible_count <> 1 THEN
        RAISE EXCEPTION 'tenant A should see exactly one tenant row, saw %', visible_count;
    END IF;

    SELECT count(*) INTO visible_count FROM accounts;
    IF visible_count <> 0 THEN
        RAISE EXCEPTION 'tenant A should not see unseeded accounts at this point';
    END IF;

    BEGIN
        INSERT INTO tenants (id, legal_name, status)
        VALUES ('00000000-0000-0000-0000-0000000000b2', 'Cross-tenant insert', 'active');
        RAISE EXCEPTION 'cross-tenant insert unexpectedly succeeded';
    EXCEPTION WHEN insufficient_privilege THEN
        NULL; -- Expected: RLS WITH CHECK rejects tenant B / unscoped insert.
    END;

    PERFORM set_config('app.tenant_id', '00000000-0000-0000-0000-0000000000b2', true);
    SELECT count(*) INTO visible_count FROM tenants;
    IF visible_count <> 1 THEN
        RAISE EXCEPTION 'tenant B should see only its own tenant row, saw %', visible_count;
    END IF;
END;
$$;

RESET ROLE;
RESET app.tenant_id;

-- Ensure every tenant-owned relation has RLS enabled and an isolation policy.
DO $$
DECLARE
    missing_rls TEXT;
BEGIN
    SELECT string_agg(required.table_name, ', ')
      INTO missing_rls
      FROM (VALUES
        ('tenants'), ('tenant_roles'), ('tenant_role_permissions'),
        ('tenant_memberships'), ('fiscal_periods'), ('accounts'), ('parties'),
        ('journal_entries'), ('journal_lines'), ('document_sequences'),
        ('command_idempotency'), ('audit_events'), ('sync_operation_decisions'), ('sync_validation_jobs'), ('tenant_data_keys')
      ) AS required(table_name)
      LEFT JOIN pg_class c ON c.relname = required.table_name
      LEFT JOIN pg_namespace n ON n.oid = c.relnamespace AND n.nspname = 'public'
      WHERE c.oid IS NULL OR n.oid IS NULL OR NOT c.relrowsecurity
         OR NOT EXISTS (
             SELECT 1 FROM pg_policies p
             WHERE p.schemaname = 'public'
               AND p.tablename = required.table_name
               AND p.policyname = required.table_name || '_isolation'
         );

    IF missing_rls IS NOT NULL THEN
        RAISE EXCEPTION 'missing RLS or isolation policy: %', missing_rls;
    END IF;
END;
$$;


-- Verify the database rejects changes to posted journal headers and lines.
INSERT INTO app_users (id, identity_issuer, identity_subject, display_name)
VALUES ('00000000-0000-0000-0000-0000000000d4', 'https://ci.invalid', 'rls-test-user', 'CI test user');

INSERT INTO fiscal_periods
    (tenant_id, fiscal_year, starts_on_jalali, ends_on_jalali, status)
VALUES
    ('00000000-0000-0000-0000-0000000000a1', 1404, 14040101, 14041229, 'open');

INSERT INTO accounts
    (tenant_id, id, code, title, level, account_group, normal_side)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000e5', '1', 'CI asset group', 'group', 'asset', 'debit'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000e6', '4', 'CI revenue group', 'group', 'revenue', 'credit');

INSERT INTO journal_entries
    (tenant_id, id, fiscal_year, document_number, jalali_date, status,
     currency, amount_scale, created_by, posted_by, posted_at)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f6', 1404, 'CI-POSTED-1', 14040910,
     'draft', 'IRR', 0,
     '00000000-0000-0000-0000-0000000000d4',
     NULL, NULL);

INSERT INTO journal_lines
    (tenant_id, journal_id, line_number, account_id, debit_minor_units, credit_minor_units)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f6', 1,
     '00000000-0000-0000-0000-0000000000e5', 100, 0);

UPDATE journal_entries
   SET status = 'posted',
       posted_by = '00000000-0000-0000-0000-0000000000d4',
       posted_at = now()
 WHERE tenant_id = '00000000-0000-0000-0000-0000000000a1'
   AND id = '00000000-0000-0000-0000-0000000000f6';

DO $$
BEGIN
    BEGIN
        UPDATE journal_entries
           SET description = 'attempted mutation'
         WHERE tenant_id = '00000000-0000-0000-0000-0000000000a1'
           AND id = '00000000-0000-0000-0000-0000000000f6';
        RAISE EXCEPTION 'posted journal header mutation unexpectedly succeeded';
    EXCEPTION WHEN SQLSTATE '55000' THEN
        NULL;
    END;

    BEGIN
        UPDATE journal_lines
           SET description = 'attempted mutation'
         WHERE tenant_id = '00000000-0000-0000-0000-0000000000a1'
           AND journal_id = '00000000-0000-0000-0000-0000000000f6'
           AND line_number = 1;
        RAISE EXCEPTION 'posted journal line mutation unexpectedly succeeded';
    EXCEPTION WHEN SQLSTATE '55000' THEN
        NULL;
    END;
END;
$$;


-- Isolated posting fixtures for the SQLx adapter integration test.
INSERT INTO tenant_roles (tenant_id, id, role_key, display_name)
VALUES ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000d7', 'ci-posting', 'CI posting role');
INSERT INTO tenant_role_permissions (tenant_id, role_id, permission_key)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'journal.post'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'ledger.trial_balance.read'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'journal.create_draft'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'sync.push'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'sync.pull'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d7', 'offline.grant.issue');
INSERT INTO tenant_memberships (tenant_id, user_id, role_id, status, joined_at)
VALUES ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000d4',
        '00000000-0000-0000-0000-0000000000d7', 'active', now());

-- Disposable fixture for the isolated sync validation adapter integration test.
INSERT INTO tenant_devices
    (tenant_id, device_id, actor_user_id, label, signing_public_key)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d9',
     '00000000-0000-0000-0000-0000000000d4',
     'CI sync validator device', decode(repeat('55', 32), 'hex'));

INSERT INTO tenant_data_keys
    (tenant_id, key_id, kms_key_reference, wrapped_data_key, status)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     'ci-test-key', 'ci-fake-kms-key', decode(repeat('77', 48), 'hex'), 'active');

INSERT INTO sync_operations
    (tenant_id, operation_id, device_id, actor_user_id, aggregate_type, aggregate_id,
     aggregate_revision, device_sequence, schema_version, created_at_device,
     payload_hash, encrypted_payload, device_signature, dependencies)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c1',
     '00000000-0000-0000-0000-0000000000d9',
     '00000000-0000-0000-0000-0000000000d4',
     'journal', '00000000-0000-0000-0000-0000000000c2',
     1, 1, 1, now(),
     decode(repeat('44', 32), 'hex'), decode('0200', 'hex'),
     decode(repeat('66', 64), 'hex'), '[]'::jsonb);

INSERT INTO sync_operation_results
    (tenant_id, operation_id, disposition, response_code, response_body)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c1',
     'pending_validation', 'awaiting_domain_validation', '{}'::jsonb);

INSERT INTO sync_validation_jobs (tenant_id, operation_id)
VALUES ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000c1');

-- Second operation deliberately references a missing key ID to verify durable retry.
INSERT INTO sync_operations
    (tenant_id, operation_id, device_id, actor_user_id, aggregate_type, aggregate_id,
     aggregate_revision, device_sequence, schema_version, created_at_device,
     payload_hash, encrypted_payload, device_signature, dependencies)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c3',
     '00000000-0000-0000-0000-0000000000d9',
     '00000000-0000-0000-0000-0000000000d4',
     'journal', '00000000-0000-0000-0000-0000000000c4',
     1, 2, 1, now(),
     decode(repeat('33', 32), 'hex'), decode('0200', 'hex'),
     decode(repeat('22', 64), 'hex'), '[]'::jsonb);
INSERT INTO sync_operation_results
    (tenant_id, operation_id, disposition, response_code, response_body)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c3',
     'pending_validation', 'awaiting_domain_validation', '{}'::jsonb);
INSERT INTO sync_validation_jobs (tenant_id, operation_id)
VALUES ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000c3');

-- A dependent operation must become claimable when its prerequisite reaches
-- a terminal rejected decision, so the worker can reject the dependent too.
INSERT INTO sync_operations
    (tenant_id, operation_id, device_id, actor_user_id, aggregate_type, aggregate_id,
     aggregate_revision, device_sequence, schema_version, created_at_device,
     payload_hash, encrypted_payload, device_signature, dependencies)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c5',
     '00000000-0000-0000-0000-0000000000d9',
     '00000000-0000-0000-0000-0000000000d4',
     'journal', '00000000-0000-0000-0000-0000000000c7',
     1, 3, 1, now(),
     decode(repeat('11', 32), 'hex'), decode('0200', 'hex'),
     decode(repeat('33', 64), 'hex'), '[]'::jsonb);
INSERT INTO sync_operation_decisions
    (decision_id, tenant_id, operation_id, disposition, response_code, response_body, accepted_sequence)
VALUES
    ('00000000-0000-0000-0000-0000000000ca',
     '00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c5',
     'rejected', 'prerequisite_rejected', '{}'::jsonb, NULL);

INSERT INTO sync_operations
    (tenant_id, operation_id, device_id, actor_user_id, aggregate_type, aggregate_id,
     aggregate_revision, device_sequence, schema_version, created_at_device,
     payload_hash, encrypted_payload, device_signature, dependencies)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c6',
     '00000000-0000-0000-0000-0000000000d9',
     '00000000-0000-0000-0000-0000000000d4',
     'journal', '00000000-0000-0000-0000-0000000000c8',
     1, 4, 1, now(),
     decode(repeat('22', 32), 'hex'), decode('0200', 'hex'),
     decode(repeat('44', 64), 'hex'),
     '["00000000-0000-0000-0000-0000000000c5"]'::jsonb);
INSERT INTO sync_operation_results
    (tenant_id, operation_id, disposition, response_code, response_body)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000c6',
     'pending_validation', 'awaiting_domain_validation', '{}'::jsonb);
INSERT INTO sync_validation_jobs (tenant_id, operation_id)
VALUES ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000c6');

INSERT INTO journal_entries
    (tenant_id, id, fiscal_year, document_number, jalali_date, status,
     currency, amount_scale, created_by)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f7', 1404, 'CI-DRAFT-POST', 14040911,
     'draft', 'IRR', 0, '00000000-0000-0000-0000-0000000000d4'),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f8', 1404, 'CI-DRAFT-ROLLBACK', 14040912,
     'draft', 'IRR', 0, '00000000-0000-0000-0000-0000000000d4');

INSERT INTO journal_lines
    (tenant_id, journal_id, line_number, account_id, debit_minor_units, credit_minor_units)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f7', 1,
     '00000000-0000-0000-0000-0000000000e5', 100, 0),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f7', 2,
     '00000000-0000-0000-0000-0000000000e6', 0, 100),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f8', 1,
     '00000000-0000-0000-0000-0000000000e5', 100, 0),
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000f8', 2,
     '00000000-0000-0000-0000-0000000000e6', 0, 90);


-- Idempotency persistence constraints and tenant isolation. These records are
-- disposable CI fixtures only; no application startup or production seed data.
INSERT INTO command_idempotency
    (tenant_id, actor_user_id, operation_key, idempotency_key, request_hash)
VALUES
    ('00000000-0000-0000-0000-0000000000a1',
     '00000000-0000-0000-0000-0000000000d4',
     'journal.post.v1', 'ci-idempotency-key-1', decode(repeat('11', 32), 'hex'));

DO $$
BEGIN
    BEGIN
        INSERT INTO command_idempotency
            (tenant_id, actor_user_id, operation_key, idempotency_key, request_hash)
        VALUES
            ('00000000-0000-0000-0000-0000000000a1',
             '00000000-0000-0000-0000-0000000000d4',
             'journal.post.v1', 'ci-idempotency-key-1', decode(repeat('22', 32), 'hex'));
        RAISE EXCEPTION 'duplicate idempotency scope unexpectedly succeeded';
    EXCEPTION WHEN unique_violation THEN
        NULL; -- Application must load the existing hash and compare it.
    END;
END;
$$;

CREATE ROLE billion_idempotency_test NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT;
GRANT USAGE ON SCHEMA public TO billion_idempotency_test;
GRANT SELECT, INSERT ON command_idempotency TO billion_idempotency_test;
SET ROLE billion_idempotency_test;
SET app.tenant_id = '00000000-0000-0000-0000-0000000000a1';

DO $$
DECLARE visible_count INTEGER;
BEGIN
    SELECT count(*) INTO visible_count FROM command_idempotency;
    IF visible_count <> 1 THEN
        RAISE EXCEPTION 'tenant A should see exactly one idempotency row, saw %', visible_count;
    END IF;

    BEGIN
        INSERT INTO command_idempotency
            (tenant_id, actor_user_id, operation_key, idempotency_key, request_hash)
        VALUES
            ('00000000-0000-0000-0000-0000000000b2',
             '00000000-0000-0000-0000-0000000000d4',
             'journal.post.v1', 'cross-tenant-idempotency-key', decode(repeat('33', 32), 'hex'));
        RAISE EXCEPTION 'cross-tenant idempotency insert unexpectedly succeeded';
    EXCEPTION WHEN insufficient_privilege THEN
        NULL; -- Expected: tenant RLS WITH CHECK rejects the row.
    END;
END;
$$;

RESET ROLE;
RESET app.tenant_id;
DROP OWNED BY billion_idempotency_test;
DROP ROLE billion_idempotency_test;

-- The runtime role must not be able to mutate authorization or accounting
-- reference data; UPDATE is limited to the posting state and idempotency rows.
DO $$
BEGIN
    IF has_table_privilege('billion_runtime_test', 'app_users', 'SELECT')
       OR NOT has_column_privilege('billion_runtime_test', 'app_users', 'identity_issuer', 'SELECT')
       OR NOT has_column_privilege('billion_runtime_test', 'app_users', 'identity_subject', 'SELECT')
       OR has_column_privilege('billion_runtime_test', 'app_users', 'display_name', 'SELECT') THEN
        RAISE EXCEPTION 'runtime role has excessive app_users read privileges';
    END IF;
    IF has_column_privilege('billion_runtime_test', 'tenant_memberships', 'status', 'UPDATE')
       OR has_column_privilege('billion_runtime_test', 'tenant_role_permissions', 'permission_key', 'UPDATE')
       OR has_column_privilege('billion_runtime_test', 'accounts', 'is_active', 'UPDATE')
       OR has_column_privilege('billion_runtime_test', 'fiscal_periods', 'status', 'UPDATE')
       OR has_column_privilege('billion_runtime_test', 'journal_lines', 'description', 'UPDATE') THEN
        RAISE EXCEPTION 'runtime role has an unexpected UPDATE privilege on protected tables';
    END IF;
    IF has_table_privilege('billion_runtime_test', 'journal_lines', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'accounts', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'tenant_memberships', 'DELETE') OR has_table_privilege('billion_runtime_test', 'sync_operations', 'UPDATE')
       OR has_table_privilege('billion_runtime_test', 'sync_operations', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_results', 'UPDATE')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_results', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_decisions', 'INSERT')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_decisions', 'UPDATE')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_decisions', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'sync_validation_jobs', 'SELECT')
       OR has_table_privilege('billion_runtime_test', 'sync_validation_jobs', 'UPDATE')
       OR has_table_privilege('billion_runtime_test', 'tenant_data_keys', 'SELECT')
       OR has_table_privilege('billion_runtime_test', 'tenant_devices', 'DELETE')
       OR has_table_privilege('billion_runtime_test', 'device_enrollment_challenges', 'DELETE') THEN
        RAISE EXCEPTION 'runtime role has an unexpected DELETE privilege';
    END IF;
END;
$$;


-- Only the isolated validation workload may append terminal sync decisions.
-- The API runtime can read outcomes but cannot manufacture central acceptance.
CREATE ROLE billion_sync_validator_test LOGIN PASSWORD 'ci_validator_only'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;
GRANT CONNECT ON DATABASE billion_rust_test TO billion_sync_validator_test;
GRANT USAGE ON SCHEMA public TO billion_sync_validator_test;
GRANT EXECUTE ON FUNCTION public.list_ready_sync_validation_tenants(integer) TO billion_sync_validator_test;
GRANT SELECT ON sync_operations, tenant_devices, tenant_memberships, tenant_roles,
    tenant_role_permissions, tenants, accounts, parties, fiscal_periods, tenant_data_keys,
    sync_validation_jobs, sync_operation_decisions, journal_entries TO billion_sync_validator_test;
GRANT UPDATE (state, available_at, lease_owner, lease_expires_at, attempts, last_error_code, updated_at)
    ON sync_validation_jobs TO billion_sync_validator_test;
GRANT INSERT ON sync_operation_decisions, journal_entries, journal_lines, audit_events TO billion_sync_validator_test;
GRANT USAGE, SELECT ON SEQUENCE sync_accepted_sequence TO billion_sync_validator_test;
DO $$
BEGIN
    IF NOT has_table_privilege('billion_sync_validator_test', 'sync_operation_decisions', 'INSERT')
       OR has_table_privilege('billion_sync_validator_test', 'sync_operation_decisions', 'UPDATE')
       OR has_table_privilege('billion_sync_validator_test', 'sync_operation_decisions', 'DELETE')
       OR NOT has_column_privilege('billion_sync_validator_test', 'sync_validation_jobs', 'state', 'UPDATE')
       OR NOT has_table_privilege('billion_sync_validator_test', 'tenant_data_keys', 'SELECT')
       OR NOT has_table_privilege('billion_sync_validator_test', 'journal_entries', 'INSERT')
       OR NOT has_table_privilege('billion_sync_validator_test', 'journal_lines', 'INSERT')
       OR has_table_privilege('billion_runtime_test', 'sync_operation_decisions', 'INSERT')
       OR has_table_privilege('billion_runtime_test', 'sync_validation_jobs', 'SELECT')
       OR has_table_privilege('billion_runtime_test', 'tenant_data_keys', 'SELECT')
       OR NOT has_function_privilege('billion_sync_validator_test', 'public.list_ready_sync_validation_tenants(integer)', 'EXECUTE')
       OR has_function_privilege('billion_runtime_test', 'public.list_ready_sync_validation_tenants(integer)', 'EXECUTE') THEN
        RAISE EXCEPTION 'sync validator and API runtime role boundaries are invalid';
    END IF;
END;$$;
-- Keep the isolated CI validator role alive for the dedicated adapter integration test.
