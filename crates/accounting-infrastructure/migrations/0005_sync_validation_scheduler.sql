-- Cross-tenant scheduler exposes only tenant IDs with at least one currently
-- claimable validation job. Tenant payloads and operation details remain under RLS.
CREATE FUNCTION public.list_ready_sync_validation_tenants(p_limit integer)
RETURNS TABLE(tenant_id uuid)
LANGUAGE sql
SECURITY DEFINER
SET search_path = pg_catalog, public
AS $$
    SELECT j.tenant_id
    FROM public.sync_validation_jobs j
    JOIN public.sync_operations o
      ON o.tenant_id=j.tenant_id AND o.operation_id=j.operation_id
    WHERE (
        (j.state IN ('pending','retryable') AND j.available_at <= now())
        OR (j.state='leased' AND j.lease_expires_at <= now())
    )
    AND NOT EXISTS (
        SELECT 1
        FROM jsonb_array_elements_text(o.dependencies) dependency(operation_id)
        WHERE NOT EXISTS (
            SELECT 1
            FROM public.sync_operations prerequisite
            JOIN public.sync_operation_decisions outcome
              ON outcome.tenant_id=prerequisite.tenant_id
             AND outcome.operation_id=prerequisite.operation_id
            WHERE prerequisite.tenant_id=o.tenant_id
              AND prerequisite.operation_id=dependency.operation_id::uuid
              AND outcome.disposition='accepted'
        )
    )
    GROUP BY j.tenant_id
    ORDER BY min(j.available_at), j.tenant_id
    LIMIT LEAST(GREATEST(COALESCE(p_limit, 1), 1), 100);
$$;

-- The SECURITY DEFINER function is deliberately narrow: it reveals only tenant
-- identifiers needed for scheduling, never operation payloads or business data.
REVOKE ALL ON FUNCTION public.list_ready_sync_validation_tenants(integer) FROM PUBLIC;
