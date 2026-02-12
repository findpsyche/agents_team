use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentRole {
    Brainstorm,
    Planner,
    Searcher,
    Reviewer,
    Executor,
    CodeReviewer,
    Reporter,
    Orchestrator,
}

impl std::fmt::Display for AgentRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Brainstorm => write!(f, "brainstorm"),
            Self::Planner => write!(f, "planner"),
            Self::Searcher => write!(f, "searcher"),
            Self::Reviewer => write!(f, "reviewer"),
            Self::Executor => write!(f, "executor"),
            Self::CodeReviewer => write!(f, "code_reviewer"),
            Self::Reporter => write!(f, "reporter"),
            Self::Orchestrator => write!(f, "orchestrator"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageTarget {
    Agent(AgentRole),
    Broadcast,
    Supervisor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageKind {
    UserIntent { input: String },
    BrainstormResult { ideas: String },
    Plan { architecture: String, tasks_json: String },
    SearchValidation { findings: String, approved: bool },
    ReviewFeedback { feedback: String, approved: bool, round: u32 },
    TaskAssignment { task_id: Uuid, prompt: String },
    TaskComplete { task_id: Uuid, output: String },
    TaskFailed { task_id: Uuid, error: String },
    ReviewRequest { code: String, language: String, file_path: String },
    ReviewReport { findings: Vec<ReviewFinding> },
    SectionUpdated { section_id: String },
    FinalReport { summary: String },
    AskUser { question: String, context: String },
    UserResponse { answer: String },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewFinding {
    pub severity: Severity,
    pub category: String,
    pub message: String,
    pub line: Option<usize>,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    Critical,
    Warning,
    Info,
    Style,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub id: Uuid,
    pub from: AgentRole,
    pub to: MessageTarget,
    pub kind: MessageKind,
    pub correlation_id: Option<Uuid>,
    pub timestamp: DateTime<Utc>,
}

impl Envelope {
    pub fn new(from: AgentRole, to: MessageTarget, kind: MessageKind) -> Self {
        Self {
            id: Uuid::new_v4(),
            from,
            to,
            kind,
            correlation_id: None,
            timestamp: Utc::now(),
        }
    }

    pub fn with_correlation(mut self, id: Uuid) -> Self {
        self.correlation_id = Some(id);
        self
    }
}
