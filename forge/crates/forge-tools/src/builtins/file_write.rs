use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::registry::Tool;
use crate::error::ToolError;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct FileWriteTool {
    working_dir: String,
}

impl FileWriteTool {
    pub fn new(working_dir: String) -> Self {
        Self { working_dir }
    }

    fn resolve_path(&self, path: &str) -> PathBuf {
        let p = PathBuf::from(path);
        if p.is_absolute() { p } else { PathBuf::from(&self.working_dir).join(p) }
    }
}

#[async_trait]
impl Tool for FileWriteTool {
    fn definition(&self) -> ToolDef {
        ToolDef {
            name: "file_write".to_string(),
            description: "Write content to a file. Creates parent directories if needed.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path to write" },
                    "content": { "type": "string", "description": "Content to write" }
                },
                "required": ["path", "content"]
            }),
        }
    }

    async fn execute(&self, args: Value) -> Result<String, ToolError> {
        let path = args.get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArgs("missing 'path'".into()))?;
        let content = args.get("content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArgs("missing 'content'".into()))?;

        let resolved = self.resolve_path(path);
        if let Some(parent) = resolved.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| ToolError::Execution(format!("Failed to create dirs: {}", e)))?;
        }
        tokio::fs::write(&resolved, content).await
            .map_err(|e| ToolError::Execution(format!("Failed to write {}: {}", resolved.display(), e)))?;

        Ok(format!("Written {} bytes to {}", content.len(), resolved.display()))
    }
}
