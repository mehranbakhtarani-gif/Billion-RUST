-- PostgreSQL integration checks for tenant RLS.
-- All fixture rows are inserted into the disposable CI database only.
INSERT INTO tenants (id, legal_name, status) VALUES
('00000000-0000-0000-0000-0000000000a1', 'CI tenant A', 'active'),
('00000000-0000-0000-0000-0000000000b2', 'CI tenant B', 'active');

CREATE ROLE billion_runtime_test NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT;
GRANT USAGE ON SCHEMA public TO billion_runtime_test;
GRANT SELECT, INSERT ON tenants TO billion_runtime_test;

SET ROLE billion_runtime_test;
SET app.tenant_id = '00000000-0000-0000-0000-0000000000a1';

DO $$
DECLARE visible_count INTEGER;
BEGIN
    SELECT count(*) INTO visible_count FROM tenants;
    IF visible_count <> 1 THEN
        RAISE EXCEPTION 'tenant A should see exactly one tenant row, saw %', visible_count;
    END IF;

    BEGIN
        INSERT INTO tenants (id, legal_name, status)
        VALUES ('00000000-0000-0000-0000-0000000000c3', 'Cross-tenant insert', 'active');
        RAISE EXCEPTION 'cross-tenant insert unexpectedly succeeded';
    EXCEPTION WHEN insufficient_privilege THEN
        NULL; -- Expected: RLS WITH CHECK rejects tenant B / unscoped insert.
    END;
END;
$$;

RESET ROLE;
RESET app.tenant_id;
DROP OWNED BY billion_runtime_test;
DROP ROLE billion_runtime_test;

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
        ('command_idempotency'), ('audit_events')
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
     '00000000-0000-0000-0000-0000000000e5', '100', 'CI bank account', 'general', 'asset', 'debit');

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
