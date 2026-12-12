use crate::diagnostics::{Diagnostic, SourceSpan};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Value {
    String(String),
    Number(f64),
    Boolean(bool),
    Array(Vec<Value>),
    Object(HashMap<String, Value>),
}

impl Value {
    pub fn as_string(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attribute {
    pub key: String,
    pub value: Value,
}

/// AST node. Every node carries its source span (v1.1); spans default to a
/// zero span when deserializing pre-v1.1 JSON.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AstNode {
    Document {
        metadata: HashMap<String, Value>,
        children: Vec<AstNode>,
        #[serde(default)]
        span: SourceSpan,
    },
    Element {
        tag: String,
        attributes: HashMap<String, Value>,
        children: Vec<AstNode>,
        #[serde(default)]
        span: SourceSpan,
    },
    Text {
        value: String,
        #[serde(default)]
        span: SourceSpan,
    },
}

impl AstNode {
    pub fn span(&self) -> SourceSpan {
        match self {
            AstNode::Document { span, .. } => *span,
            AstNode::Element { span, .. } => *span,
            AstNode::Text { span, .. } => *span,
        }
    }
    /// Concatenated raw text of this node (for @code/@pre/@markdown/@data).
    pub fn text_content(&self) -> String {
        match self {
            AstNode::Text { value, .. } => value.clone(),
            AstNode::Element { children, .. } => {
                children.iter().map(|c| c.text_content()).collect()
            }
            AstNode::Document { children, .. } => {
                children.iter().map(|c| c.text_content()).collect()
            }
        }
    }
    pub fn tag(&self) -> Option<&str> {
        match self {
            AstNode::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }
    /// Shift every span in this tree from `old_start` to a new chunk start
    /// (incremental parsing reuse; see `incremental` module).
    pub fn shift_spans(
        &mut self,
        old_start: &SourceSpan,
        new_start_byte: usize,
        new_start_line: usize,
        new_start_col: usize,
    ) {
        match self {
            AstNode::Document { children, span, .. } => {
                *span = span.shifted(old_start, new_start_byte, new_start_line, new_start_col);
                for c in children {
                    c.shift_spans(old_start, new_start_byte, new_start_line, new_start_col);
                }
            }
            AstNode::Element { children, span, .. } => {
                *span = span.shifted(old_start, new_start_byte, new_start_line, new_start_col);
                for c in children {
                    c.shift_spans(old_start, new_start_byte, new_start_line, new_start_col);
                }
            }
            AstNode::Text { span, .. } => {
                *span = span.shifted(old_start, new_start_byte, new_start_line, new_start_col);
            }
        }
    }
}

pub struct Parser {
    tokens: Vec<crate::lexer::SpannedToken>,
    position: usize,
    spanned: bool,
    source_name: Option<String>,
    last_error: Option<Diagnostic>,
}

use crate::lexer::{SpannedToken, Token};

impl Parser {
    /// Compatibility constructor from plain tokens (spans are zeroed;
    /// error messages then omit line:col).
    pub fn new(tokens: Vec<Token>) -> Self {
        let spanned = tokens
            .into_iter()
            .map(|t| SpannedToken::new(t, SourceSpan::default()))
            .collect();
        Parser {
            tokens: spanned,
            position: 0,
            spanned: false,
            source_name: None,
            last_error: None,
        }
    }

    pub fn new_with_spans(tokens: Vec<SpannedToken>) -> Self {
        Parser {
            tokens,
            position: 0,
            spanned: true,
            source_name: None,
            last_error: None,
        }
    }

    pub fn with_source_name(mut self, name: impl Into<String>) -> Self {
        self.source_name = Some(name.into());
        self
    }

    fn current(&self) -> &SpannedToken {
        self.tokens.get(self.position).unwrap_or_else(|| {
            static EOF: std::sync::OnceLock<SpannedToken> = std::sync::OnceLock::new();
            EOF.get_or_init(|| SpannedToken::new(Token::Eof, SourceSpan::default()))
        })
    }
    fn current_token(&self) -> &Token {
        &self.current().token
    }
    fn current_span(&self) -> SourceSpan {
        self.current().span
    }
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.position + 1)
            .map(|t| &t.token)
            .unwrap_or(&Token::Eof)
    }
    fn advance(&mut self) {
        self.position += 1;
    }

    fn fail<T>(&mut self, code: &str, message: String) -> Result<T, String> {
        let span = self.current_span();
        let mut d = Diagnostic::error(code, message.clone(), span);
        if let Some(n) = &self.source_name {
            d = d.with_source_name(n.clone());
        }
        let rendered = if self.spanned {
            format!(
                "{}:{}: error[{}]: {}",
                span.start_line, span.start_col, code, message
            )
        } else {
            message
        };
        self.last_error = Some(d);
        Err(rendered)
    }

    fn expect(&mut self, expected: Token) -> Result<(), String> {
        if std::mem::discriminant(self.current_token()) == std::mem::discriminant(&expected) {
            self.advance();
            Ok(())
        } else {
            self.fail(
                "FDOM202",
                format!("expected {:?}, found {:?}", expected, self.current_token()),
            )
        }
    }

    pub fn parse(&mut self) -> Result<AstNode, String> {
        self.parse_document()
    }

    /// Parse, returning a structured diagnostic on failure (v1.1).
    pub fn parse_checked(&mut self) -> Result<AstNode, Box<Diagnostic>> {
        self.position = 0;
        self.last_error = None;
        match self.parse_document() {
            Ok(ast) => Ok(ast),
            Err(_) => Err(Box::new(self.last_error.take().unwrap_or_else(|| {
                Diagnostic::error("FDOM201", "parse error", self.current_span())
            }))),
        }
    }

    /// End position index of the token stream consumed so far.
    fn last_consumed_span(&self) -> SourceSpan {
        if self.position == 0 {
            self.current_span()
        } else {
            self.tokens
                .get(self.position - 1)
                .map(|t| t.span)
                .unwrap_or_else(|| self.current_span())
        }
    }

    fn parse_document(&mut self) -> Result<AstNode, String> {
        let doc_start = self.current_span();
        let mut metadata = HashMap::new();
        let mut children = Vec::new();

        if matches!(self.current_token(), Token::Page) {
            self.advance();
            self.expect(Token::OpenBrace)?;
            while !matches!(self.current_token(), Token::CloseBrace | Token::Eof) {
                let (key, value) = self.parse_attribute()?;
                metadata.insert(key, value);
                if matches!(self.current_token(), Token::Comma) {
                    self.advance();
                }
            }
            self.expect(Token::CloseBrace)?;
        }

        while !matches!(self.current_token(), Token::Eof) {
            children.push(self.parse_element()?);
        }

        let end = self.last_consumed_span();
        Ok(AstNode::Document {
            metadata,
            children,
            span: doc_start.join(&end),
        })
    }

    /// Parse a token slice as a standalone document fragment (used by the
    /// incremental parser for a changed top-level chunk). Accepts a leading
    /// @page and returns all top-level nodes.
    pub fn parse_fragment(&mut self) -> Result<Vec<AstNode>, String> {
        let mut out = Vec::new();
        if matches!(self.current_token(), Token::Page) {
            // Parsed as a Document so incremental code can lift metadata.
            out.push(self.parse_document()?);
            return Ok(out);
        }
        while !matches!(self.current_token(), Token::Eof) {
            out.push(self.parse_element()?);
        }
        Ok(out)
    }

    fn token_to_tag(token: &Token) -> Option<String> {
        let tag = match token {
            Token::Identifier(name) => crate::registry::normalize_tag(name),
            Token::Page => "page".into(),
            Token::Header => "header".into(),
            Token::Nav => "nav".into(),
            Token::Section => "section".into(),
            Token::Footer => "footer".into(),
            Token::Aside => "aside".into(),
            Token::Heading => "heading".into(),
            Token::HeadingLevel(n) => format!("h{}", n),
            Token::Paragraph => "paragraph".into(),
            Token::Text => "text".into(),
            Token::Span => "span".into(),
            Token::Strong => "strong".into(),
            Token::Emphasis => "emphasis".into(),
            Token::Quote => "quote".into(),
            Token::Link => "link".into(),
            Token::Image => "image".into(),
            Token::Code => "code".into(),
            Token::Pre => "pre".into(),
            Token::List => "list".into(),
            Token::Ordered => "ordered".into(),
            Token::Dictionary => "dictionary".into(),
            Token::Table => "table".into(),
            Token::Row => "row".into(),
            Token::Cell => "cell".into(),
            Token::Form => "form".into(),
            Token::Field => "field".into(),
            Token::Button => "button".into(),
            Token::Video => "video".into(),
            Token::Audio => "audio".into(),
            Token::Box => "box".into(),
            Token::Div => "div".into(),
            Token::Card => "card".into(),
            Token::Meta => "meta".into(),
            Token::Data => "data".into(),
            Token::Comment => "comment".into(),
            Token::Grid => "grid".into(),
            Token::GridItem => "grid-item".into(),
            Token::Markdown => "markdown".into(),
            Token::Details => "details".into(),
            Token::Summary => "summary".into(),
            _ => return None,
        };
        if tag.is_empty() {
            None
        } else {
            Some(tag)
        }
    }

    fn is_element_start(&self) -> bool {
        Self::token_to_tag(self.current_token()).is_some()
    }

    fn parse_element(&mut self) -> Result<AstNode, String> {
        let start_span = self.current_span();
        let tag = match Self::token_to_tag(self.current_token()) {
            Some(t) => t,
            None => {
                return self.fail(
                    "FDOM201",
                    format!("unexpected token {:?}", self.current_token()),
                )
            }
        };
        self.advance();
        self.expect(Token::OpenBrace)?;

        let mut attributes = HashMap::new();
        let mut children = Vec::new();

        while !matches!(self.current_token(), Token::CloseBrace | Token::Eof) {
            match self.current_token().clone() {
                Token::String(text) => {
                    let span = self.current_span();
                    children.push(AstNode::Text { value: text, span });
                    self.advance();
                }
                Token::Number(n) => {
                    let span = self.current_span();
                    children.push(AstNode::Text {
                        value: format_value_number(n),
                        span,
                    });
                    self.advance();
                }
                Token::Identifier(name) if !name.starts_with('@') => {
                    // Bare identifier: attribute (if followed by '=') else text.
                    if matches!(self.peek(), Token::Equals) {
                        let (key, value) = self.parse_attribute()?;
                        attributes.insert(key, value);
                    } else {
                        let span = self.current_span();
                        children.push(AstNode::Text { value: name, span });
                        self.advance();
                    }
                }
                _ if self.is_element_start() => {
                    children.push(self.parse_element()?);
                }
                other => {
                    return self.fail(
                        "FDOM201",
                        format!("unexpected token {:?} inside @{}", other, tag),
                    );
                }
            }
            if matches!(self.current_token(), Token::Comma) {
                self.advance();
            }
        }

        // Missing close brace before EOF: expect() reports FDOM202 at EOF span.
        self.expect(Token::CloseBrace)?;
        let end = self.last_consumed_span();
        Ok(AstNode::Element {
            tag,
            attributes,
            children,
            span: start_span.join(&end),
        })
    }

    fn parse_attribute(&mut self) -> Result<(String, Value), String> {
        let key = match self.current_token().clone() {
            Token::Identifier(ref k) => k.clone(),
            _ => return self.fail("FDOM204", "expected identifier for attribute".to_string()),
        };
        self.advance();
        self.expect(Token::Equals)?;
        let value = self.parse_value()?;
        Ok((key, value))
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        match self.current_token().clone() {
            Token::String(s) => {
                self.advance();
                Ok(Value::String(s))
            }
            Token::Number(n) => {
                self.advance();
                Ok(Value::Number(n))
            }
            Token::Boolean(b) => {
                self.advance();
                Ok(Value::Boolean(b))
            }
            // Bare unquoted identifier values (e.g. theme = dark) are accepted.
            Token::Identifier(s) if !s.starts_with('@') => {
                self.advance();
                Ok(Value::String(s))
            }
            other => self.fail("FDOM203", format!("expected value, found {:?}", other)),
        }
    }
}

fn format_value_number(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{}", n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    #[test]
    fn test_parse_simple_page() {
        let input = r#"
            @page {
                title = "Test",
                author = "Anonymous"
            }
        "#;
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let ast = parser.parse().unwrap();
        match ast {
            AstNode::Document { metadata, .. } => {
                assert_eq!(
                    metadata.get("title"),
                    Some(&Value::String("Test".to_string()))
                );
            }
            _ => panic!("Expected Document node"),
        }
    }

    #[test]
    fn test_all_spec_elements_parse() {
        let src = r#"@page { title = "T" }
        @section {
          @h1 { "H" }, @pre { "p" }, @ordered { "a" }, @quote { "q" },
          @video { src = "v.mp4" }, @audio { src = "a.mp3" },
          @table { @row { @cell { "c" } } },
          @form { @field { type = "text", name = "u" }, @button { text = "Go" } },
          @dictionary { term = "F", definition = "D" },
          @strong { "s" }, @emphasis { "e" }, @nav { @text { "n" } },
          @card { title = "C" }, @box { @text { "b" } }, @div { @span { "x" } }
        }"#;
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let mut p = Parser::new_with_spans(toks);
        let ast = p.parse().unwrap();
        let rendered = crate::renderer::Renderer::render(&ast);
        for needle in [
            "<h1>",
            "<pre>",
            "<ol>",
            "<blockquote>",
            "<video",
            "<audio",
            "<table",
            "<input",
            "<button",
            "<dl>",
            "<strong>",
            "<em>",
            "<nav",
        ] {
            assert!(
                rendered.contains(needle),
                "missing {} in:\n{}",
                needle,
                rendered
            );
        }
    }

    #[test]
    fn test_parse_error_has_line_col() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"x\" }";
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let mut p = Parser::new_with_spans(toks);
        let d = p.parse_checked().unwrap_err();
        assert_eq!(d.code(), "FDOM202");
        assert_eq!(d.span.unwrap().start_line, 2);
    }

    #[test]
    fn test_spans_cover_elements() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"hi\" } }";
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let mut p = Parser::new_with_spans(toks);
        let ast = p.parse().unwrap();
        if let AstNode::Document { children, .. } = &ast {
            let section = &children[0];
            assert_eq!(
                &src[section.span().start_byte..section.span().end_byte],
                "@section { @paragraph { \"hi\" } }"
            );
            assert_eq!(section.span().start_line, 2);
        } else {
            panic!("doc expected");
        }
    }
}
