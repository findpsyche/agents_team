use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::error::ToolError;
use std::collections::HashMap;
use serde_json::Value;

#[async_trait]
pub trait Tool: Send + Sync + 'static {
    fn definition(&self) -> ToolDef;
    async fn execute(&self, args: Value) -> Result<String, ToolError>;
}

pub struct ToolRegistry {
    tools: HashMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { tools: HashMap::new() }
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        let name = tool.definition().name.clone();
        self.tools.insert(name, tool);
    }

    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools.get(name).map(|t| t.as_ref())
    }

    pub fn definitions(&self) -> Vec<ToolDef> {
        self.tools.values().map(|t| t.definition()).collect()
    }

    pub async fn execute(&self, name: &str, args: Value) -> Result<String, ToolError> {
        let tool = self.tools.get(name)
            .ok_or_else(|| ToolError::NotFound(name.to_string()))?;
        tool.execute(args).await
    }

    pub fn register_defaults(&mut self, working_dir: String, bash_timeout_ms: u64) {
        use crate::builtins::*;
        self.register(Box::new(file_read::FileReadTool::new(working_dir.clone())));
        self.register(Box::new(file_write::FileWriteTool::new(working_dir.clone())));
        self.register(Box::new(file_search::FileSearchTool::new(working_dir.clone())));
        self.register(Box::new(grep::GrepTool::new(working_dir.clone())));
        self.register(Box::new(bash::BashTool::new(working_dir.clone(), bash_timeout_ms)));
        self.register(Box::new(list_dir::ListDirTool::new(working_dir)));
    }
}
