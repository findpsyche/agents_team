use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::{ChatMessage, ToolDefWrapper, ToolDefFunction};
use forge_llm::pool::GatewayPool;
use forge_context::store::ContextStore;
use std::sync::Arc;
use serde_json::json;
use tracing::info;

#[allow(dead_code)]
pub struct OrchestratorAgent {
    gateway_pool: Option<Arc<GatewayPool>>,
    context: Option<Arc<ContextStore>>,
    model: String,
}

impl OrchestratorAgent {
    pub fn new() -> Self {
        Self { gateway_pool: None, context: None, model: String::new() }
    }

    pub fn with_deps(gateway_pool: Arc<GatewayPool>, context: Arc<ContextStore>, model: String) -> Self {
        Self { gateway_pool: Some(gateway_pool), context: Some(context), model }
    }

    fn dispatch_tool_def() -> ToolDefWrapper {
        ToolDefWrapper {
            tool_type: "function".to_string(),
            function: ToolDefFunction {
                name: "dispatch_agent".to_string(),
                description: "Dispatch a task to a specialized agent. Use this to route work to the appropriate agent based on the task requirements.".to_string(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "agent": {
                            "type": "string",
                            "enum": ["brainstorm", "planner", "searcher", "reviewer", "executor", "code_reviewer", "reporter"],
                            "description": "Which agent to dispatch to"
                        },
                        "task": {
                            "type": "string",
                            "description": "Detailed task description for the agent"
                        },
                        "wait": {
                            "type": "boolean",
                            "description": "Whether to wait for the agent to complete before continuing"
                        }
                    },
                    "required": ["agent", "task"]
                }),
            },
        }
    }

    fn parse_agent_role(name: &str) -> Option<AgentRole> {
        match name {
            "brainstorm" => Some(AgentRole::Brainstorm),
            "planner" => Some(AgentRole::Planner),
            "searcher" => Some(AgentRole::Searcher),
            "reviewer" => Some(AgentRole::Reviewer),
            "executor" => Some(AgentRole::Executor),
            "code_reviewer" => Some(AgentRole::CodeReviewer),
            "reporter" => Some(AgentRole::Reporter),
            _ => None,
        }
    }
}

#[async_trait]
impl Agent for OrchestratorAgent {
    fn role(&self) -> AgentRole { AgentRole::Orchestrator }

    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError> {
        self.model = ctx.config.models.high.clone();
        Ok(())
    }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::UserIntent { input } => {
                let pool = self.gateway_pool.as_ref()
                    .ok_or_else(|| ForgeError::Agent { role: "orchestrator".into(), message: "Not initialized".into() })?;
                let client = pool.client_for_model(&self.model)
                    .map_err(|e| ForgeError::Agent { role: "orchestrator".into(), message: e.to_string() })?;

                info!("Orchestrator analyzing user input");

                let tools = vec![Self::dispatch_tool_def()];

                let mut messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: Some(
                            "You are an intelligent orchestrator for a multi-agent software engineering system. \
                            Analyze the user's request and decide which agents to dispatch.\n\n\
                            Available agents:\n\
                            - brainstorm: Creative ideation, exploring approaches\n\
                            - planner: Architecture design, task breakdown\n\
                            - searcher: Validate plans, check feasibility\n\
                            - reviewer: Review plans and provide feedback\n\
                            - executor: Execute tasks, write code, use tools (file ops, shell commands)\n\
                            - code_reviewer: Review code quality and security\n\
                            - reporter: Generate final summary reports\n\n\
                            For simple tasks (read a file, run a command, small code change), dispatch directly to executor.\n\
                            For complex tasks (build a system, refactor architecture), use the full pipeline: brainstorm → planner → searcher → reviewer → executor → reporter.\n\
                            For medium tasks, use your judgment to skip unnecessary stages.\n\n\
                            Use the dispatch_agent tool to route work. You can dispatch multiple agents sequentially.".to_string()
                        ),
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

                let mut dispatches = Vec::new();
                let max_iterations = 10;

                for _ in 0..max_iterations {
                    let response = client.chat_with_tools(
                        &self.model,
                        messages.clone(),
                        Some(0.3),
                        Some(tools.clone()),
                    ).await.map_err(|e| ForgeError::Agent { role: "orchestrator".into(), message: e.to_string() })?;

                    if let Some(tool_calls) = &response.tool_calls {
                        if !tool_calls.is_empty() {
                            messages.push(response.clone());

                            for tc in tool_calls {
                                if tc.function.name == "dispatch_agent" {
                                    let args: serde_json::Value = serde_json::from_str(&tc.function.arguments)
                                        .unwrap_or_default();
                                    let agent_name = args.get("agent").and_then(|v| v.as_str()).unwrap_or("");
                                    let task = args.get("task").and_then(|v| v.as_str()).unwrap_or("");

                                    if let Some(role) = Self::parse_agent_role(agent_name) {
                                        info!(agent = %agent_name, "Orchestrator dispatching to agent");
                                        dispatches.push((role, task.to_string()));

                                        messages.push(ChatMessage {
                                            role: "tool".to_string(),
                                            content: Some(format!("Dispatched task to {} agent successfully.", agent_name)),
                                            tool_calls: None,
                                            tool_call_id: Some(tc.id.clone()),
                                        });
                                    } else {
                                        messages.push(ChatMessage {
                                            role: "tool".to_string(),
                                            content: Some(format!("Unknown agent: {}", agent_name)),
                                            tool_calls: None,
                                            tool_call_id: Some(tc.id.clone()),
                                        });
                                    }
                                }
                            }
                            continue;
                        }
                    }

                    // No more tool calls — orchestrator is done planning
                    break;
                }

                // Convert dispatches to Envelope messages
                let mut replies: Vec<Envelope> = Vec::new();

                if dispatches.is_empty() {
                    // Default: send to executor directly
                    info!("No dispatches planned, defaulting to executor");
                    let reply = Envelope::new(
                        AgentRole::Orchestrator,
                        MessageTarget::Agent(AgentRole::Executor),
                        MessageKind::TaskAssignment {
                            task_id: uuid::Uuid::new_v4(),
                            prompt: input,
                        },
                    ).with_correlation(msg.id);
                    replies.push(reply);
                } else {
                    for (role, task) in dispatches {
                        let kind = match role {
                            AgentRole::Brainstorm => MessageKind::UserIntent { input: task },
                            AgentRole::Executor => MessageKind::TaskAssignment {
                                task_id: uuid::Uuid::new_v4(),
                                prompt: task,
                            },
                            _ => MessageKind::UserIntent { input: task },
                        };
                        let reply = Envelope::new(
                            AgentRole::Orchestrator,
                            MessageTarget::Agent(role),
                            kind,
                        ).with_correlation(msg.id);
                        replies.push(reply);
                    }
                }

                Ok(replies)
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
