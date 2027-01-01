-- Device enrollment and append-only synchronization log.
-- Payloads are authenticated ciphertext; the server never needs client vault keys.
CREATE TABLE tenant_devices (
    tenant_id UUID NOT NULL REFERENCES tenants(id),
    device_id UUID NOT NULL,
    actor_user_id UUID NOT NULL REFERENCES app_users(id),
    label TEXT NOT NULL,
    signing_public_key BYTEA NOT NULL,
    enrolled_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    PRIMARY KEY (tenant_id, device_id),
    FOREIGN KEY (tenant_id, actor_user_id) REFERENCES tenant_memberships(tenant_id, user_id),
    CHECK (length(btrim(label)) BETWEEN 1 AND 120),
    CHECK (octet_length(signing_public_key) = 32)
);
CREATE INDEX tenant_devices_actor_idx ON tenant_devices(tenant_id, actor_user_id)
    WHERE revoked_at IS NULL;

CREATE TABLE sync_operations (
    server_sequence BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    tenant_id UUID NOT NULL,
    operation_id UUID NOT NULL,
    device_id UUID NOT NULL,
    actor_user_id UUID NOT NULL,
    aggregate_type TEXT NOT NULL,
    aggregate_id TEXT NOT NULL,
    aggregate_revision BIGINT NOT NULL CHECK (aggregate_revision > 0),
    device_sequence BIGINT NOT NULL CHECK (device_sequence > 0),
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    created_at_device TIMESTAMPTZ NOT NULL,
    received_at_server TIMESTAMPTZ NOT NULL DEFAULT now(),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    encrypted_payload BYTEA NOT NULL,
    device_signature BYTEA NOT NULL CHECK (octet_length(device_signature) = 64),
    dependencies JSONB NOT NULL DEFAULT '[]'::jsonb,
    UNIQUE (tenant_id, operation_id),
    UNIQUE (tenant_id, device_id, device_sequence),
    FOREIGN KEY (tenant_id, device_id) REFERENCES tenant_devices(tenant_id, device_id),
    FOREIGN KEY (tenant_id, actor_user_id) REFERENCES tenant_memberships(tenant_id, user_id),
    CHECK (jsonb_typeof(dependencies) = 'array'),
    CHECK (length(btrim(aggregate_type)) BETWEEN 1 AND 80),
    CHECK (length(btrim(aggregate_id)) BETWEEN 1 AND 160)
);
CREATE INDEX sync_operations_pull_idx ON sync_operations(tenant_id, server_sequence);
CREATE INDEX sync_operations_aggregate_idx ON sync_operations(tenant_id, aggregate_type, aggregate_id, aggregate_revision);

CREATE TABLE sync_operation_results (
    tenant_id UUID NOT NULL,
    operation_id UUID NOT NULL,
    disposition TEXT NOT NULL CHECK (disposition IN ('pending_validation','accepted','conflict','rejected')),
    response_code TEXT NOT NULL,
    response_body JSONB NOT NULL,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, operation_id),
    FOREIGN KEY (tenant_id, operation_id) REFERENCES sync_operations(tenant_id, operation_id)
);

ALTER TABLE tenant_devices ENABLE ROW LEVEL SECURITY;
ALTER TABLE sync_operations ENABLE ROW LEVEL SECURITY;
ALTER TABLE sync_operation_results ENABLE ROW LEVEL SECURITY;

CREATE POLICY tenant_devices_isolation ON tenant_devices
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);
CREATE POLICY sync_operations_isolation ON sync_operations
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);
CREATE POLICY sync_operation_results_isolation ON sync_operation_results
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);

-- Operation envelopes and outcomes are immutable history. Resolution creates
-- a new operation; it never rewrites an earlier device submission.
CREATE FUNCTION reject_sync_history_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'synchronization history is append-only'
      USING ERRCODE = '55000';
END;
$$;
CREATE TRIGGER sync_operations_immutable
BEFORE UPDATE OR DELETE ON sync_operations
FOR EACH ROW EXECUTE FUNCTION reject_sync_history_mutation();
CREATE TRIGGER sync_operation_results_immutable
BEFORE UPDATE OR DELETE ON sync_operation_results
FOR EACH ROW EXECUTE FUNCTION reject_sync_history_mutation();

-- Pull cursors advance only over centrally accepted operations. An operation
-- received for validation cannot be skipped by a device cursor before acceptance.
CREATE SEQUENCE sync_accepted_sequence;
ALTER TABLE sync_operations ADD COLUMN accepted_sequence BIGINT UNIQUE;
CREATE INDEX sync_operations_accepted_pull_idx
    ON sync_operations(tenant_id, accepted_sequence)
    WHERE accepted_sequence IS NOT NULL;

CREATE TABLE device_enrollment_challenges (
    tenant_id UUID NOT NULL,
    challenge_id UUID NOT NULL,
    actor_user_id UUID NOT NULL,
    device_id UUID NOT NULL,
    nonce BYTEA NOT NULL CHECK (octet_length(nonce) = 32),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    PRIMARY KEY (tenant_id, challenge_id),
    FOREIGN KEY (tenant_id, actor_user_id) REFERENCES tenant_memberships(tenant_id, user_id),
    CHECK (expires_at > created_at)
);
CREATE INDEX device_enrollment_challenges_expiry_idx
    ON device_enrollment_challenges(tenant_id, expires_at)
    WHERE consumed_at IS NULL;
ALTER TABLE device_enrollment_challenges ENABLE ROW LEVEL SECURITY;
CREATE POLICY device_enrollment_challenges_isolation ON device_enrollment_challenges
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);
