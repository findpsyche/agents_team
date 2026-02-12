use thiserror::Error;

#[derive(Debug, Error)]
pub enum DispatchError {
    #[error("Agent pool error: {0}")]
    Pool(String),
    #[error("Task dispatch error: {0}")]
    Dispatch(String),
    #[error("Supervisor error: {0}")]
    Supervisor(String),
    #[error("Agent {role} failed: {message}")]
    AgentFailed { role: String, message: String },
    #[error("Timeout waiting for task {0}")]
    Timeout(String),
}
