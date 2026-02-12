use thiserror::Error;

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Gateway returned error: {status} — {body}")]
    GatewayResponse { status: u16, body: String },
    #[error("SSE parse error: {0}")]
    SseParse(String),
    #[error("Timeout after {0} seconds")]
    Timeout(u64),
    #[error("All retries exhausted")]
    RetriesExhausted,
    #[error("{0}")]
    Other(String),
}
