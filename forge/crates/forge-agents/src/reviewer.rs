use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::ChatMessage;
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use tracing::info;

pub struct ReviewerAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
    round: u32,
    max_rounds: u32,
}

impl ReviewerAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new(), round: 0, max_rounds: 3 }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model, round: 0, max_rounds: 3 }
    }
}

#[async_trait]
impl Agent for ReviewerAgent {
    fn role(&self) -> AgentRole { AgentRole::Reviewer }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.high.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::SearchValidation { findings, approved: search_approved } => {
                self.round += 1;
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "reviewer".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "reviewer".into(), message: e.to_string() })?;

                // Read plan and brainstorm from context
                let plan_content = if let Some(ctx) = &self.context {
                    ctx.read_section("plan", "reviewer").await.unwrap_or_default()
                } else {
                    String::new()
                };

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some(format!(
                            "You are a senior technical reviewer (round {}/{}). Review the plan and search validation findings. Either:\n1. APPROVE the plan if it's solid\n2. Provide specific FEEDBACK for revision\n\nEnd your response with exactly APPROVED or NEEDS_REVISION.",
                            self.round, self.max_rounds
                        )),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(format!(
                            "Plan:\n{}\n\nSearch Validation (approved={}):\n{}",
                            plan_content, search_approved, findings
                        )),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                let response = client.chat(&self.model, messages, Some(0.2)).await
                    .map_err(|e| ForgeError::Agent { role: "reviewer".into(), message: e.to_string() })?;

                let approved = response.contains("APPROVED") || self.round >= self.max_rounds;

                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section("review", "reviewer", response.clone()).await;
                }

                info!(round = self.round, approved, "Review complete");

                if approved {
                    // Send approval to Supervisor/Orchestrator to trigger dispatch
                    let reply = Envelope::new(
                        AgentRole::Reviewer,
                        MessageTarget::Supervisor,
                        MessageKind::ReviewFeedback { feedback: response, approved: true, round: self.round },
                    ).with_correlation(msg.id);
                    Ok(vec![reply])
                } else {
                    // Send feedback back to Planner for revision
                    let reply = Envelope::new(
                        AgentRole::Reviewer,
                        MessageTarget::Agent(AgentRole::Planner),
                        MessageKind::ReviewFeedback { feedback: response, approved: false, round: self.round },
                    ).with_correlation(msg.id);
                    Ok(vec![reply])
                }
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
