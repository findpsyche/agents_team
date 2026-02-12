use async_trait::async_trait;
use forge_core::tool::ToolDef;
use crate::registry::Tool;
use crate::error::ToolError;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct GrepTool {
    working_dir: String,
}

impl GrepTool {
    pub fn new(working_dir: String) -> Self {
        Self { working_dir }
    }
}

#[async_trait]
impl Tool for GrepTool {
    fn definition(&self) -> ToolDef {
        ToolDef {
            name: "grep".to_string(),
            description: "Search file contents for a regex pattern. Returns matching lines with file paths and line numbers.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Regex pattern to search for" },
                    "path": { "type": "string", "description": "File or directory to search in (default: working dir)" },
                    "include": { "type": "string", "description": "Glob to filter files (e.g. '*.rs')" }
                },
                "required": ["pattern"]
            }),
        }
    }

    async fn execute(&self, args: Value) -> Result<String, ToolError> {
        let pattern = args.get("pattern")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::InvalidArgs("missing 'pattern'".into()))?;
        let search_path = args.get("path")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.working_dir);
        let include = args.get("include").and_then(|v| v.as_str());

        let resolved = {
            let p = PathBuf::from(search_path);
            if p.is_absolute() { p } else { PathBuf::from(&self.working_dir).join(p) }
        };

        let mut cmd = tokio::process::Command::new("grep");
        cmd.arg("-rn").arg("--color=never");
        if let Some(inc) = include {
            cmd.arg("--include").arg(inc);
        }
        cmd.arg(pattern).arg(resolved.to_str().unwrap_or("."));

        let output = cmd.output().await
            .map_err(|e| ToolError::Execution(format!("grep failed: {}", e)))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.is_empty() {
            Ok("No matches found.".to_string())
        } else {
            // Limit output
            let lines: Vec<&str> = stdout.lines().take(100).collect();
            let mut result = lines.join("\n");
            if stdout.lines().count() > 100 {
                result.push_str("\n... (truncated, more than 100 matches)");
            }
            Ok(result)
        }
    }
}
