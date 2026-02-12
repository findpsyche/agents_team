use thiserror::Error;

#[derive(Debug, Error)]
pub enum ForgeError {
    #[error("LLM gateway error: {0}")]
    Gateway(String),
    #[error("Context file error: {0}")]
    Context(String),
    #[error("Agent error: {role} — {message}")]
    Agent { role: String, message: String },
    #[error("Task error: {0}")]
    Task(String),
    #[error("Config error: {0}")]
    Config(String),
    #[error("Review error: {0}")]
    Review(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, ForgeError>;
