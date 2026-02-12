use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UserEvent {
    Message(String),
    Interrupt,
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SystemEvent {
    AgentOutput { role: String, content: String },
    ToolExecution { tool: String, summary: String },
    AskUser { question: String, context: String },
    Progress { phase: String, detail: String },
    FinalReport(String),
    Error(String),
}
