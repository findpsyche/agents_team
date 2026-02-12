use async_trait::async_trait;
use forge_core::agent::{Agent, AgentContext};
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_llm::client::GatewayClient;
use forge_llm::router::ModelRouter;
use forge_context::store::ContextStore;
use forge_review::analyzer;
use forge_review::parser::{self, Language};
use forge_review::reviewer::LlmReviewer;
use std::sync::Arc;
use tracing::info;

pub struct CodeReviewAgent {
    llm_reviewer: Option<LlmReviewer>,
    context: Option<Arc<ContextStore>>,
}

impl CodeReviewAgent {
    pub fn new() -> Self {
        Self { llm_reviewer: None, context: None }
    }

    pub fn with_deps(client: GatewayClient, router: ModelRouter, context: Arc<ContextStore>) -> Self {
        Self {
            llm_reviewer: Some(LlmReviewer::new(client, router)),
            context: Some(context),
        }
    }
}

#[async_trait]
impl Agent for CodeReviewAgent {
    fn role(&self) -> AgentRole { AgentRole::CodeReviewer }

    async fn init(&mut self, _ctx: AgentContext) -> Result<(), ForgeError> { Ok(()) }

    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError> {
        match msg.kind {
            MessageKind::ReviewRequest { code, language, file_path } => {
                info!(%file_path, "Starting code review");

                let mut all_findings = Vec::new();

                // Layer 1: AST analysis
                let ext = file_path.rsplit('.').next().unwrap_or("rs");
                if let Ok(lang) = Language::from_extension(ext) {
                    if let Ok(parsed) = parser::parse_file(&code, lang) {
                        let ast_findings = analyzer::analyze(&parsed);
                        all_findings.extend(ast_findings.clone());

                        // Layer 2: LLM multi-perspective review
                        if let Some(reviewer) = &self.llm_reviewer {
                            let perspectives = LlmReviewer::default_perspectives();
                            match reviewer.review(&code, &language, &file_path, &ast_findings, &perspectives).await {
                                Ok(llm_findings) => all_findings.extend(llm_findings),
                                Err(e) => tracing::warn!(error = %e, "LLM review failed"),
                            }
                        }
                    }
                }

                if let Some(ctx) = &self.context {
                    let summary = all_findings.iter()
                        .map(|f| format!("- [{:?}] {}: {}", f.severity, f.category, f.message))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let _ = ctx.write_section("code_review", "code_reviewer", summary).await;
                }

                info!(findings = all_findings.len(), "Code review complete");

                let reply = Envelope::new(
                    AgentRole::CodeReviewer,
                    MessageTarget::Supervisor,
                    MessageKind::ReviewReport { findings: all_findings },
                ).with_correlation(msg.id);
                Ok(vec![reply])
            }
            MessageKind::Shutdown => Ok(vec![]),
            _ => Ok(vec![]),
        }
    }

    async fn shutdown(&mut self) -> Result<(), ForgeError> { Ok(()) }
}
