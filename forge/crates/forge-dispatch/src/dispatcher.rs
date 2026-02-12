use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;
use forge_core::task::TaskGraph;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use crate::pool::AgentPool;
use crate::error::DispatchError;
use tracing::{info, warn};

#[allow(dead_code)]
pub struct TaskDispatcher {
    graph: Arc<Mutex<TaskGraph>>,
    pool: Arc<AgentPool>,
    semaphore: Arc<Semaphore>,
    max_retries: u32,
}

impl TaskDispatcher {
    pub fn new(graph: TaskGraph, pool: Arc<AgentPool>, max_concurrent: usize, max_retries: u32) -> Self {
        Self {
            graph: Arc::new(Mutex::new(graph)),
            pool,
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
            max_retries,
        }
    }

    pub async fn dispatch_ready(&self) -> Result<Vec<Uuid>, DispatchError> {
        let mut graph = self.graph.lock().await;
        let ready: Vec<_> = graph.ready_tasks().iter().map(|t| {
            (t.id, t.title.clone(), t.description.clone())
        }).collect();

        let mut dispatched = Vec::new();

        for (id, title, description) in ready {
            graph.mark_running(&id);

            let prompt = format!("Task: {}\n\nDescription: {}", title, description);
            let msg = Envelope::new(
                AgentRole::Orchestrator,
                MessageTarget::Agent(AgentRole::Executor),
                MessageKind::TaskAssignment { task_id: id, prompt },
            );

            self.pool.send(AgentRole::Executor, msg).await?;
            dispatched.push(id);
            info!(%id, %title, "Task dispatched");
        }

        Ok(dispatched)
    }

    pub async fn handle_completion(&self, task_id: Uuid, output: String) {
        let mut graph = self.graph.lock().await;
        graph.mark_completed(&task_id, output);
        info!(%task_id, "Task marked completed");
    }

    pub async fn handle_failure(&self, task_id: Uuid) {
        let mut graph = self.graph.lock().await;
        graph.mark_failed(&task_id);
        warn!(%task_id, "Task marked failed");
    }

    pub async fn all_completed(&self) -> bool {
        let graph = self.graph.lock().await;
        graph.all_completed()
    }

    pub async fn has_ready_tasks(&self) -> bool {
        let graph = self.graph.lock().await;
        !graph.ready_tasks().is_empty()
    }

    pub fn graph(&self) -> Arc<Mutex<TaskGraph>> {
        self.graph.clone()
    }

    /// Dynamically add a single task
    pub async fn add_task(&self, task: forge_core::task::Task) {
        let mut graph = self.graph.lock().await;
        graph.add_task(task);
    }

    /// Dynamically add multiple tasks
    pub async fn add_tasks(&self, tasks: Vec<forge_core::task::Task>) {
        let mut graph = self.graph.lock().await;
        for task in tasks {
            graph.add_task(task);
        }
    }
}
