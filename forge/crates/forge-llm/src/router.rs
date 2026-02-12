use std::collections::HashMap;
use forge_core::config::ForgeConfig;
use forge_core::task::Complexity;

pub struct ModelRouter {
    low: String,
    medium: String,
    high: String,
    agent_overrides: HashMap<String, String>,
}

impl ModelRouter {
    pub fn from_config(config: &ForgeConfig) -> Self {
        Self {
            low: config.models.low.clone(),
            medium: config.models.medium.clone(),
            high: config.models.high.clone(),
            agent_overrides: config.routing.agent_models.clone(),
        }
    }

    pub fn resolve(&self, complexity: Complexity) -> &str {
        match complexity {
            Complexity::Low => &self.low,
            Complexity::Medium => &self.medium,
            Complexity::High => &self.high,
        }
    }

    /// Resolve model for a specific agent, falling back to complexity-based routing
    pub fn resolve_for_agent(&self, agent_role: &str, complexity: Complexity) -> &str {
        if let Some(model) = self.agent_overrides.get(agent_role) {
            model.as_str()
        } else {
            self.resolve(complexity)
        }
    }
}
