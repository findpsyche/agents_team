use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::ChatMessage;
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use tracing::info;

pub struct BrainstormAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
}

impl BrainstormAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new() }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model }
    }
}

#[async_trait]
impl Agent for BrainstormAgent {
    fn role(&self) -> AgentRole { AgentRole::Brainstorm }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.medium.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::UserIntent { input } => {
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "brainstorm".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "brainstorm".into(), message: e.to_string() })?;

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some("You are a creative brainstorming assistant for software projects. Given a user's intent, you should:\n1. Parse and clarify the core intent\n2. Identify key requirements and constraints\n3. Suggest creative approaches and architectural ideas\n4. List potential challenges\n\nRespond in a structured markdown format.".to_string()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(input.clone()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                let response = client.chat(&self.model, messages, Some(0.7)).await
                    .map_err(|e| ForgeError::Agent { role: "brainstorm".into(), message: e.to_string() })?;

                // Write to context
                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section("brainstorm", "brainstorm", response.clone()).await;
                }

                info!("Brainstorm complete");

                let reply = Envelope::new(
                    AgentRole::Brainstorm,
                    MessageTarget::Agent(AgentRole::Planner),
                    MessageKind::BrainstormResult { ideas: response },
                ).with_correlation(msg.id);

                Ok(vec![reply])
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
