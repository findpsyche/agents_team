use std::collections::HashMap;
use crate::client::GatewayClient;
use crate::error::LlmError;
use forge_core::config::ForgeConfig;

pub struct GatewayPool {
    gateways: HashMap<String, GatewayClient>,
    model_to_gateway: HashMap<String, String>,
}

impl GatewayPool {
    pub fn from_config(config: &ForgeConfig) -> Result<Self, LlmError> {
        let mut gateways = HashMap::new();
        let mut model_to_gateway = HashMap::new();

        for (name, gw_config) in &config.gateways {
            let client = GatewayClient::new(
                &gw_config.base_url,
                &gw_config.api_key,
                config.dispatch.max_retries,
            )?;
            // Map each model served by this gateway
            for model in &gw_config.models {
                model_to_gateway.insert(model.clone(), name.clone());
            }
            gateways.insert(name.clone(), client);
        }

        // If no explicit model mappings, map all known models to default gateway
        if model_to_gateway.is_empty() {
            if let Some(default_name) = gateways.keys().next().cloned() {
                model_to_gateway.insert(config.models.low.clone(), default_name.clone());
                model_to_gateway.insert(config.models.medium.clone(), default_name.clone());
                model_to_gateway.insert(config.models.high.clone(), default_name);
            }
        }

        Ok(Self { gateways, model_to_gateway })
    }

    pub fn client_for_model(&self, model: &str) -> Result<&GatewayClient, LlmError> {
        let gateway_name = self.model_to_gateway.get(model)
            .or_else(|| self.gateways.keys().next())
            .ok_or_else(|| LlmError::Other(format!("No gateway for model: {}", model)))?;
        self.gateways.get(gateway_name)
            .ok_or_else(|| LlmError::Other(format!("Gateway '{}' not found", gateway_name)))
    }

    /// Get any available client (for backward compat)
    pub fn default_client(&self) -> Result<&GatewayClient, LlmError> {
        self.gateways.values().next()
            .ok_or_else(|| LlmError::Other("No gateways configured".into()))
    }
}
