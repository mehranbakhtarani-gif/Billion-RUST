//! Verified tenant and actor scope supplied by the authenticated API boundary.
//! Values must be created from server-validated identity and membership, never raw UI claims.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AuthenticatedContext {
    tenant_id: String,
    actor_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    EmptyTenantId,
    EmptyActorId,
}

impl AuthenticatedContext {
    pub fn new(tenant_id: impl Into<String>, actor_id: impl Into<String>) -> Result<Self, ContextError> {
        let tenant_id = tenant_id.into().trim().to_owned();
        let actor_id = actor_id.into().trim().to_owned();
        if tenant_id.is_empty() { return Err(ContextError::EmptyTenantId); }
        if actor_id.is_empty() { return Err(ContextError::EmptyActorId); }
        Ok(Self { tenant_id, actor_id })
    }

    pub fn tenant_id(&self) -> &str { &self.tenant_id }
    pub fn actor_id(&self) -> &str { &self.actor_id }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_scope_and_normalizes_whitespace() {
        assert_eq!(AuthenticatedContext::new(" ", "user"), Err(ContextError::EmptyTenantId));
        assert_eq!(AuthenticatedContext::new("tenant", " "), Err(ContextError::EmptyActorId));
        let context = AuthenticatedContext::new(" tenant-a ", " user-a ").unwrap();
        assert_eq!(context.tenant_id(), "tenant-a");
        assert_eq!(context.actor_id(), "user-a");
    }
}
