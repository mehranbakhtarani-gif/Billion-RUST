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
DROP ROLE billion_runtime_test;
