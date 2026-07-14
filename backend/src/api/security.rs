use std::sync::Arc;

use uuid::Uuid;

#[derive(Clone)]
pub struct ProcessSecurityState {
    server_instance_id: Arc<str>,
    mutation_token: Arc<str>,
}

impl ProcessSecurityState {
    pub fn new() -> Self {
        Self {
            server_instance_id: Uuid::new_v4().to_string().into(),
            mutation_token: Uuid::new_v4().to_string().into(),
        }
    }

    pub fn server_instance_id(&self) -> &str {
        &self.server_instance_id
    }

    pub fn mutation_token(&self) -> &str {
        &self.mutation_token
    }

    pub fn accepts_mutation_token(&self, candidate: &str) -> bool {
        candidate == self.mutation_token.as_ref()
    }
}

impl Default for ProcessSecurityState {
    fn default() -> Self {
        Self::new()
    }
}
