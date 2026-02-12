use forge_core::task::{Task, TaskGraph, Complexity};
use forge_core::message::{Envelope, AgentRole, MessageTarget, MessageKind, Severity, ReviewFinding};
use forge_core::config::ForgeConfig;
use forge_context::parser::{parse_sections, render_sections};

#[test]
fn test_task_graph_dag() {
    let mut graph = TaskGraph::new();

    let t1 = Task::new("Setup project", "Init workspace", Complexity::Low);
    let mut t2 = Task::new("Implement core", "Core logic", Complexity::Medium);
    let mut t3 = Task::new("Write tests", "Unit tests", Complexity::Low);

    t2.depends_on.push(t1.id);
    let t1_id = t1.id;
    let t2_id = t2.id;

    t3.depends_on.push(t2.id);

    graph.add_task(t1);
    graph.add_task(t2);
    graph.add_task(t3);

    // Only t1 should be ready
    let ready = graph.ready_tasks();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].title, "Setup project");

    // Complete t1 → t2 becomes ready
    graph.mark_completed(&t1_id, "done".into());
    let ready = graph.ready_tasks();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].title, "Implement core");

    // Complete t2 → t3 becomes ready
    graph.mark_completed(&t2_id, "done".into());
    let ready = graph.ready_tasks();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].title, "Write tests");

    assert!(!graph.all_completed());
}

#[test]
fn test_task_graph_cycle_detection() {
    let mut graph = TaskGraph::new();
    let mut t1 = Task::new("A", "", Complexity::Low);
    let mut t2 = Task::new("B", "", Complexity::Low);

    t1.depends_on.push(t2.id);
    t2.depends_on.push(t1.id);

    graph.add_task(t1);
    graph.add_task(t2);

    assert!(graph.validate().is_err());
}

#[test]
fn test_task_graph_all_completed() {
    let mut graph = TaskGraph::new();
    let t1 = Task::new("A", "", Complexity::Low);
    let t2 = Task::new("B", "", Complexity::Low);
    let id1 = t1.id;
    let id2 = t2.id;

    graph.add_task(t1);
    graph.add_task(t2);

    assert!(!graph.all_completed());
    graph.mark_completed(&id1, "ok".into());
    assert!(!graph.all_completed());
    graph.mark_completed(&id2, "ok".into());
    assert!(graph.all_completed());
}

#[test]
fn test_envelope_creation() {
    let env = Envelope::new(
        AgentRole::Brainstorm,
        MessageTarget::Agent(AgentRole::Planner),
        MessageKind::BrainstormResult { ideas: "test ideas".into() },
    );

    assert_eq!(env.from, AgentRole::Brainstorm);
    assert!(env.correlation_id.is_none());

    let correlated = env.with_correlation(uuid::Uuid::new_v4());
    assert!(correlated.correlation_id.is_some());
}

#[test]
fn test_context_md_parse_roundtrip() {
    let input = r#"## [brainstorm] Brainstorm Results
<!-- forge:owner=brainstorm -->
<!-- forge:readers=planner,reviewer -->
Some brainstorm content here.

## [plan] Architecture Plan
<!-- forge:owner=planner -->
<!-- forge:readers=reviewer,executor -->
The plan goes here.
"#;

    let sections = parse_sections(input).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].id, "brainstorm");
    assert_eq!(sections[0].owner, "brainstorm");
    assert_eq!(sections[0].readers, vec!["planner", "reviewer"]);
    assert!(sections[0].content.contains("brainstorm content"));

    assert_eq!(sections[1].id, "plan");
    assert_eq!(sections[1].owner, "planner");

    // Roundtrip
    let rendered = render_sections(&sections);
    let reparsed = parse_sections(&rendered).unwrap();
    assert_eq!(reparsed.len(), 2);
    assert_eq!(reparsed[0].id, "brainstorm");
    assert_eq!(reparsed[1].id, "plan");
}

#[test]
fn test_config_from_toml() {
    let toml_str = r#"
[gateway]
base_url = "http://localhost:3000/v1"
api_key = "sk-test"

[models]
low = "gpt-4o-mini"
medium = "gpt-4o"
high = "claude-opus-4-20250514"

[dispatch]
max_concurrent_agents = 5
max_retries = 3
task_timeout_secs = 300

[context]
doc_path = ".forge/context.md"
debounce_ms = 500

[review]
perspectives = ["security", "performance"]
security_model = "high"
default_model = "medium"
"#;

    let config: ForgeConfig = toml::from_str(toml_str).unwrap();
    assert_eq!(config.gateway.base_url, "http://localhost:3000/v1");
    assert_eq!(config.models.low, "gpt-4o-mini");
    assert_eq!(config.dispatch.max_concurrent_agents, 5);
    assert_eq!(config.context.doc_path, ".forge/context.md");
    assert_eq!(config.review.perspectives.len(), 2);

    assert_eq!(
        config.model_for_complexity(Complexity::Low),
        "gpt-4o-mini"
    );
    assert_eq!(
        config.model_for_complexity(Complexity::High),
        "claude-opus-4-20250514"
    );
}

#[test]
fn test_review_finding_serialization() {
    let finding = ReviewFinding {
        severity: Severity::Warning,
        category: "complexity".into(),
        message: "Deep nesting".into(),
        line: Some(42),
        suggestion: Some("Extract function".into()),
    };

    let json = serde_json::to_string(&finding).unwrap();
    let deserialized: ReviewFinding = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.severity, Severity::Warning);
    assert_eq!(deserialized.line, Some(42));
}

#[test]
fn test_model_router() {
    use forge_llm::router::ModelRouter;

    let config: ForgeConfig = toml::from_str(r#"
[gateway]
base_url = "http://localhost:3000/v1"
api_key = "sk-test"
[models]
low = "mini"
medium = "standard"
high = "opus"
[dispatch]
max_concurrent_agents = 3
max_retries = 2
task_timeout_secs = 60
[context]
doc_path = ".forge/ctx.md"
debounce_ms = 500
[review]
perspectives = ["security"]
security_model = "high"
default_model = "medium"
"#).unwrap();

    let router = ModelRouter::from_config(&config);
    assert_eq!(router.resolve(Complexity::Low), "mini");
    assert_eq!(router.resolve(Complexity::Medium), "standard");
    assert_eq!(router.resolve(Complexity::High), "opus");
}
