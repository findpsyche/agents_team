use thiserror::Error;

#[derive(Debug, Error)]
pub enum ContextError {
    #[error("Section not found: {0}")]
    SectionNotFound(String),
    #[error("Permission denied: {role} cannot write to section owned by {owner}")]
    PermissionDenied { role: String, owner: String },
    #[error("Lock acquisition failed: {0}")]
    LockFailed(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Parse error: {0}")]
    Parse(String),
}
