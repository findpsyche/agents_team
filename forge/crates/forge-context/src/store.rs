use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;
use crate::error::ContextError;
use crate::parser::{self, Section};

pub struct ContextStore {
    path: PathBuf,
    sections: Arc<RwLock<Vec<Section>>>,
}

impl ContextStore {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, ContextError> {
        let path = path.as_ref().to_path_buf();
        let sections = if path.exists() {
            let content = tokio::fs::read_to_string(&path).await?;
            parser::parse_sections(&content)?
        } else {
            // Create parent dirs and empty file
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, "").await?;
            Vec::new()
        };

        Ok(Self {
            path,
            sections: Arc::new(RwLock::new(sections)),
        })
    }

    pub async fn read_section(&self, section_id: &str, reader_role: &str) -> Result<String, ContextError> {
        let sections = self.sections.read().await;
        let section = sections.iter()
            .find(|s| s.id == section_id)
            .ok_or_else(|| ContextError::SectionNotFound(section_id.to_string()))?;

        // Check read permission: owner or listed reader or "all"
        if section.owner != reader_role
            && !section.readers.contains(&reader_role.to_string())
            && !section.readers.contains(&"all".to_string())
        {
            return Err(ContextError::PermissionDenied {
                role: reader_role.to_string(),
                owner: section.owner.clone(),
            });
        }

        Ok(section.content.clone())
    }

    pub async fn write_section(&self, section_id: &str, writer_role: &str, content: String) -> Result<(), ContextError> {
        let mut sections = self.sections.write().await;

        if let Some(section) = sections.iter_mut().find(|s| s.id == section_id) {
            if section.owner != writer_role {
                return Err(ContextError::PermissionDenied {
                    role: writer_role.to_string(),
                    owner: section.owner.clone(),
                });
            }
            section.content = content;
        } else {
            // Create new section
            sections.push(Section {
                id: section_id.to_string(),
                title: section_id.to_string(),
                owner: writer_role.to_string(),
                readers: vec!["all".to_string()],
                content,
            });
        }

        // Flush to disk
        let rendered = parser::render_sections(&sections);
        tokio::fs::write(&self.path, rendered).await?;
        info!(section_id, writer_role, "Section updated");
        Ok(())
    }

    pub async fn read_sections_for_role(&self, role: &str) -> Vec<(String, String)> {
        let sections = self.sections.read().await;
        sections.iter()
            .filter(|s| {
                s.owner == role
                    || s.readers.contains(&role.to_string())
                    || s.readers.contains(&"all".to_string())
            })
            .map(|s| (s.id.clone(), s.content.clone()))
            .collect()
    }

    pub async fn init_section(&self, id: &str, title: &str, owner: &str, readers: Vec<String>) -> Result<(), ContextError> {
        let mut sections = self.sections.write().await;
        if sections.iter().any(|s| s.id == id) {
            return Ok(()); // Already exists
        }
        sections.push(Section {
            id: id.to_string(),
            title: title.to_string(),
            owner: owner.to_string(),
            readers,
            content: String::new(),
        });
        let rendered = parser::render_sections(&sections);
        tokio::fs::write(&self.path, rendered).await?;
        Ok(())
    }

    pub async fn reload(&self) -> Result<(), ContextError> {
        let content = tokio::fs::read_to_string(&self.path).await?;
        let new_sections = parser::parse_sections(&content)?;
        let mut sections = self.sections.write().await;
        *sections = new_sections;
        Ok(())
    }
}
