use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::ChatMessage;
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use tracing::info;

pub struct PlannerAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
}

impl PlannerAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new() }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model }
    }
}

#[async_trait]
impl Agent for PlannerAgent {
    fn role(&self) -> AgentRole { AgentRole::Planner }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.high.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::BrainstormResult { ideas } => {
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "planner".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "planner".into(), message: e.to_string() })?;

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some(r#"You are an expert software architect. Given brainstorming results, create:
1. A high-level architecture plan
2. A task breakdown as a JSON array of tasks

Each task in the JSON array should have:
- "title": string
- "description": string
- "complexity": "low" | "medium" | "high"
- "depends_on": array of task indices (0-based)
- "context_sections": array of section IDs to read
- "output_section": section ID to write to

Output format:
## Architecture
(your architecture plan)

## Tasks
```json
[...tasks array...]
```"#.to_string()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(format!("Brainstorm results:\n\n{}", ideas)),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                let response = client.chat(&self.model, messages, Some(0.3)).await
                    .map_err(|e| ForgeError::Agent { role: "planner".into(), message: e.to_string() })?;

                // Extract architecture and tasks JSON
                let (architecture, tasks_json) = split_plan_response(&response);

                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section("plan", "planner", architecture.clone()).await;
                    let _ = ctx.write_section("tasks", "planner", tasks_json.clone()).await;
                }

                info!("Planning complete");

                // Send to Searcher for validation
                let reply = Envelope::new(
                    AgentRole::Planner,
                    MessageTarget::Agent(AgentRole::Searcher),
                    MessageKind::Plan { architecture, tasks_json },
                ).with_correlation(msg.id);

                Ok(vec![reply])
            }
            MessageKind::ReviewFeedback { feedback: _, approved, round } => {
                if approved {
                    info!(round, "Plan approved by reviewer");
                    Ok(vec![])
                } else {
                    info!(round, "Plan needs revision");
                    // Re-plan with feedback (simplified: just forward to dispatcher)
                    Ok(vec![])
                }
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}

fn split_plan_response(response: &str) -> (String, String) {
    if let Some(json_start) = response.find("```json") {
        let arch = response[..json_start].trim().to_string();
        let json_part = &response[json_start + 7..];
        if let Some(json_end) = json_part.find("```") {
            let tasks = json_part[..json_end].trim().to_string();
            return (arch, tasks);
        }
    }
    (response.to_string(), "[]".to_string())
}
