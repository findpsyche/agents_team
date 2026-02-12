use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::{ChatMessage, ToolDefWrapper, ToolDefFunction};
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use forge_tools::registry::ToolRegistry;
use std::sync::Arc;
use tracing::info;

pub struct ExecutorAgent {
    id: usize,
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
    tools: Option<Arc<ToolRegistry>>,
}

impl ExecutorAgent {
    pub fn new(id: usize) -> Self {
        Self { id, gateway_pool: None, context: None, model: String::new(), tools: None }
    }

    pub fn with_deps(id: usize, gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String, tools: Arc<ToolRegistry>) -> Self {
        Self { id, gateway_pool: Some(gateway_pool), context: Some(context), model, tools: Some(tools) }
    }
}

#[async_trait]
impl Agent for ExecutorAgent {
    fn role(&self) -> AgentRole { AgentRole::Executor }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.medium.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::TaskAssignment { task_id, prompt } => {
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "executor".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "executor".into(), message: e.to_string() })?;

                info!(executor_id = self.id, %task_id, "Executing task");

                // Read plan context
                let plan_context = if let Some(ctx) = &self.context {
                    ctx.read_section("plan", "executor").await.unwrap_or_default()
                } else {
                    String::new()
                };

                // Build tool definitions for the LLM
                let tool_defs: Option<Vec<ToolDefWrapper>> = self.tools.as_ref().map(|registry| {
                    registry.definitions().into_iter().map(|td| ToolDefWrapper {
                        tool_type: "function".to_string(),
                        function: ToolDefFunction {
                            name: td.name,
                            description: td.description,
                            parameters: td.parameters,
                        },
                    }).collect()
                });

                let mut messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some(format!(
                            "You are an expert code generator and executor. You have access to tools for file operations and shell commands. Use them to complete the task.\n\nProject context:\n{}",
                            plan_context
                        )),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(prompt),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                // Tool-calling loop
                let max_iterations = 20;
                let mut final_output = String::new();

                for iteration in 0..max_iterations {
                    let response = client.chat_with_tools(
                        &self.model,
                        messages.clone(),
                        Some(0.2),
                        tool_defs.clone(),
                    ).await.map_err(|e| ForgeError::Agent { role: "executor".into(), message: e.to_string() })?;

                    // Check if LLM wants to call tools
                    if let Some(tool_calls) = &response.tool_calls {
                        if !tool_calls.is_empty() {
                            // Add assistant message with tool calls to history
                            messages.push(response.clone());

                            // Execute each tool call
                            for tc in tool_calls {
                                let tool_result = if let Some(registry) = &self.tools {
                                    let args: serde_json::Value = serde_json::from_str(&tc.function.arguments)
                                        .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                                    match registry.execute(&tc.function.name, args).await {
                                        Ok(output) => output,
                                        Err(e) => format!("Error: {}", e),
                                    }
                                } else {
                                    "No tools available".to_string()
                                };

                                tracing::debug!(tool = %tc.function.name, iteration, "Tool executed");

                                // Add tool result message
                                messages.push(ChatMessage {
                                    role: "tool".to_string(),
                                    content: Some(tool_result),
                                    tool_calls: None,
                                    tool_call_id: Some(tc.id.clone()),
                                });
                            }
                            continue;
                        }
                    }

                    // No tool calls — LLM is done
                    final_output = response.content.unwrap_or_default();
                    break;
                }

                let section_id = format!("exec:{}", self.id);
                if let Some(ctx) = &self.context {
                    let _ = ctx.write_section(&section_id, "executor", final_output.clone()).await;
                }

                info!(executor_id = self.id, %task_id, "Task completed");

                let reply = Envelope::new(
                    AgentRole::Executor,
                    MessageTarget::Supervisor,
                    MessageKind::TaskComplete { task_id, output: final_output },
                ).with_correlation(msg.id);
                Ok(vec![reply])
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
