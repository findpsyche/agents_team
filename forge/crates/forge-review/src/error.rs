use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReviewError {
    #[error("Parse error for {language}: {message}")]
    Parse { language: String, message: String },
    #[error("Unsupported language: {0}")]
    UnsupportedLanguage(String),
    #[error("LLM review failed: {0}")]
    LlmFailed(String),
    #[error("{0}")]
    Other(String),
}
