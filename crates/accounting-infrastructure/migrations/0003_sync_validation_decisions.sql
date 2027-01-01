-- Terminal validation outcomes are immutable decisions, separate from the
-- immutable pending-ingress receipt. Only the dedicated validator role may insert.
CREATE TABLE sync_operation_decisions (
    decision_id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    operation_id UUID NOT NULL,
    disposition TEXT NOT NULL CHECK (disposition IN ('accepted','conflict','rejected')),
    response_code TEXT NOT NULL,
    response_body JSONB NOT NULL,
    accepted_sequence BIGINT UNIQUE,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, operation_id)
        REFERENCES sync_operations(tenant_id, operation_id),
    UNIQUE (tenant_id, operation_id),
    CHECK (
        (disposition = 'accepted' AND accepted_sequence IS NOT NULL)
        OR
        (disposition IN ('conflict','rejected') AND accepted_sequence IS NULL)
    )
);

CREATE SEQUENCE sync_accepted_sequence;
ALTER TABLE sync_operations DROP COLUMN accepted_sequence;

CREATE INDEX sync_operation_decisions_pull_idx
    ON sync_operation_decisions(tenant_id, accepted_sequence)
    WHERE disposition = 'accepted';

ALTER TABLE sync_operation_decisions ENABLE ROW LEVEL SECURITY;
CREATE POLICY sync_operation_decisions_isolation ON sync_operation_decisions
 USING (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid)
 WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', TRUE), '')::uuid);

CREATE FUNCTION reject_sync_decision_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'synchronization decisions are append-only'
      USING ERRCODE = '55000';
END;
$$;
CREATE TRIGGER sync_operation_decisions_immutable
BEFORE UPDATE OR DELETE ON sync_operation_decisions
FOR EACH ROW EXECUTE FUNCTION reject_sync_decision_mutation();

-- API runtime may read decisions but cannot manufacture acceptance. The
-- dedicated validator workload receives INSERT only through deployment grants.
