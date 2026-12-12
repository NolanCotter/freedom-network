//! Structured diagnostics (fdom v1.1): severity, stable codes, source spans
//! with 1-based line/column, and human-readable source snippets.

use serde::{Deserialize, Serialize};

/// Range in the source text. Lines and columns are 1-based; columns count
/// Unicode scalar values. Byte offsets are into the UTF-8 source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

impl SourceSpan {
    pub fn new(
        start_byte: usize,
        end_byte: usize,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
    ) -> Self {
        SourceSpan {
            start_byte,
            end_byte,
            start_line,
            start_col,
            end_line,
            end_col,
        }
    }
    /// Zero-length span at a 1-based line/column (byte 0).
    pub fn point(line: usize, col: usize) -> Self {
        SourceSpan {
            start_byte: 0,
            end_byte: 0,
            start_line: line,
            start_col: col,
            end_line: line,
            end_col: col,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.start_byte == self.end_byte
    }
    pub fn len_bytes(&self) -> usize {
        self.end_byte.saturating_sub(self.start_byte)
    }
    /// Span covering both ranges.
    pub fn join(&self, other: &SourceSpan) -> SourceSpan {
        SourceSpan {
            start_byte: self.start_byte.min(other.start_byte),
            end_byte: self.end_byte.max(other.end_byte),
            start_line: self.start_line.min(other.start_line),
            start_col: self.start_col,
            end_line: other.end_line.max(self.end_line),
            end_col: other.end_col,
        }
    }
    /// Shift this span from an old chunk start to a new chunk start. Lines
    /// after the chunk-start line keep their column; spans on the start line
    /// shift columns by `col_delta` (may be negative).
    pub fn shifted(
        &self,
        old_start: &SourceSpan,
        new_start_byte: usize,
        new_start_line: usize,
        new_start_col: usize,
    ) -> SourceSpan {
        let byte_delta = new_start_byte as i64 - old_start.start_byte as i64;
        let line_delta = new_start_line as i64 - old_start.start_line as i64;
        let col_delta = new_start_col as i64 - old_start.start_col as i64;
        let shift_pos = |byte: usize,
                         line: usize,
                         col: usize,
                         is_start_line_ref: usize|
         -> (usize, usize, usize) {
            let b = (byte as i64 + byte_delta).max(0) as usize;
            let l = (line as i64 + line_delta).max(1) as usize;
            let c = if line == is_start_line_ref {
                (col as i64 + col_delta).max(1) as usize
            } else {
                col
            };
            (b, l, c)
        };
        let (sb, sl, sc) = shift_pos(
            self.start_byte,
            self.start_line,
            self.start_col,
            old_start.start_line,
        );
        let (eb, el, ec) = shift_pos(
            self.end_byte,
            self.end_line,
            self.end_col,
            old_start.start_line,
        );
        SourceSpan {
            start_byte: sb,
            end_byte: eb,
            start_line: sl,
            start_col: sc,
            end_line: el,
            end_col: ec,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
            Severity::Info => write!(f, "info"),
        }
    }
}

/// Stable diagnostic codes:
/// FDOM001 unexpected character, FDOM002 unterminated string,
/// FDOM003 invalid number, FDOM101 missing @page title,
/// FDOM102 unknown element, FDOM103 image missing alt,
/// FDOM104 unsafe/missing link href, FDOM105 heading level skip,
/// FDOM106 unknown theme, FDOM107 form field missing name,
/// FDOM201 unexpected token, FDOM202 expected token, FDOM203 expected value,
/// FDOM204 expected attribute name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub span: Option<SourceSpan>,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>, span: SourceSpan) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code: code.to_string(),
            message: message.into(),
            span: Some(span),
            source_name: None,
            help: None,
        }
    }
    pub fn warning(code: &str, message: impl Into<String>, span: SourceSpan) -> Self {
        Diagnostic {
            severity: Severity::Warning,
            code: code.to_string(),
            message: message.into(),
            span: Some(span),
            source_name: None,
            help: None,
        }
    }
    pub fn with_source_name(mut self, name: impl Into<String>) -> Self {
        self.source_name = Some(name.into());
        self
    }
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
    pub fn is_error(&self) -> bool {
        matches!(self.severity, Severity::Error)
    }
    pub fn code(&self) -> &str {
        &self.code
    }

    /// One-line form: `file.fdom:3:5: error[FDOM201]: message`
    pub fn location_line(&self) -> String {
        let name = self.source_name.as_deref().unwrap_or("<source>");
        match self.span {
            Some(s) => format!(
                "{}:{}:{}: {}[{}]: {}",
                name, s.start_line, s.start_col, self.severity, self.code, self.message
            ),
            None => format!(
                "{}: {}[{}]: {}",
                name, self.severity, self.code, self.message
            ),
        }
    }

    /// Multi-line form with a source snippet and caret underline.
    pub fn render(&self, source: &str) -> String {
        let mut out = self.location_line();
        if let Some(help) = &self.help {
            out.push_str(&format!("\n  = help: {}", help));
        }
        if let Some(span) = self.span {
            if let Some(text) = extract_line(source, span.start_line) {
                let end_col = if span.end_line == span.start_line && span.end_col > span.start_col {
                    span.end_col
                } else {
                    span.start_col + 1
                };
                let carets = (end_col.saturating_sub(span.start_col)).max(1);
                out.push_str(&format!(
                    "\n{:width$} |\n{} | {}\n{:width$} | {}{}",
                    "",
                    span.start_line,
                    text,
                    "",
                    " ".repeat(span.start_col.saturating_sub(1)),
                    "^".repeat(carets),
                    width = 0
                ));
            }
        }
        out
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.location_line())
    }
}
impl std::error::Error for Diagnostic {}

pub fn extract_line(source: &str, line1: usize) -> Option<String> {
    if line1 == 0 {
        return None;
    }
    source.lines().nth(line1 - 1).map(|s| s.to_string())
}

/// Line/column (1-based, columns in chars) for a byte offset in `source`.
pub fn line_col_at_byte(source: &str, byte: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in source.char_indices() {
        if i >= byte {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Validate a parsed document. Needs no source text; spans come from the AST.
pub fn validate_document(ast: &crate::parser::AstNode) -> Vec<Diagnostic> {
    validate_document_with_plugins(ast, &[])
}

pub fn validate_document_with_plugins(
    ast: &crate::parser::AstNode,
    extra_tags: &[&str],
) -> Vec<Diagnostic> {
    use crate::parser::AstNode;
    let mut diags = Vec::new();
    let mut prev_heading: Option<u8> = None;
    if let AstNode::Document { metadata, span, .. } = ast {
        let title_ok = metadata
            .get("title")
            .and_then(|v| v.as_string())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !title_ok {
            diags.push(
                Diagnostic::error(
                    "FDOM101",
                    "@page is missing a non-empty \"title\" attribute",
                    *span,
                )
                .with_help("add title = \"...\" to the @page block"),
            );
        }
        if let Some(theme) = metadata.get("theme").and_then(|v| v.as_string()) {
            if !matches!(
                theme.to_lowercase().as_str(),
                "light" | "dark" | "high-contrast"
            ) {
                diags.push(Diagnostic::warning(
                    "FDOM106",
                    format!("unknown theme \"{}\" (falls back to dark)", theme),
                    *span,
                ));
            }
        }
    }
    fn walk(
        node: &crate::parser::AstNode,
        diags: &mut Vec<Diagnostic>,
        prev_heading: &mut Option<u8>,
        extra: &[&str],
    ) {
        use crate::parser::AstNode;
        match node {
            AstNode::Document { children, .. } => {
                for c in children {
                    walk(c, diags, prev_heading, extra);
                }
            }
            AstNode::Text { .. } => {}
            AstNode::Element {
                tag,
                attributes,
                children,
                span,
            } => {
                let norm = crate::registry::normalize_tag(tag);
                if crate::registry::lookup(&norm).is_none()
                    && !extra
                        .iter()
                        .any(|t| crate::registry::normalize_tag(t) == norm)
                {
                    diags.push(Diagnostic::warning("FDOM102", format!("unknown element \"@{}\"", norm), *span)
                        .with_help("core elements are listed in the element registry; custom tags need a registered plugin"));
                }
                match norm.as_str() {
                    "image" => {
                        let alt_ok = attributes.get("alt").and_then(|v| v.as_string()).map(|s| !s.trim().is_empty()).unwrap_or(false);
                        if !alt_ok { diags.push(Diagnostic::warning("FDOM103", "@image is missing non-empty \"alt\" text", *span).with_help("add alt = \"...\" for accessibility")); }
                    }
                    "link" => {
                        match attributes.get("href").and_then(|v| v.as_string()) {
                            None => diags.push(Diagnostic::error("FDOM104", "@link is missing \"href\"", *span)),
                            Some(href) if crate::renderer::is_unsafe_href(href) =>
                                diags.push(Diagnostic::error("FDOM104", format!("@link href \"{}\" uses a forbidden scheme", href), *span)
                                    .with_help("only relative paths, .freedom domains and https:// links are allowed")),
                            _ => {}
                        }
                    }
                    "field" => {
                        if !attributes.contains_key("name") {
                            diags.push(Diagnostic::warning("FDOM107", "@field is missing \"name\"", *span));
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let lvl: u8 = norm[1..].parse().unwrap_or(2);
                        if let Some(prev) = *prev_heading {
                            if lvl > prev + 1 {
                                diags.push(Diagnostic::warning("FDOM105", format!("heading level skips from h{} to h{}", prev, lvl), *span));
                            }
                        }
                        *prev_heading = Some(lvl);
                    }
                    _ => {}
                }
                for c in children {
                    walk(c, diags, prev_heading, extra);
                }
            }
        }
    }
    walk(ast, &mut diags, &mut prev_heading, extra_tags);
    diags
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snippet_rendering() {
        let src = "@page {\n  title = \"X\"\n}\n";
        let d = Diagnostic::error("FDOM201", "boom", SourceSpan::point(2, 3))
            .with_source_name("a.fdom");
        let r = d.render(src);
        assert!(r.contains("a.fdom:2:3: error[FDOM201]: boom"), "{}", r);
        assert!(r.contains("title"), "{}", r);
        assert!(r.contains("^^") || r.contains('^'), "{}", r);
    }
    #[test]
    fn line_col() {
        assert_eq!(line_col_at_byte("ab\ncd", 3), (2, 1));
        assert_eq!(line_col_at_byte("ab\ncd", 4), (2, 2));
    }
}
