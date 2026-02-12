use std::collections::HashMap;
use tokio::sync::mpsc;
use forge_core::agent::Agent;
use forge_core::message::{AgentRole, Envelope};
use tracing::{info, error};
use crate::error::DispatchError;

pub struct AgentHandle {
    pub role: AgentRole,
    pub tx: mpsc::Sender<Envelope>,
}

pub struct AgentPool {
    handles: HashMap<AgentRole, AgentHandle>,
    result_tx: mpsc::Sender<Envelope>,
    result_rx: Option<mpsc::Receiver<Envelope>>,
}

impl AgentPool {
    pub fn new(buffer_size: usize) -> Self {
        let (result_tx, result_rx) = mpsc::channel(buffer_size);
        Self {
            handles: HashMap::new(),
            result_tx,
            result_rx: Some(result_rx),
        }
    }

    pub fn spawn(&mut self, mut agent: Box<dyn Agent>) {
        let role = agent.role();
        let (tx, mut rx) = mpsc::channel::<Envelope>(64);
        let result_tx = self.result_tx.clone();

        tokio::spawn(async move {
            info!(?role, "Agent started");
            while let Some(msg) = rx.recv().await {
                let is_shutdown = matches!(msg.kind, forge_core::message::MessageKind::Shutdown);
                match agent.handle(msg).await {
                    Ok(replies) => {
                        for reply in replies {
                            if result_tx.send(reply).await.is_err() {
                                error!(?role, "Failed to send reply — result channel closed");
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        error!(?role, error = %e, "Agent handle error");
                    }
                }
                if is_shutdown {
                    info!(?role, "Agent shutting down");
                    let _ = agent.shutdown().await;
                    return;
                }
            }
            info!(?role, "Agent channel closed");
        });

        self.handles.insert(role, AgentHandle { role, tx });
    }

    pub async fn send(&self, role: AgentRole, msg: Envelope) -> Result<(), DispatchError> {
        let handle = self.handles.get(&role)
            .ok_or_else(|| DispatchError::Pool(format!("No agent for role {:?}", role)))?;
        handle.tx.send(msg).await
            .map_err(|_| DispatchError::Pool(format!("Agent {:?} channel closed", role)))
    }

    pub fn take_result_rx(&mut self) -> Option<mpsc::Receiver<Envelope>> {
        self.result_rx.take()
    }

    pub async fn broadcast_shutdown(&self) {
        for (role, handle) in &self.handles {
            let msg = Envelope::new(
                forge_core::message::AgentRole::Orchestrator,
                forge_core::message::MessageTarget::Agent(*role),
                forge_core::message::MessageKind::Shutdown,
            );
            let _ = handle.tx.send(msg).await;
        }
    }

    pub fn has_agent(&self, role: &AgentRole) -> bool {
        self.handles.contains_key(role)
    }
}
