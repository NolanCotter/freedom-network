pub mod diagnostics;
pub mod docs;
pub mod incremental;
pub mod lexer;
pub mod markdown;
pub mod parser;
pub mod plugin;
pub mod registry;
pub mod renderer;
pub mod sourcemap;

pub use diagnostics::{Diagnostic, Severity, SourceSpan};
pub use incremental::{EditStats, IncrementalParser};
pub use parser::AstNode;
pub use plugin::{ElementPlugin, PluginRegistry};
pub use renderer::{RenderOptions, Renderer};
pub use sourcemap::SourceMap;

/// Crate version (fdom language v2.0: v1.1 diagnostics/docs/elements plus
/// v2.0 grid/markdown/plugins/incremental/source-maps).
pub const VERSION: &str = "2.0.0";
/// Language version described by SPECIFICATION.md.
pub const LANGUAGE_VERSION: &str = "2.0";

use lexer::{LexError, Lexer};
use parser::Parser;

pub struct FdomProcessor;

impl FdomProcessor {
    /// Parse .fdom source code and convert to HTML (v1.0-compatible API).
    pub fn process(source: &str) -> Result<String, ProcessError> {
        let ast = Self::parse_ast(source)?;
        Ok(Renderer::render(&ast))
    }

    /// Parse .fdom source code to AST only (v1.0-compatible signature;
    /// AST nodes now carry source spans).
    pub fn parse_ast(source: &str) -> Result<AstNode, ProcessError> {
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize_spanned().map_err(ProcessError::LexError)?;
        let mut parser = Parser::new_with_spans(tokens);
        parser.parse().map_err(ProcessError::ParseError)
    }

    /// Parse with a structured diagnostic on failure (v1.1).
    pub fn parse_ast_checked(source: &str) -> Result<AstNode, Box<Diagnostic>> {
        Self::parse_ast_named(source, None)
    }

    pub fn parse_ast_named(
        source: &str,
        source_name: Option<&str>,
    ) -> Result<AstNode, Box<Diagnostic>> {
        let mut lexer = Lexer::new(source);
        let tokens = lexer
            .tokenize_spanned()
            .map_err(|e| Box::new(e.to_diagnostic(source, source_name)))?;
        let mut parser = Parser::new_with_spans(tokens);
        if let Some(n) = source_name {
            parser = parser.with_source_name(n.to_string());
        }
        parser.parse_checked()
    }

    /// Render and also return validation diagnostics (v1.1). Lex/parse
    /// failures are still `Err`; validation findings (including errors
    /// such as an unsafe @link href) are reported, not fatal.
    pub fn process_with_diagnostics(
        source: &str,
    ) -> Result<(String, Vec<Diagnostic>), ProcessError> {
        Self::process_with_diagnostics_named(source, None)
    }

    pub fn process_with_diagnostics_named(
        source: &str,
        source_name: Option<&str>,
    ) -> Result<(String, Vec<Diagnostic>), ProcessError> {
        let ast = Self::parse_ast_named(source, source_name).map_err(ProcessError::Diagnostic)?;
        let name = source_name.unwrap_or("document.fdom");
        let mut diags = diagnostics::validate_document(&ast);
        for d in &mut diags {
            if d.source_name.is_none() {
                d.source_name = Some(name.to_string());
            }
        }
        Ok((Renderer::render(&ast), diags))
    }

    /// Render, failing if validation produces any error-severity diagnostic.
    pub fn process_checked(source: &str) -> Result<String, ProcessError> {
        let (html, diags) = Self::process_with_diagnostics(source)?;
        let errors: Vec<Diagnostic> = diags.into_iter().filter(|d| d.is_error()).collect();
        if errors.is_empty() {
            Ok(html)
        } else {
            Err(ProcessError::Validation(errors))
        }
    }

    /// Render with a source map (v2.0).
    pub fn process_with_sourcemap(
        source: &str,
        source_name: &str,
    ) -> Result<(String, SourceMap), ProcessError> {
        let ast =
            Self::parse_ast_named(source, Some(source_name)).map_err(ProcessError::Diagnostic)?;
        Ok(Renderer::render_with_sourcemap(&ast, source_name))
    }

    /// Render with plugin elements registered (v2.0).
    pub fn process_with_plugins(
        source: &str,
        plugins: PluginRegistry,
    ) -> Result<String, ProcessError> {
        let ast = Self::parse_ast(source)?;
        let opts = RenderOptions::new().with_plugins(plugins);
        Ok(Renderer::render_with_options(&ast, &opts))
    }

    /// Generated HTML element reference (v1.1 documentation generator).
    pub fn generate_documentation() -> String {
        docs::generate_html_reference()
    }
}

#[derive(Debug)]
pub enum ProcessError {
    LexError(LexError),
    ParseError(String),
    Diagnostic(Box<Diagnostic>),
    Validation(Vec<Diagnostic>),
}

impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProcessError::LexError(e) => write!(f, "Lexical error: {}", e),
            ProcessError::ParseError(e) => write!(f, "Parse error: {}", e),
            ProcessError::Diagnostic(d) => write!(f, "{}", d.location_line()),
            ProcessError::Validation(ds) => {
                write!(
                    f,
                    "{} validation error(s): {}",
                    ds.len(),
                    ds.iter()
                        .map(|d| d.location_line())
                        .collect::<Vec<_>>()
                        .join("; ")
                )
            }
        }
    }
}

impl std::error::Error for ProcessError {}

impl From<Diagnostic> for ProcessError {
    fn from(d: Diagnostic) -> Self {
        ProcessError::Diagnostic(Box::new(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_document() {
        let fdom = r#"
            @page {
                title = "Test",
                theme = "dark"
            }
            @header {
                @heading { "Welcome" }
            }
            @section {
                @paragraph { "This is a test." }
            }
        "#;
        let html = FdomProcessor::process(fdom);
        assert!(html.is_ok());
        let output = html.unwrap();
        assert!(output.contains("<title>Test</title>"));
        assert!(output.contains("Welcome"));
    }

    #[test]
    fn test_with_links() {
        let fdom = r#"
            @page { title = "Links" }
            @section {
                @link { href = "page.fdom", text = "Next Page" }
            }
        "#;
        let html = FdomProcessor::process(fdom);
        assert!(html.is_ok());
        let output = html.unwrap();
        assert!(output.contains("href=\"page.fdom\""));
    }

    #[test]
    fn diagnostics_api() {
        // Missing title -> FDOM101 (validation, non-fatal for process_with_diagnostics)
        let (html, diags) =
            FdomProcessor::process_with_diagnostics("@section { @paragraph { \"x\" } }").unwrap();
        assert!(html.contains("<title>Document</title>"));
        assert!(diags.iter().any(|d| d.code() == "FDOM101"), "{:?}", diags);
        // process_checked rejects it.
        assert!(matches!(
            FdomProcessor::process_checked("@section { @paragraph { \"x\" } }"),
            Err(ProcessError::Validation(_))
        ));
        // Unsafe href -> FDOM104 error.
        let src =
            "@page { title = \"T\" } @section { @link { href = \"javascript:x\", text = \"y\" } }";
        let (_, diags) = FdomProcessor::process_with_diagnostics(src).unwrap();
        assert!(
            diags.iter().any(|d| d.code() == "FDOM104" && d.is_error()),
            "{:?}",
            diags
        );
    }

    #[test]
    fn sourcemap_api() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"x\" } }\n";
        let (html, map) = FdomProcessor::process_with_sourcemap(src, "index.fdom").unwrap();
        assert!(html.contains("<section"));
        let pos = map.lookup_generated(1, 1).unwrap();
        assert_eq!(pos.source_name, "index.fdom");
        let json = map.to_json().unwrap();
        assert!(SourceMap::from_json(&json).is_ok());
    }

    #[test]
    fn examples_still_parse() {
        for src in [
            include_str!("../examples/index.fdom"),
            include_str!("../examples/guide.fdom"),
        ] {
            let html = FdomProcessor::process(src).unwrap();
            assert!(html.contains("<!DOCTYPE html>"));
        }
    }
}
