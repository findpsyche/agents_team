use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::error::ForgeError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeConfig {
    /// Legacy single gateway (backward compat)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<LegacyGatewayConfig>,
    /// Multi-gateway config
    #[serde(default)]
    pub gateways: HashMap<String, GatewayConfig>,
    pub models: ModelConfig,
    pub dispatch: DispatchConfig,
    pub context: ContextConfig,
    pub review: ReviewConfig,
    #[serde(default)]
    pub routing: RoutingConfig,
    #[serde(default)]
    pub tools: ToolsConfig,
}

/// Legacy single gateway for backward compatibility
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyGatewayConfig {
    pub base_url: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayConfig {
    pub base_url: String,
    pub api_key: String,
    #[serde(default)]
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub low: String,
    pub medium: String,
    pub high: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchConfig {
    pub max_concurrent_agents: usize,
    pub max_retries: u32,
    pub task_timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextConfig {
    pub doc_path: String,
    pub debounce_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewConfig {
    pub perspectives: Vec<String>,
    pub security_model: String,
    pub default_model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoutingConfig {
    #[serde(default)]
    pub agent_models: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolsConfig {
    #[serde(default = "default_tools")]
    pub enabled: Vec<String>,
    #[serde(default = "default_working_dir")]
    pub working_dir: String,
    #[serde(default = "default_bash_timeout")]
    pub bash_timeout_ms: u64,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            enabled: default_tools(),
            working_dir: default_working_dir(),
            bash_timeout_ms: default_bash_timeout(),
        }
    }
}

fn default_tools() -> Vec<String> {
    vec![
        "file_read".into(), "file_write".into(), "file_search".into(),
        "grep".into(), "bash".into(), "list_dir".into(),
    ]
}

fn default_working_dir() -> String { ".".into() }
fn default_bash_timeout() -> u64 { 30000 }

impl ForgeConfig {
    pub fn from_file(path: &str) -> Result<Self, ForgeError> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| ForgeError::Config(format!("Failed to read config: {e}")))?;
        let mut config: Self = toml::from_str(&content)
            .map_err(|e| ForgeError::Config(format!("Failed to parse config: {e}")))?;
        config.normalize_gateways();
        Ok(config)
    }

    /// If legacy single [gateway] is present and gateways map is empty,
    /// convert it to gateways["default"]
    fn normalize_gateways(&mut self) {
        if self.gateways.is_empty() {
            if let Some(legacy) = self.gateway.take() {
                self.gateways.insert("default".to_string(), GatewayConfig {
                    base_url: legacy.base_url,
                    api_key: legacy.api_key,
                    models: vec![],
                });
            }
        }
    }

    /// Get the first available gateway config (for backward compat)
    pub fn default_gateway(&self) -> Option<&GatewayConfig> {
        self.gateways.get("default").or_else(|| self.gateways.values().next())
    }

    pub fn model_for_complexity(&self, complexity: crate::task::Complexity) -> &str {
        match complexity {
            crate::task::Complexity::Low => &self.models.low,
            crate::task::Complexity::Medium => &self.models.medium,
            crate::task::Complexity::High => &self.models.high,
        }
    }
}
