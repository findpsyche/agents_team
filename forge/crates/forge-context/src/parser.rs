use crate::error::ContextError;

#[derive(Debug, Clone)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub readers: Vec<String>,
    pub content: String,
}

pub fn parse_sections(input: &str) -> Result<Vec<Section>, ContextError> {
    let mut sections = Vec::new();
    let mut current: Option<SectionBuilder> = None;

    for line in input.lines() {
        if let Some(caps) = parse_header(line) {
            if let Some(builder) = current.take() {
                sections.push(builder.build()?);
            }
            current = Some(SectionBuilder {
                id: caps.0,
                title: caps.1,
                owner: String::new(),
                readers: Vec::new(),
                content_lines: Vec::new(),
            });
        } else if let Some(ref mut builder) = current {
            if let Some(owner) = line.strip_prefix("<!-- forge:owner=").and_then(|s| s.strip_suffix(" -->")) {
                builder.owner = owner.to_string();
            } else if let Some(readers) = line.strip_prefix("<!-- forge:readers=").and_then(|s| s.strip_suffix(" -->")) {
                builder.readers = readers.split(',').map(|s| s.trim().to_string()).collect();
            } else {
                builder.content_lines.push(line.to_string());
            }
        }
    }

    if let Some(builder) = current {
        sections.push(builder.build()?);
    }

    Ok(sections)
}

fn parse_header(line: &str) -> Option<(String, String)> {
    let line = line.strip_prefix("## ")?;
    let line = line.strip_prefix('[')?;
    let end = line.find(']')?;
    let id = line[..end].to_string();
    let title = line[end + 1..].trim().to_string();
    Some((id, title))
}

pub fn render_sections(sections: &[Section]) -> String {
    let mut out = String::new();
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!("## [{}] {}\n", section.id, section.title));
        out.push_str(&format!("<!-- forge:owner={} -->\n", section.owner));
        if !section.readers.is_empty() {
            out.push_str(&format!("<!-- forge:readers={} -->\n", section.readers.join(",")));
        }
        out.push_str(&section.content);
        if !section.content.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

struct SectionBuilder {
    id: String,
    title: String,
    owner: String,
    readers: Vec<String>,
    content_lines: Vec<String>,
}

impl SectionBuilder {
    fn build(self) -> Result<Section, ContextError> {
        // Trim leading/trailing empty lines from content
        let content = self.content_lines.join("\n");
        let content = content.trim().to_string();
        Ok(Section {
            id: self.id,
            title: self.title,
            owner: self.owner,
            readers: self.readers,
            content,
        })
    }
}
