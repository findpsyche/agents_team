use std::sync::Arc;
use tokio::sync::mpsc;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use crate::dispatcher::TaskDispatcher;
use crate::pool::AgentPool;
use crate::error::DispatchError;
use tracing::{info, warn, error};

pub struct Supervisor {
    dispatcher: Arc<TaskDispatcher>,
    pool: Arc<AgentPool>,
}

impl Supervisor {
    pub fn new(dispatcher: Arc<TaskDispatcher>, pool: Arc<AgentPool>) -> Self {
        Self { dispatcher, pool }
    }

    /// Main supervisor loop: routes messages from agents and manages task lifecycle
    pub async fn run(&self, mut result_rx: mpsc::Receiver<Envelope>) -> Result<String, DispatchError> {
        // Initial dispatch
        self.dispatcher.dispatch_ready().await?;

        loop {
            match result_rx.recv().await {
                Some(envelope) => {
                    match &envelope.kind {
                        MessageKind::TaskComplete { task_id, output } => {
                            self.dispatcher.handle_completion(*task_id, output.clone()).await;

                            // Dispatch newly ready tasks
                            if self.dispatcher.has_ready_tasks().await {
                                self.dispatcher.dispatch_ready().await?;
                            }

                            // Check if all done
                            if self.dispatcher.all_completed().await {
                                info!("All tasks completed — requesting final report");
                                // Trigger reporter
                                let report_msg = Envelope::new(
                                    AgentRole::Orchestrator,
                                    MessageTarget::Agent(AgentRole::Reporter),
                                    MessageKind::TaskComplete {
                                        task_id: *task_id,
                                        output: "All tasks completed".to_string(),
                                    },
                                );
                                let _ = self.pool.send(AgentRole::Reporter, report_msg).await;
                            }
                        }
                        MessageKind::TaskFailed { task_id, error: err_msg } => {
                            warn!(%task_id, error = %err_msg, "Task failed");
                            self.dispatcher.handle_failure(*task_id).await;
                        }
                        MessageKind::FinalReport { summary } => {
                            info!("Final report received");
                            self.pool.broadcast_shutdown().await;
                            return Ok(summary.clone());
                        }
                        MessageKind::ReviewFeedback { approved: true, .. } => {
                            info!("Plan approved — starting task dispatch");
                            self.dispatcher.dispatch_ready().await?;
                        }
                        MessageKind::AskUser { question, context: _ } => {
                            info!(%question, "Agent requesting user input");
                            // For now, log and skip — Phase 3 REPL will handle routing
                            warn!("AskUser not yet routed to user channel");
                        }
                        // Route messages to target agents
                        _ => {
                            match &envelope.to {
                                MessageTarget::Agent(role) => {
                                    if let Err(e) = self.pool.send(*role, envelope.clone()).await {
                                        error!(?role, error = %e, "Failed to route message");
                                    }
                                }
                                MessageTarget::Broadcast => {
                                    // Broadcast not implemented yet
                                }
                                MessageTarget::Supervisor => {
                                    // Already handled above
                                }
                            }
                        }
                    }
                }
                None => {
                    warn!("Result channel closed");
                    break;
                }
            }
        }

        Err(DispatchError::Supervisor("Result channel closed unexpectedly".into()))
    }
}
