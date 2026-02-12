use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::ChatMessage;
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use tracing::info;

pub struct SearcherAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
}

impl SearcherAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new() }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model }
    }
}

#[async_trait]
impl Agent for SearcherAgent {
    fn role(&self) -> AgentRole { AgentRole::Searcher }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.medium.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::Plan { architecture, tasks_json } => {
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "searcher".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "searcher".into(), message: e.to_string() })?;

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some("You are a technical validation assistant. Given an architecture plan and task list, validate:\n1. Are the chosen technologies appropriate?\n2. Are there any missing dependencies or compatibility issues?\n3. Is the task breakdown reasonable and complete?\n4. Any security or performance concerns?\n\nProvide a structured validation report. End with APPROVED or NEEDS_REVISION.".to_string()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(format!("Architecture:\n{}\n\nTasks:\n{}", architecture, tasks_json)),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                let response = client.chat(&self.model, messages, Some(0.2)).await
                    .map_err(|e| ForgeError::Agent { role: "searcher".into(), message: e.to_string() })?;

                let approved = response.contains("APPROVED");

                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section("search", "searcher", response.clone()).await;
                }

                info!(approved, "Search validation complete");

                let reply = Envelope::new(
                    AgentRole::Searcher,
                    MessageTarget::Agent(AgentRole::Reviewer),
                    MessageKind::SearchValidation { findings: response, approved },
                ).with_correlation(msg.id);

                Ok(vec![reply])
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
