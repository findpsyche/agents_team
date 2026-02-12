use crate::error::ReviewError;

pub enum Language {
    Rust,
    Python,
    TypeScript,
}

impl Language {
    pub fn from_extension(ext: &str) -> Result<Self, ReviewError> {
        match ext {
            "rs" => Ok(Self::Rust),
            "py" => Ok(Self::Python),
            "ts" | "tsx" => Ok(Self::TypeScript),
            _ => Err(ReviewError::UnsupportedLanguage(ext.to_string())),
        }
    }

    pub fn ts_language(&self) -> tree_sitter::Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
            Self::TypeScript => "typescript",
        }
    }
}

pub struct ParsedFile {
    pub tree: tree_sitter::Tree,
    pub source: String,
    pub language: Language,
}

pub fn parse_file(source: &str, language: Language) -> Result<ParsedFile, ReviewError> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language.ts_language())
        .map_err(|e| ReviewError::Parse {
            language: language.name().to_string(),
            message: e.to_string(),
        })?;

    let tree = parser.parse(source, None)
        .ok_or_else(|| ReviewError::Parse {
            language: language.name().to_string(),
            message: "Failed to parse source".to_string(),
        })?;

    Ok(ParsedFile {
        tree,
        source: source.to_string(),
        language,
    })
}
