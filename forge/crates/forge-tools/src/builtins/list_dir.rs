use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::registry::Tool;
use crate::error::ToolError;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct ListDirTool {
    working_dir: String,
}

impl ListDirTool {
    pub fn new(working_dir: String) -> Self {
        Self { working_dir }
    }
}

#[async_trait]
impl Tool for ListDirTool {
    fn definition(&self) -> ToolDef {
        ToolDef {
            name: "list_dir".to_string(),
            description: "List directory contents with file types and sizes.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path (default: working dir)" }
                }
            }),
        }
    }

    async fn execute(&self, args: Value) -> Result<String, ToolError> {
        let path = args.get("path")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.working_dir);

        let resolved = {
            let p = PathBuf::from(path);
            if p.is_absolute() { p } else { PathBuf::from(&self.working_dir).join(p) }
        };

        let mut entries = tokio::fs::read_dir(&resolved).await
            .map_err(|e| ToolError::Execution(format!("Failed to read dir {}: {}", resolved.display(), e)))?;

        let mut results = Vec::new();
        while let Some(entry) = entries.next_entry().await
            .map_err(|e| ToolError::Execution(format!("Failed to read entry: {}", e)))? {
            let meta = entry.metadata().await.ok();
            let file_type = if meta.as_ref().map_or(false, |m| m.is_dir()) {
                "dir "
            } else {
                "file"
            };
            let size = meta.as_ref().map_or(0, |m| m.len());
            let name = entry.file_name().to_string_lossy().to_string();
            results.push(format!("{} {:>8}  {}", file_type, size, name));
        }

        results.sort();
        if results.is_empty() {
            Ok("(empty directory)".to_string())
        } else {
            Ok(results.join("\n"))
        }
    }
}
