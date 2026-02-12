use forge_core::message::{ReviewFinding, Severity};
use forge_llm::client::{ChatMessage, GatewayClient};
use forge_llm::router::ModelRouter;
use forge_core::task::Complexity;
use crate::error::ReviewError;
use futures::future::join_all;
use tracing::info;

pub struct LlmReviewer {
    client: GatewayClient,
    router: ModelRouter,
}

#[derive(Debug, Clone)]
pub struct ReviewPerspective {
    pub name: String,
    pub complexity: Complexity,
    pub system_prompt: String,
}

impl LlmReviewer {
    pub fn new(client: GatewayClient, router: ModelRouter) -> Self {
        Self { client, router }
    }

    pub fn default_perspectives() -> Vec<ReviewPerspective> {
        vec![
            ReviewPerspective {
                name: "security".to_string(),
                complexity: Complexity::High,
                system_prompt: "You are a security code reviewer. Analyze the code for OWASP Top 10 vulnerabilities, injection risks, authentication issues, and data exposure. Report findings as JSON array with fields: severity (critical/warning/info), category, message, line (optional), suggestion (optional).".to_string(),
            },
            ReviewPerspective {
                name: "performance".to_string(),
                complexity: Complexity::Medium,
                system_prompt: "You are a performance code reviewer. Analyze for algorithmic complexity issues, unnecessary allocations, blocking operations in async code, and memory leaks. Report findings as JSON array with fields: severity (critical/warning/info), category, message, line (optional), suggestion (optional).".to_string(),
            },
            ReviewPerspective {
                name: "architecture".to_string(),
                complexity: Complexity::Medium,
                system_prompt: "You are an architecture code reviewer. Analyze for design pattern violations, tight coupling, poor separation of concerns, and maintainability issues. Report findings as JSON array with fields: severity (critical/warning/info), category, message, line (optional), suggestion (optional).".to_string(),
            },
            ReviewPerspective {
                name: "correctness".to_string(),
                complexity: Complexity::Medium,
                system_prompt: "You are a correctness code reviewer. Analyze for logic errors, off-by-one errors, boundary conditions, null/None handling, and race conditions. Report findings as JSON array with fields: severity (critical/warning/info), category, message, line (optional), suggestion (optional).".to_string(),
            },
        ]
    }

    pub async fn review(
        &self,
        code: &str,
        language: &str,
        file_path: &str,
        ast_hints: &[ReviewFinding],
        perspectives: &[ReviewPerspective],
    ) -> Result<Vec<ReviewFinding>, ReviewError> {
        let hints_text = if ast_hints.is_empty() {
            String::new()
        } else {
            let hints: Vec<String> = ast_hints.iter()
                .map(|f| format!("- [{}] {}: {} (line {:?})", format!("{:?}", f.severity), f.category, f.message, f.line))
                .collect();
            format!("\n\nAST analysis already found these issues (do NOT repeat them):\n{}", hints.join("\n"))
        };

        let futures: Vec<_> = perspectives.iter().map(|perspective| {
            let code = code.to_string();
            let language = language.to_string();
            let file_path = file_path.to_string();
            let hints_text = hints_text.clone();
            let model = self.router.resolve(perspective.complexity).to_string();
            let system = perspective.system_prompt.clone();
            let name = perspective.name.clone();

            async move {
                info!(perspective = %name, model = %model, "Starting LLM review");
                let messages = vec![
                    ChatMessage { role: "system".to_string(), content: Some(system), tool_calls: None, tool_call_id: None },
                    ChatMessage {
                        role: "user".to_string(),
                        content: Some(format!(
                            "Review this {} code from file `{}`:\n\n```{}\n{}\n```{}",
                            language, file_path, language, code, hints_text
                        )),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];

                // Note: self can't be moved into async block easily, so we pass what we need
                (name, model, messages)
            }
        }).collect();

        let prepared: Vec<_> = join_all(futures).await;

        let mut all_findings = Vec::new();
        for (name, model, messages) in prepared {
            match self.client.chat(&model, messages, Some(0.2)).await {
                Ok(response) => {
                    let findings = parse_llm_findings(&response, &name);
                    all_findings.extend(findings);
                }
                Err(e) => {
                    tracing::warn!(perspective = %name, error = %e, "LLM review failed");
                    all_findings.push(ReviewFinding {
                        severity: Severity::Info,
                        category: name,
                        message: format!("LLM review failed: {e}"),
                        line: None,
                        suggestion: None,
                    });
                }
            }
        }

        Ok(all_findings)
    }
}

fn parse_llm_findings(response: &str, perspective: &str) -> Vec<ReviewFinding> {
    // Try to extract JSON array from response
    let json_str = if let Some(start) = response.find('[') {
        if let Some(end) = response.rfind(']') {
            &response[start..=end]
        } else {
            return vec![ReviewFinding {
                severity: Severity::Info,
                category: perspective.to_string(),
                message: response.to_string(),
                line: None,
                suggestion: None,
            }];
        }
    } else {
        return vec![ReviewFinding {
            severity: Severity::Info,
            category: perspective.to_string(),
            message: response.to_string(),
            line: None,
            suggestion: None,
        }];
    };

    #[derive(serde::Deserialize)]
    struct RawFinding {
        severity: Option<String>,
        category: Option<String>,
        message: Option<String>,
        line: Option<usize>,
        suggestion: Option<String>,
    }

    match serde_json::from_str::<Vec<RawFinding>>(json_str) {
        Ok(raw) => raw.into_iter().map(|r| {
            let severity = match r.severity.as_deref() {
                Some("critical") => Severity::Critical,
                Some("warning") => Severity::Warning,
                Some("style") => Severity::Style,
                _ => Severity::Info,
            };
            ReviewFinding {
                severity,
                category: r.category.unwrap_or_else(|| perspective.to_string()),
                message: r.message.unwrap_or_default(),
                line: r.line,
                suggestion: r.suggestion,
            }
        }).collect(),
        Err(_) => vec![ReviewFinding {
            severity: Severity::Info,
            category: perspective.to_string(),
            message: response.to_string(),
            line: None,
            suggestion: None,
        }],
    }
}
