use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::ChatMessage;
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use tracing::info;

pub struct ReporterAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
}

impl ReporterAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new() }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model }
    }
}

#[async_trait]
impl Agent for ReporterAgent {
    fn role(&self) -> AgentRole { AgentRole::Reporter }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.medium.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match &msg.kind {
            MessageKind::ReviewReport { .. } | MessageKind::TaskComplete { .. } => {
                // Collect all context sections
                let all_sections = if let Some(ctx) = &self.context {
                    ctx.read_sections_for_role("reporter").await
                } else {
                    Vec::new()
                };

                let context_text: String = all_sections.iter()
                    .map(|(id, content)| format!("### {}\n{}", id, content))
                    .collect::<Vec<_>>()
                    .join("\n\n");

                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "reporter".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "reporter".into(), message: e.to_string() })?;

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some("You are a technical report writer. Summarize the project execution results into a clear, structured final report covering: objectives, architecture, implementation details, code review findings, and recommendations.".to_string()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(format!("Project execution context:\n\n{}", context_text)),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                let summary = client.chat(&self.model, messages, Some(0.3)).await
                    .map_err(|e| ForgeError::Agent { role: "reporter".into(), message: e.to_string() })?;

                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section("report", "reporter", summary.clone()).await;
                }

                info!("Final report generated");

                let reply = Envelope::new(
                    AgentRole::Reporter,
                    MessageTarget::Supervisor,
                    MessageKind::FinalReport { summary },
                ).with_correlation(msg.id);
                Ok(vec![reply])
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
