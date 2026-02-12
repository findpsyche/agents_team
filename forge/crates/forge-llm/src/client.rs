use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tracing::warn;
use forge_core::config::ForgeConfig;
use crate::error::LlmError;
use crate::stream::SseStream;

#[derive(Debug, Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<ToolDefWrapper>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallResponse>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallResponse {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: String,
    pub function: ToolFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefWrapper {
    #[serde(rename = "type")]
    pub tool_type: String,
    pub function: ToolDefFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefFunction {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChatMessage,
}

pub struct GatewayClient {
    http: Client,
    base_url: Url,
    api_key: String,
    max_retries: u32,
}

impl GatewayClient {
    pub fn from_config(config: &ForgeConfig) -> Result<Self, LlmError> {
        let gw = config.default_gateway()
            .ok_or_else(|| LlmError::Other("No gateway configured".into()))?;
        let base_url = Url::parse(&gw.base_url)
            .map_err(|e| LlmError::Other(format!("Invalid base URL: {e}")))?;
        Ok(Self {
            http: Client::new(),
            base_url,
            api_key: gw.api_key.clone(),
            max_retries: config.dispatch.max_retries,
        })
    }

    pub fn new(base_url: &str, api_key: &str, max_retries: u32) -> Result<Self, LlmError> {
        let base_url = Url::parse(base_url)
            .map_err(|e| LlmError::Other(format!("Invalid base URL: {e}")))?;
        Ok(Self {
            http: Client::new(),
            base_url,
            api_key: api_key.to_string(),
            max_retries,
        })
    }

    pub async fn chat(
        &self,
        model: &str,
        messages: Vec<ChatMessage>,
        temperature: Option<f32>,
    ) -> Result<String, LlmError> {
        let url = self.base_url.join("chat/completions")
            .map_err(|e| LlmError::Other(format!("URL join error: {e}")))?;

        let request = ChatRequest {
            model: model.to_string(),
            messages,
            temperature,
            stream: false,
            tools: None,
        };

        for attempt in 0..=self.max_retries {
            let resp = self.http.post(url.clone())
                .header("Authorization", format!("Bearer {}", self.api_key))
                .header("Content-Type", "application/json")
                .json(&request)
                .send()
                .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    let body: ChatResponse = r.json().await.map_err(LlmError::Http)?;
                    if let Some(choice) = body.choices.into_iter().next() {
                        return Ok(choice.message.content.unwrap_or_default());
                    }
                    return Err(LlmError::Other("No choices in response".into()));
                }
                Ok(r) => {
                    let status = r.status().as_u16();
                    let body = r.text().await.unwrap_or_default();
                    if attempt < self.max_retries && (status == 429 || status >= 500) {
                        warn!(attempt, status, "Retrying after gateway error");
                        tokio::time::sleep(std::time::Duration::from_millis(1000 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(LlmError::GatewayResponse { status, body });
                }
                Err(e) => {
                    if attempt < self.max_retries {
                        warn!(attempt, error = %e, "Retrying after HTTP error");
                        tokio::time::sleep(std::time::Duration::from_millis(1000 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(LlmError::Http(e));
                }
            }
        }
        Err(LlmError::RetriesExhausted)
    }

    pub async fn chat_with_tools(
        &self,
        model: &str,
        messages: Vec<ChatMessage>,
        temperature: Option<f32>,
        tools: Option<Vec<ToolDefWrapper>>,
    ) -> Result<ChatMessage, LlmError> {
        let url = self.base_url.join("chat/completions")
            .map_err(|e| LlmError::Other(format!("URL join error: {e}")))?;

        let request = ChatRequest {
            model: model.to_string(),
            messages,
            temperature,
            stream: false,
            tools,
        };

        for attempt in 0..=self.max_retries {
            let resp = self.http.post(url.clone())
                .header("Authorization", format!("Bearer {}", self.api_key))
                .header("Content-Type", "application/json")
                .json(&request)
                .send()
                .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    let body: ChatResponse = r.json().await.map_err(LlmError::Http)?;
                    if let Some(choice) = body.choices.into_iter().next() {
                        return Ok(choice.message);
                    }
                    return Err(LlmError::Other("No choices in response".into()));
                }
                Ok(r) => {
                    let status = r.status().as_u16();
                    let body = r.text().await.unwrap_or_default();
                    if attempt < self.max_retries && (status == 429 || status >= 500) {
                        warn!(attempt, status, "Retrying after gateway error");
                        tokio::time::sleep(std::time::Duration::from_millis(1000 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(LlmError::GatewayResponse { status, body });
                }
                Err(e) => {
                    if attempt < self.max_retries {
                        warn!(attempt, error = %e, "Retrying after HTTP error");
                        tokio::time::sleep(std::time::Duration::from_millis(1000 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(LlmError::Http(e));
                }
            }
        }
        Err(LlmError::RetriesExhausted)
    }

    pub async fn chat_stream(
        &self,
        model: &str,
        messages: Vec<ChatMessage>,
        temperature: Option<f32>,
    ) -> Result<SseStream, LlmError> {
        let url = self.base_url.join("chat/completions")
            .map_err(|e| LlmError::Other(format!("URL join error: {e}")))?;

        let request = ChatRequest {
            model: model.to_string(),
            messages,
            temperature,
            stream: true,
            tools: None,
        };

        let resp = self.http.post(url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await
            .map_err(LlmError::Http)?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::GatewayResponse { status, body });
        }

        Ok(SseStream::new(resp))
    }
}
