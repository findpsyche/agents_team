use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::registry::Tool;
use crate::error::ToolError;
use serde_json::{json, Value};

pub struct FileSearchTool {
    working_dir: String,
}

impl FileSearchTool {
    pub fn new(working_dir: String) -> Self {
        Self { working_dir }
    }
}

#[async_trait]
impl Tool for FileSearchTool {
    fn definition(&self) -> ToolDef {
        ToolDef {
            name: "file_search".to_string(),
            description: "Search for files matching a glob pattern.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Glob pattern (e.g. '**/*.rs')" }
                },
                "required": ["pattern"]
            }),
        }
    }

    async fn execute(&self, args: Value) -> Result<String, ToolError> {
        let pattern = args.get("pattern")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArgs("missing 'pattern'".into()))?;

        let full_pattern = if pattern.starts_with('/') || pattern.contains(':') {
            pattern.to_string()
        } else {
            format!("{}/{}", self.working_dir, pattern)
        };

        let paths: Vec<String> = glob::glob(&full_pattern)
            .map_err(|e| ToolError::Execution(format!("Invalid glob: {}", e)))?
            .filter_map(|entry| entry.ok())
            .map(|p| p.display().to_string())
            .collect();

        if paths.is_empty() {
            Ok("No files found matching pattern.".to_string())
        } else {
            Ok(paths.join("\n"))
        }
    }
}
