use crate::diagnostics::{line_col_at_byte, Diagnostic, SourceSpan};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Symbols
    At,         // @
    OpenBrace,  // {
    CloseBrace, // }
    Equals,     // =
    Comma,      // ,

    // Literals
    Identifier(String),
    String(String),
    Number(f64),
    Boolean(bool),

    // Keywords (element names after '@')
    Page,
    Header,
    Nav,
    Section,
    Footer,
    Aside,
    Heading,
    HeadingLevel(u8),
    Paragraph,
    Text,
    Span,
    Strong,
    Emphasis,
    Quote,
    Link,
    Image,
    Code,
    Pre,
    List,
    Ordered,
    Dictionary,
    Table,
    Row,
    Cell,
    Form,
    Field,
    Button,
    Video,
    Audio,
    Box,
    Div,
    Card,
    Meta,
    Data,
    Comment,
    Grid,
    GridItem,
    Markdown,
    Details,
    Summary,

    // Special
    Eof,
}

/// A token plus its source span (v1.1).
#[derive(Debug, Clone, PartialEq)]
pub struct SpannedToken {
    pub token: Token,
    pub span: SourceSpan,
}

impl SpannedToken {
    pub fn new(token: Token, span: SourceSpan) -> Self {
        SpannedToken { token, span }
    }
}

#[derive(Error, Debug, Clone, PartialEq)]
pub enum LexError {
    #[error("Unexpected character: {0} at position {1}")]
    UnexpectedChar(char, usize),

    #[error("Unterminated string at position {0}")]
    UnterminatedString(usize),

    #[error("Invalid number format: {0}")]
    InvalidNumber(String),
}

impl LexError {
    /// Stable diagnostic code + severity for this error.
    pub fn code(&self) -> &'static str {
        match self {
            LexError::UnexpectedChar(..) => "FDOM001",
            LexError::UnterminatedString(_) => "FDOM002",
            LexError::InvalidNumber(_) => "FDOM003",
        }
    }
    /// Convert to a structured diagnostic with 1-based line/column.
    /// `char_position` values stored in the variants are char indices.
    pub fn to_diagnostic(&self, source: &str, source_name: Option<&str>) -> Diagnostic {
        let byte = match self {
            LexError::UnexpectedChar(_, pos) => char_to_byte(source, *pos),
            LexError::UnterminatedString(pos) => char_to_byte(source, *pos),
            LexError::InvalidNumber(_) => 0,
        };
        let (line, col) = line_col_at_byte(source, byte);
        let mut span = SourceSpan::point(line, col);
        span.start_byte = byte;
        span.end_byte = byte;
        let mut d = Diagnostic::error(self.code(), self.to_string(), span);
        if let Some(n) = source_name {
            d = d.with_source_name(n.to_string());
        }
        d
    }
}

fn char_to_byte(source: &str, char_idx: usize) -> usize {
    for (i, (b, _)) in source.char_indices().enumerate() {
        if i == char_idx {
            return b;
        }
    }
    source.len()
}

pub struct Lexer {
    input: Vec<char>,
    byte_offsets: Vec<usize>,
    line_starts: Vec<usize>,
    source_len_bytes: usize,
    position: usize,
    current_char: Option<char>,
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        let chars: Vec<char> = input.chars().collect();
        let mut byte_offsets = Vec::with_capacity(chars.len() + 1);
        let mut line_starts = vec![0usize];
        for (b, ch) in input.char_indices() {
            byte_offsets.push(b);
            if ch == '\n' {
                line_starts.push(byte_offsets.len());
            }
        }
        byte_offsets.push(input.len());
        let current_char = chars.first().copied();
        Lexer {
            input: chars,
            byte_offsets,
            line_starts,
            source_len_bytes: input.len(),
            position: 0,
            current_char,
        }
    }

    /// Build a span for char-index range [start, end).
    fn span_for(&self, start: usize, end: usize) -> SourceSpan {
        let (sl, sc) = self.line_col(start);
        let (el, ec) = self.line_col(end);
        SourceSpan {
            start_byte: *self
                .byte_offsets
                .get(start)
                .unwrap_or(&self.source_len_bytes),
            end_byte: *self.byte_offsets.get(end).unwrap_or(&self.source_len_bytes),
            start_line: sl,
            start_col: sc,
            end_line: el,
            end_col: ec,
        }
    }

    fn line_col(&self, char_idx: usize) -> (usize, usize) {
        // line_starts[i] is the char index where line i+1 begins. Binary
        // search keeps span construction O(log lines) per token.
        let line = self.line_starts.partition_point(|&ls| ls <= char_idx);
        let line = line.max(1);
        let ls = self.line_starts[line - 1];
        (line, char_idx - ls + 1)
    }

    fn advance(&mut self) {
        self.position += 1;
        if self.position >= self.input.len() {
            self.current_char = None;
        } else {
            self.current_char = Some(self.input[self.position]);
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.position + 1).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.current_char {
            if ch.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn skip_comment(&mut self) {
        if self.current_char == Some('/') && self.peek() == Some('/') {
            while self.current_char.is_some() && self.current_char != Some('\n') {
                self.advance();
            }
        }
    }

    fn read_identifier(&mut self) -> String {
        let mut ident = String::new();
        while let Some(ch) = self.current_char {
            if ch.is_alphanumeric() || ch == '_' || ch == '-' {
                ident.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        ident
    }

    fn read_string(&mut self, quote: char) -> Result<String, LexError> {
        let start_pos = self.position;
        // Triple iff three quote chars open the literal (checked at the
        // opening quote, so an empty "" string is not misread).
        let is_triple = self.input.get(start_pos + 1).copied() == Some(quote)
            && self.input.get(start_pos + 2).copied() == Some(quote);
        self.advance(); // opening quote
        let mut string = String::new();
        if is_triple {
            self.advance();
            self.advance();
        }
        loop {
            match self.current_char {
                None => return Err(LexError::UnterminatedString(start_pos)),
                Some(ch) => {
                    if ch == quote {
                        if is_triple {
                            if self.peek() == Some(quote)
                                && self.input.get(self.position + 2).copied() == Some(quote)
                            {
                                self.advance();
                                self.advance();
                                self.advance();
                                break;
                            } else {
                                string.push(quote);
                                self.advance();
                            }
                        } else {
                            self.advance();
                            break;
                        }
                    } else if ch == '\\' {
                        self.advance();
                        match self.current_char {
                            Some('n') => string.push('\n'),
                            Some('t') => string.push('\t'),
                            Some('r') => string.push('\r'),
                            Some('\\') => string.push('\\'),
                            Some('"') => string.push('"'),
                            Some('\'') => string.push('\''),
                            Some(other) => {
                                string.push('\\');
                                string.push(other);
                            }
                            None => return Err(LexError::UnterminatedString(start_pos)),
                        }
                        self.advance();
                    } else {
                        string.push(ch);
                        self.advance();
                    }
                }
            }
        }
        Ok(string)
    }

    fn read_number(&mut self) -> Result<f64, LexError> {
        let mut num_str = String::new();
        while let Some(ch) = self.current_char {
            if ch.is_ascii_digit() || ch == '.' || (ch == '-' && num_str.is_empty()) {
                num_str.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        num_str
            .parse::<f64>()
            .map_err(|_| LexError::InvalidNumber(num_str))
    }

    pub fn next_token(&mut self) -> Result<Token, LexError> {
        Ok(self.next_spanned_token()?.token)
    }

    pub fn next_spanned_token(&mut self) -> Result<SpannedToken, LexError> {
        loop {
            self.skip_whitespace();
            match self.current_char {
                None => {
                    let p = self.position;
                    return Ok(SpannedToken::new(Token::Eof, self.span_for(p, p)));
                }
                Some('@') => {
                    let start = self.position;
                    self.advance();
                    let ident = self.read_identifier();
                    if ident.is_empty() {
                        return Err(LexError::UnexpectedChar('@', start));
                    }
                    let token = match ident.to_lowercase().as_str() {
                        "page" => Token::Page,
                        "header" => Token::Header,
                        "nav" => Token::Nav,
                        "section" => Token::Section,
                        "footer" => Token::Footer,
                        "aside" => Token::Aside,
                        "heading" => Token::Heading,
                        "h1" => Token::HeadingLevel(1),
                        "h2" => Token::HeadingLevel(2),
                        "h3" => Token::HeadingLevel(3),
                        "h4" => Token::HeadingLevel(4),
                        "h5" => Token::HeadingLevel(5),
                        "h6" => Token::HeadingLevel(6),
                        "paragraph" => Token::Paragraph,
                        "text" => Token::Text,
                        "span" => Token::Span,
                        "strong" => Token::Strong,
                        "emphasis" => Token::Emphasis,
                        "quote" => Token::Quote,
                        "link" => Token::Link,
                        "image" => Token::Image,
                        "code" => Token::Code,
                        "pre" => Token::Pre,
                        "list" => Token::List,
                        "ordered" => Token::Ordered,
                        "dictionary" => Token::Dictionary,
                        "table" => Token::Table,
                        "row" => Token::Row,
                        "cell" => Token::Cell,
                        "form" => Token::Form,
                        "field" => Token::Field,
                        "button" => Token::Button,
                        "video" => Token::Video,
                        "audio" => Token::Audio,
                        "box" => Token::Box,
                        "div" => Token::Div,
                        "card" => Token::Card,
                        "meta" => Token::Meta,
                        "data" => Token::Data,
                        "comment" => Token::Comment,
                        "grid" => Token::Grid,
                        "grid-item" => Token::GridItem,
                        "markdown" => Token::Markdown,
                        "details" => Token::Details,
                        "summary" => Token::Summary,
                        _ => Token::Identifier(format!("@{}", ident)),
                    };
                    let span = self.span_for(start, self.position);
                    return Ok(SpannedToken::new(token, span));
                }
                Some('{') => {
                    let s = self.position;
                    self.advance();
                    return Ok(SpannedToken::new(
                        Token::OpenBrace,
                        self.span_for(s, self.position),
                    ));
                }
                Some('}') => {
                    let s = self.position;
                    self.advance();
                    return Ok(SpannedToken::new(
                        Token::CloseBrace,
                        self.span_for(s, self.position),
                    ));
                }
                Some('=') => {
                    let s = self.position;
                    self.advance();
                    return Ok(SpannedToken::new(
                        Token::Equals,
                        self.span_for(s, self.position),
                    ));
                }
                Some(',') => {
                    let s = self.position;
                    self.advance();
                    return Ok(SpannedToken::new(
                        Token::Comma,
                        self.span_for(s, self.position),
                    ));
                }
                Some('"') => {
                    let start = self.position;
                    let string = self.read_string('"')?;
                    return Ok(SpannedToken::new(
                        Token::String(string),
                        self.span_for(start, self.position),
                    ));
                }
                Some('\'') => {
                    let start = self.position;
                    let string = self.read_string('\'')?;
                    return Ok(SpannedToken::new(
                        Token::String(string),
                        self.span_for(start, self.position),
                    ));
                }
                Some('/') if self.peek() == Some('/') => {
                    self.skip_comment();
                    continue;
                }
                Some(ch)
                    if ch.is_ascii_digit()
                        || (ch == '-' && self.peek().is_some_and(|c| c.is_ascii_digit())) =>
                {
                    let start = self.position;
                    let num = self.read_number()?;
                    return Ok(SpannedToken::new(
                        Token::Number(num),
                        self.span_for(start, self.position),
                    ));
                }
                Some(ch) if ch.is_alphabetic() || ch == '_' => {
                    let start = self.position;
                    let ident = self.read_identifier();
                    let token = match ident.to_lowercase().as_str() {
                        "true" => Token::Boolean(true),
                        "false" => Token::Boolean(false),
                        _ => Token::Identifier(ident),
                    };
                    return Ok(SpannedToken::new(
                        token,
                        self.span_for(start, self.position),
                    ));
                }
                Some(ch) => return Err(LexError::UnexpectedChar(ch, self.position)),
            }
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();
        loop {
            let token = self.next_token()?;
            let is_eof = matches!(token, Token::Eof);
            tokens.push(token);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }

    pub fn tokenize_spanned(&mut self) -> Result<Vec<SpannedToken>, LexError> {
        let mut tokens = Vec::new();
        loop {
            let t = self.next_spanned_token()?;
            let is_eof = matches!(t.token, Token::Eof);
            tokens.push(t);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_tokens() {
        let mut lexer = Lexer::new("@page { title = \"Hello\" }");
        let tokens = lexer.tokenize().unwrap();
        assert!(tokens.iter().any(|t| matches!(t, Token::Page)));
        assert!(tokens
            .iter()
            .any(|t| matches!(t, Token::String(s) if s == "Hello")));
    }

    #[test]
    fn test_numbers() {
        let mut lexer = Lexer::new("width = 800, opacity = 0.95");
        let tokens = lexer.tokenize().unwrap();
        assert!(tokens
            .iter()
            .any(|t| matches!(t, Token::Number(n) if n == &800.0)));
    }

    #[test]
    fn test_heading_levels_preserved() {
        let mut lexer = Lexer::new("@h1 { \"a\" } @h6 { \"b\" }");
        let tokens = lexer.tokenize_spanned().unwrap();
        assert!(tokens.iter().any(|t| t.token == Token::HeadingLevel(1)));
        assert!(tokens.iter().any(|t| t.token == Token::HeadingLevel(6)));
    }

    #[test]
    fn test_spans_track_lines() {
        let mut lexer = Lexer::new("@page {\n  title = \"Hi\"\n}");
        let tokens = lexer.tokenize_spanned().unwrap();
        let title_tok = tokens
            .iter()
            .find(|t| matches!(&t.token, Token::String(s) if s == "Hi"))
            .unwrap();
        assert_eq!(title_tok.span.start_line, 2);
        assert!(title_tok.span.start_col >= 2);
        assert_eq!(
            &"@page {\n  title = \"Hi\"\n}"[title_tok.span.start_byte..title_tok.span.end_byte],
            "\"Hi\""
        );
    }

    #[test]
    fn test_unterminated_string_diagnostic() {
        let mut lexer = Lexer::new("@x { \"abc }");
        let err = lexer.tokenize().unwrap_err();
        let d = err.to_diagnostic("@x { \"abc }", Some("t.fdom"));
        assert_eq!(d.code(), "FDOM002");
        assert_eq!(d.span.unwrap().start_line, 1);
    }

    #[test]
    fn test_unknown_escape_preserved() {
        let mut lexer = Lexer::new(r#""a\qb""#);
        let tokens = lexer.tokenize().unwrap();
        assert!(tokens
            .iter()
            .any(|t| matches!(t, Token::String(s) if s == r"a\qb")));
    }

    #[test]
    fn test_empty_string_not_triple() {
        let mut lexer = Lexer::new("\"\"");
        let tokens = lexer.tokenize().unwrap();
        assert!(tokens
            .iter()
            .any(|t| matches!(t, Token::String(s) if s.is_empty())));
    }
}
