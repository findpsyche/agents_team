use std::sync::Arc;
use forge_core::agent::Agent;
use forge_core::config::ForgeConfig;
use forge_core::error::ForgeError;
use forge_core::message::{AgentRole, Envelope, MessageKind, MessageTarget};
use forge_core::task::TaskGraph;
use forge_llm::client::{ChatMessage, GatewayClient};
use forge_llm::pool::GatewayPool;
use forge_llm::router::ModelRouter;
use forge_context::store::ContextStore;
use forge_tools::registry::ToolRegistry;
use forge_agents::brainstorm::BrainstormAgent;
use forge_agents::planner::PlannerAgent;
use forge_agents::searcher::SearcherAgent;
use forge_agents::reviewer::ReviewerAgent;
use forge_agents::executor::ExecutorAgent;
use forge_agents::code_reviewer::CodeReviewAgent;
use forge_agents::reporter::ReporterAgent;
use forge_dispatch::pool::AgentPool;
use forge_dispatch::dispatcher::TaskDispatcher;
use forge_dispatch::supervisor::Supervisor;
use tracing::info;

pub async fn run(config: ForgeConfig, input: &str) -> Result<String, ForgeError> {
    // Initialize shared resources
    let _client = GatewayClient::from_config(&config)
        .map_err(|e| ForgeError::Gateway(e.to_string()))?;
    let _router = ModelRouter::from_config(&config);
    let context = Arc::new(
        ContextStore::open(&config.context.doc_path).await
            .map_err(|e| ForgeError::Context(e.to_string()))?
    );

    let gateway_pool = Arc::new(
        GatewayPool::from_config(&config)
            .map_err(|e| ForgeError::Gateway(e.to_string()))?
    );

    let mut tool_registry = ToolRegistry::new();
    tool_registry.register_defaults(
        config.tools.working_dir.clone(),
        config.tools.bash_timeout_ms,
    );
    let tools = Arc::new(tool_registry);

    // Initialize context sections
    init_context_sections(&context).await?;

    info!("Phase 1: Brainstorming");

    // --- Phase 1: Brainstorm ---
    let mut brainstorm = BrainstormAgent::with_deps(
        gateway_pool.clone(),
        context.clone(),
        config.models.medium.clone(),
    );
    let user_msg = Envelope::new(
        AgentRole::Orchestrator,
        MessageTarget::Agent(AgentRole::Brainstorm),
        MessageKind::UserIntent { input: input.to_string() },
    );
    let brainstorm_replies = brainstorm.handle(user_msg).await?;

    // --- Phase 2: Planning ---
    info!("Phase 2: Planning");
    let mut planner = PlannerAgent::with_deps(
        gateway_pool.clone(),
        context.clone(),
        config.models.high.clone(),
    );
    let mut plan_replies = Vec::new();
    for reply in brainstorm_replies {
        let replies = planner.handle(reply).await?;
        plan_replies.extend(replies);
    }

    // --- Phase 3: Search Validation ---
    info!("Phase 3: Search Validation");
    let mut searcher = SearcherAgent::with_deps(
        gateway_pool.clone(),
        context.clone(),
        config.models.medium.clone(),
    );
    let mut search_replies = Vec::new();
    for reply in plan_replies {
        let replies = searcher.handle(reply).await?;
        search_replies.extend(replies);
    }

    // --- Phase 4: Review Loop ---
    info!("Phase 4: Review");
    let mut reviewer = ReviewerAgent::with_deps(
        gateway_pool.clone(),
        context.clone(),
        config.models.high.clone(),
    );
    for reply in search_replies {
        let _ = reviewer.handle(reply).await?;
    }

    // --- Phase 5: Task Dispatch + Execution ---
    info!("Phase 5: Task Dispatch & Execution");

    // Parse tasks from context
    let tasks_json = context.read_section("tasks", "orchestrator").await
        .unwrap_or_else(|_| "[]".to_string());
    let task_graph = parse_task_graph(&tasks_json);

    if task_graph.all_completed() || task_graph.ready_tasks().is_empty() {
        info!("No tasks to execute — generating report directly");
    }

    // Set up agent pool for parallel execution
    let mut pool = AgentPool::new(256);

    // Spawn executor agents
    let max_executors = config.dispatch.max_concurrent_agents;
    for i in 0..max_executors {
        let executor = ExecutorAgent::with_deps(
            i,
            gateway_pool.clone(),
            context.clone(),
            config.models.medium.clone(),
            tools.clone(),
        );
        pool.spawn(Box::new(executor));
    }

    // Spawn reporter
    let reporter = ReporterAgent::with_deps(
        gateway_pool.clone(),
        context.clone(),
        config.models.medium.clone(),
    );
    pool.spawn(Box::new(reporter));

    // Spawn code reviewer
    let code_reviewer = CodeReviewAgent::with_deps(
        GatewayClient::from_config(&config).map_err(|e| ForgeError::Gateway(e.to_string()))?,
        ModelRouter::from_config(&config),
        context.clone(),
    );
    pool.spawn(Box::new(code_reviewer));

    let result_rx = pool.take_result_rx()
        .ok_or_else(|| ForgeError::Task("Failed to get result channel".into()))?;

    let pool = Arc::new(pool);
    let dispatcher = Arc::new(TaskDispatcher::new(
        task_graph,
        pool.clone(),
        max_executors,
        config.dispatch.max_retries,
    ));

    let supervisor = Supervisor::new(dispatcher, pool);
    let report = supervisor.run(result_rx).await
        .map_err(|e| ForgeError::Task(e.to_string()))?;

    Ok(report)
}

async fn init_context_sections(context: &ContextStore) -> Result<(), ForgeError> {
    let sections = vec![
        ("meta", "Metadata", "orchestrator", vec!["all".to_string()]),
        ("brainstorm", "Brainstorm", "brainstorm", vec!["planner".into(), "reviewer".into()]),
        ("plan", "Architecture Plan", "planner", vec!["reviewer".into(), "executor".into(), "code_reviewer".into()]),
        ("tasks", "Task List", "planner", vec!["dispatcher".into(), "executor".into(), "reporter".into()]),
        ("search", "Search Validation", "searcher", vec!["reviewer".into(), "planner".into()]),
        ("review", "Review Feedback", "reviewer", vec!["planner".into(), "executor".into()]),
        ("code_review", "Code Review", "code_reviewer", vec!["executor".into(), "reporter".into()]),
        ("report", "Final Report", "reporter", vec!["all".into()]),
    ];

    for (id, title, owner, readers) in sections {
        context.init_section(id, title, owner, readers).await
            .map_err(|e| ForgeError::Context(e.to_string()))?;
    }
    Ok(())
}

fn parse_task_graph(json: &str) -> TaskGraph {
    use forge_core::task::{Task, Complexity};

    #[derive(serde::Deserialize)]
    struct RawTask {
        title: String,
        description: Option<String>,
        complexity: Option<String>,
        depends_on: Option<Vec<usize>>,
        context_sections: Option<Vec<String>>,
        output_section: Option<String>,
    }

    let mut graph = TaskGraph::new();

    let raw_tasks: Vec<RawTask> = match serde_json::from_str(json) {
        Ok(tasks) => tasks,
        Err(_) => return graph,
    };

    // First pass: create tasks and collect IDs
    let mut task_ids = Vec::new();
    let mut tasks: Vec<Task> = raw_tasks.iter().map(|raw| {
        let complexity = match raw.complexity.as_deref() {
            Some("low") => Complexity::Low,
            Some("high") => Complexity::High,
            _ => Complexity::Medium,
        };
        let mut task = Task::new(
            &raw.title,
            raw.description.as_deref().unwrap_or(""),
            complexity,
        );
        task.context_sections = raw.context_sections.clone().unwrap_or_default();
        task.output_section = raw.output_section.clone().unwrap_or_default();
        task_ids.push(task.id);
        task
    }).collect();

    // Second pass: resolve dependencies by index
    for (i, raw) in raw_tasks.iter().enumerate() {
        if let Some(deps) = &raw.depends_on {
            for &dep_idx in deps {
                if dep_idx < task_ids.len() {
                    tasks[i].depends_on.push(task_ids[dep_idx]);
                }
            }
        }
    }

    for task in tasks {
        graph.add_task(task);
    }

    graph
}

#[allow(dead_code)]
pub struct Session {
    config: ForgeConfig,
    gateway_pool: Arc<GatewayPool>,
    context: Arc<ContextStore>,
    tools: Arc<ToolRegistry>,
    conversation: Vec<ChatMessage>,
}

impl Session {
    pub async fn new(config: ForgeConfig) -> Result<Self, ForgeError> {
        let gateway_pool = Arc::new(
            GatewayPool::from_config(&config)
                .map_err(|e| ForgeError::Gateway(e.to_string()))?
        );
        let context = Arc::new(
            ContextStore::open(&config.context.doc_path).await
                .map_err(|e| ForgeError::Context(e.to_string()))?
        );
        init_context_sections(&context).await?;

        let mut registry = ToolRegistry::new();
        registry.register_defaults(
            config.tools.working_dir.clone(),
            config.tools.bash_timeout_ms,
        );
        let tools = Arc::new(registry);

        Ok(Self {
            config,
            gateway_pool,
            context,
            tools,
            conversation: Vec::new(),
        })
    }

    pub async fn handle_input(&mut self, input: &str) -> Result<String, ForgeError> {
        // For now, delegate to the existing run() function
        // Phase 4 will replace this with dynamic orchestration
        run(self.config.clone(), input).await
    }
}
