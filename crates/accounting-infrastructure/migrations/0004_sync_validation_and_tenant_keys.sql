-- Durable per-tenant validation leases and KMS-wrapped tenant data-key metadata.
-- Plaintext DEKs are never stored in PostgreSQL.
CREATE TABLE tenant_data_keys (
    tenant_id UUID NOT NULL REFERENCES tenants(id),
    key_id TEXT NOT NULL CHECK (length(btrim(key_id)) BETWEEN 1 AND 128),
    kms_key_reference TEXT NOT NULL CHECK (length(btrim(kms_key_reference)) BETWEEN 1 AND 512),
    wrapped_data_key BYTEA NOT NULL CHECK (octet_length(wrapped_data_key) BETWEEN 48 AND 4096),
    status TEXT NOT NULL CHECK (status IN ('active','retiring','revoked')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    rotated_from_key_id TEXT,
    PRIMARY KEY (tenant_id, key_id),
    FOREIGN KEY (tenant_id, rotated_from_key_id)
        REFERENCES tenant_data_keys(tenant_id, key_id),
    CHECK (rotated_from_key_id IS DISTINCT FROM key_id)
);
CREATE UNIQUE INDEX tenant_data_keys_one_active_idx
    ON tenant_data_keys(tenant_id) WHERE status = 'active';
ALTER TABLE tenant_data_keys ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_data_keys_isolation ON tenant_data_keys
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);

CREATE FUNCTION reject_tenant_data_key_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$$
BEGIN
    IF NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
       OR NEW.key_id IS DISTINCT FROM OLD.key_id
       OR NEW.kms_key_reference IS DISTINCT FROM OLD.kms_key_reference
       OR NEW.wrapped_data_key IS DISTINCT FROM OLD.wrapped_data_key
       OR NEW.created_at IS DISTINCT FROM OLD.created_at
       OR NEW.rotated_from_key_id IS DISTINCT FROM OLD.rotated_from_key_id
       OR NOT (
           (OLD.status='active' AND NEW.status IN ('retiring','revoked'))
           OR (OLD.status='retiring' AND NEW.status='revoked')
       ) THEN
        RAISE EXCEPTION 'tenant data-key metadata is immutable; only forward status transitions are allowed'
          USING ERRCODE = '55000';
    END IF;
    RETURN NEW;
END$$$;
CREATE TRIGGER tenant_data_keys_immutable
BEFORE UPDATE OR DELETE ON tenant_data_keys
FOR EACH ROW EXECUTE FUNCTION reject_tenant_data_key_mutation();

CREATE TABLE sync_validation_jobs (
    tenant_id UUID NOT NULL,
    operation_id UUID NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending','leased','retryable','completed')),
    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    lease_owner TEXT,
    lease_expires_at TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_error_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, operation_id),
    FOREIGN KEY (tenant_id, operation_id)
        REFERENCES sync_operations(tenant_id, operation_id),
    CHECK (
        (state = 'leased' AND lease_owner IS NOT NULL AND lease_expires_at IS NOT NULL)
        OR
        (state <> 'leased' AND lease_owner IS NULL AND lease_expires_at IS NULL)
    )
);
CREATE INDEX sync_validation_jobs_ready_idx
    ON sync_validation_jobs(tenant_id, available_at, operation_id)
    WHERE state IN ('pending','retryable');
CREATE INDEX sync_validation_jobs_expired_lease_idx
    ON sync_validation_jobs(tenant_id, lease_expires_at)
    WHERE state = 'leased';

ALTER TABLE sync_validation_jobs ENABLE ROW LEVEL SECURITY;
CREATE POLICY sync_validation_jobs_isolation ON sync_validation_jobs
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);

-- Deployment grants API enqueue-only and validator worker privileges to separate roles.
