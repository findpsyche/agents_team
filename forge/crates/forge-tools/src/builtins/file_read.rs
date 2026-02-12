use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::registry::Tool;
use crate::error::ToolError;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct FileReadTool {
    working_dir: String,
}

impl FileReadTool {
    pub fn new(working_dir: String) -> Self {
        Self { working_dir }
    }

    fn resolve_path(&self, path: &str) -> PathBuf {
        let p = PathBuf::from(path);
        if p.is_absolute() { p } else { PathBuf::from(&self.working_dir).join(p) }
    }
}

#[async_trait]
impl Tool for FileReadTool {
    fn definition(&self) -> ToolDef {
        ToolDef {
            name: "file_read".to_string(),
            description: "Read a file's contents. Supports optional offset and limit (line numbers).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path to read" },
                    "offset": { "type": "integer", "description": "Starting line number (0-based)" },
                    "limit": { "type": "integer", "description": "Maximum number of lines to read" }
                },
                "required": ["path"]
            }),
        }
    }

    async fn execute(&self, args: Value) -> Result<String, ToolError> {
        let path = args.get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArgs("missing 'path'".into()))?;
        let resolved = self.resolve_path(path);
        let content = tokio::fs::read_to_string(&resolved).await
            .map_err(|e| ToolError::Execution(format!("Failed to read {}: {}", resolved.display(), e)))?;

        let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let limit = args.get("limit").and_then(|v| v.as_u64());

        let lines: Vec<&str> = content.lines().collect();
        let start = offset.min(lines.len());
        let end = if let Some(lim) = limit {
            (start + lim as usize).min(lines.len())
        } else {
            lines.len()
        };

        let result: Vec<String> = lines[start..end]
            .iter()
            .enumerate()
            .map(|(i, line)| format!("{:>4}  {}", start + i + 1, line))
            .collect();

        Ok(result.join("\n"))
    }
}
