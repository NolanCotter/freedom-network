//! Incremental parsing (fdom v2.0).
//!
//! Strategy: tokenize the whole source (lexing is linear and cheap), then
//! segment the token stream into top-level chunks by brace depth. Each
//! chunk's source text is its cache key: unchanged chunks reuse their
//! previously parsed subtree (spans shifted to the new offsets), changed
//! chunks are re-parsed on their own. If segmentation or a chunk parse
//! fails (e.g. an edit unbalances braces), the parser falls back to a full
//! parse and reports `full_fallback: true` in the stats — correctness is
//! always equivalent to a full `FdomProcessor::parse_ast`.
//!
//! Edits are given as byte ranges [start_byte, end_byte) replaced by new
//! text. Snapped to line boundaries or not, the result AST must equal a
//! full reparse; the test suite asserts exactly that.

use crate::diagnostics::{Diagnostic, SourceSpan};
use crate::lexer::{Lexer, SpannedToken, Token};
use crate::parser::{AstNode, Parser};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EditStats {
    pub reused_chunks: usize,
    pub reparsed_chunks: usize,
    pub total_chunks: usize,
    pub full_fallback: bool,
}

struct Chunk {
    start_tok: usize,
    end_tok: usize, // exclusive
    text: String,
    span: SourceSpan,
}

pub struct IncrementalParser {
    source: String,
    source_name: String,
    ast: AstNode,
    cache: HashMap<String, AstNode>,
    last_stats: EditStats,
}

impl IncrementalParser {
    pub fn new(source: &str) -> Result<Self, Box<Diagnostic>> {
        Self::with_name(source, "document.fdom")
    }

    pub fn with_name(source: &str, source_name: &str) -> Result<Self, Box<Diagnostic>> {
        let mut lx = Lexer::new(source);
        let toks = lx
            .tokenize_spanned()
            .map_err(|e| Box::new(e.to_diagnostic(source, Some(source_name))))?;
        let ast = Parser::new_with_spans(toks)
            .with_source_name(source_name.to_string())
            .parse_checked()?;
        let mut p = IncrementalParser {
            source: source.to_string(),
            source_name: source_name.to_string(),
            ast,
            cache: HashMap::new(),
            last_stats: EditStats::default(),
        };
        p.rebuild_cache();
        Ok(p)
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn ast(&self) -> &AstNode {
        &self.ast
    }
    pub fn last_stats(&self) -> EditStats {
        self.last_stats
    }

    /// Apply a byte-range replacement and reparse incrementally.
    /// Returns Err(diagnostic) leaving the previous state untouched.
    pub fn apply_edit(
        &mut self,
        start_byte: usize,
        end_byte: usize,
        replacement: &str,
    ) -> Result<EditStats, Box<Diagnostic>> {
        if start_byte > end_byte
            || end_byte > self.source.len()
            || !self.source.is_char_boundary(start_byte)
            || !self.source.is_char_boundary(end_byte)
        {
            return Err(Box::new(
                Diagnostic::error(
                    "FDOM201",
                    "edit range out of bounds or not on a char boundary",
                    line_span(&self.source, start_byte.min(self.source.len())),
                )
                .with_source_name(self.source_name.clone()),
            ));
        }
        let mut new_source = String::with_capacity(self.source.len() + replacement.len());
        new_source.push_str(&self.source[..start_byte]);
        new_source.push_str(replacement);
        new_source.push_str(&self.source[end_byte..]);

        // Tokenize the new source; on lex error keep old state.
        let mut lx = Lexer::new(&new_source);
        let toks = lx
            .tokenize_spanned()
            .map_err(|e| Box::new(e.to_diagnostic(&new_source, Some(&self.source_name))))?;

        match self.try_incremental(&new_source, &toks) {
            Ok((ast, stats)) => {
                self.source = new_source;
                self.ast = ast;
                self.last_stats = stats;
                self.rebuild_cache();
                Ok(stats)
            }
            Err(()) => {
                // Full-parse fallback (segmentation failed). On parse error
                // report it and keep the old state.
                let ast = Parser::new_with_spans(toks)
                    .with_source_name(self.source_name.clone())
                    .parse_checked()?;
                let stats = EditStats {
                    reused_chunks: 0,
                    reparsed_chunks: 0,
                    total_chunks: count_chunks(&ast),
                    full_fallback: true,
                };
                self.source = new_source;
                self.ast = ast;
                self.last_stats = stats;
                self.rebuild_cache();
                Ok(stats)
            }
        }
    }

    fn try_incremental(
        &self,
        new_source: &str,
        toks: &[SpannedToken],
    ) -> Result<(AstNode, EditStats), ()> {
        let mut chunks = segment(toks).ok_or(())?;
        for c in &mut chunks {
            c.text = new_source
                .get(c.span.start_byte..c.span.end_byte)
                .ok_or(())?
                .to_string();
        }
        let mut metadata = HashMap::new();
        let mut children = Vec::new();
        let mut reused = 0usize;
        let mut reparsed = 0usize;
        // Leading @page chunk supplies document metadata (mirrors full parse).
        for (idx, chunk) in chunks.iter().enumerate() {
            let is_page_chunk = idx == 0 && matches!(toks[chunk.start_tok].token, Token::Page);
            if let Some(template) = self.cache.get(&chunk.text) {
                let mut node = template.clone();
                let old_start = node.span();
                node.shift_spans(
                    &old_start,
                    chunk.span.start_byte,
                    chunk.span.start_line,
                    chunk.span.start_col,
                );
                reused += 1;
                match node {
                    AstNode::Document { metadata: m, .. } if is_page_chunk => metadata = m,
                    other => children.push(other),
                }
            } else {
                reparsed += 1;
                let slice: Vec<SpannedToken> = toks[chunk.start_tok..chunk.end_tok].to_vec();
                let mut slice = slice;
                slice.push(SpannedToken::new(Token::Eof, span_at_eof(new_source)));
                let frag = Parser::new_with_spans(slice)
                    .with_source_name(self.source_name.clone())
                    .parse_fragment()
                    .map_err(|_| ())?;
                for node in frag {
                    match node {
                        AstNode::Document {
                            metadata: m,
                            children: mut kids,
                            ..
                        } if is_page_chunk => {
                            metadata = m;
                            children.append(&mut kids);
                        }
                        other => children.push(other),
                    }
                }
            }
        }
        // Document span exactly as a full parse computes it: first token
        // start joined with the last consumed token end.
        let doc_span = {
            let first = toks.first().map(|t| t.span).unwrap_or_default();
            let last = toks
                .iter()
                .rev()
                .find(|t| !matches!(t.token, Token::Eof))
                .map(|t| t.span)
                .unwrap_or(first);
            first.join(&last)
        };
        let stats = EditStats {
            reused_chunks: reused,
            reparsed_chunks: reparsed,
            total_chunks: chunks.len(),
            full_fallback: false,
        };
        Ok((
            AstNode::Document {
                metadata,
                children,
                span: doc_span,
            },
            stats,
        ))
    }

    fn rebuild_cache(&mut self) {
        self.cache.clear();
        let _ = source_chunks(&self.source, &self.ast, &mut self.cache);
    }

    /// Render the current AST (convenience; equivalent to a full render).
    pub fn render(&self) -> String {
        crate::renderer::Renderer::render(&self.ast)
    }
}

fn count_chunks(ast: &AstNode) -> usize {
    match ast {
        AstNode::Document {
            metadata, children, ..
        } => children.len() + if metadata.is_empty() { 0 } else { 1 },
        _ => 1,
    }
}

fn span_at_eof(source: &str) -> SourceSpan {
    let (line, col) = crate::diagnostics::line_col_at_byte(source, source.len());
    SourceSpan::new(source.len(), source.len(), line, col, line, col)
}

fn line_span(source: &str, byte: usize) -> SourceSpan {
    let (line, col) = crate::diagnostics::line_col_at_byte(source, byte);
    SourceSpan::new(byte, byte, line, col, line, col)
}

/// Split spaced tokens into top-level chunks by brace depth. Returns None
/// when braces are unbalanced (caller falls back to a full parse).
fn segment(toks: &[SpannedToken]) -> Option<Vec<Chunk>> {
    let mut chunks = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    for (i, t) in toks.iter().enumerate() {
        match t.token {
            Token::Eof => break,
            Token::OpenBrace => {
                if depth == 0 && start.is_none() {
                    start = Some(i);
                }
                depth += 1;
            }
            Token::CloseBrace => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
                if depth == 0 {
                    let s = start.take()?;
                    // Chunk includes its leading tag token (one before '{').
                    let chunk_start = if s > 0 { s - 1 } else { s };
                    let span = toks[chunk_start].span.join(&t.span);
                    chunks.push(Chunk {
                        start_tok: chunk_start,
                        end_tok: i + 1,
                        text: String::new(),
                        span,
                    });
                }
            }
            _ => {}
        }
    }
    if depth != 0 || start.is_some() {
        return None;
    }
    // Chunks must tile the whole token stream contiguously from token 0;
    // anything else (stray top-level tokens) goes through the full parser.
    let mut expect_start = 0usize;
    for c in &chunks {
        if c.start_tok != expect_start {
            return None;
        }
        expect_start = c.end_tok;
    }
    if toks.first().map(|t| matches!(t.token, Token::Eof)) != Some(true) && expect_start == 0 {
        return None;
    }
    Some(chunks)
}

/// Rebuild text keys for cached chunks from the current AST.
fn source_chunks(source: &str, ast: &AstNode, cache: &mut HashMap<String, AstNode>) -> Option<()> {
    let mut lx = Lexer::new(source);
    let toks = lx.tokenize_spanned().ok()?;
    let mut chunks = segment(&toks)?;
    for c in &mut chunks {
        c.text = source[c.span.start_byte..c.span.end_byte].to_string();
    }
    if let AstNode::Document {
        metadata, children, ..
    } = ast
    {
        let mut nodes: Vec<AstNode> = Vec::new();
        // A leading @page chunk (even with empty metadata) becomes the
        // Document template node; remaining chunks are element children.
        let first_is_page = toks
            .first()
            .map(|t| matches!(t.token, Token::Page))
            .unwrap_or(false);
        if first_is_page && !chunks.is_empty() {
            nodes.push(AstNode::Document {
                metadata: metadata.clone(),
                children: Vec::new(),
                span: chunks[0].span,
            });
        }
        nodes.extend(children.iter().cloned());
        for (node, chunk) in nodes.iter().zip(chunks.iter()) {
            cache.insert(chunk.text.clone(), node.clone());
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FdomProcessor;

    fn full(src: &str) -> AstNode {
        FdomProcessor::parse_ast(src).unwrap()
    }

    /// Apply one edit at `needle` replacement and assert equality with full parse.
    fn check_edit(parser: &mut IncrementalParser, needle: &str, replacement: &str) {
        let start = parser.source().find(needle).expect("needle");
        let stats = parser
            .apply_edit(start, start + needle.len(), replacement)
            .unwrap();
        assert_eq!(parser.ast(), &full(parser.source()), "stats {:?}", stats);
    }

    #[test]
    fn edits_match_full_parse() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"one\" } }\n@section { @paragraph { \"two\" } }\n";
        let mut p = IncrementalParser::new(src).unwrap();
        check_edit(&mut p, "\"one\"", "\"ONE\"");
        let st = p.last_stats();
        assert!(st.reused_chunks >= 1, "expected reuse, got {:?}", st);
        check_edit(&mut p, "\"T\"", "\"Renamed\"");
        check_edit(
            &mut p,
            "@section { @paragraph { \"two\" } }",
            "@section { @paragraph { \"two\" }, @paragraph { \"extra\" } }",
        );
        check_edit(&mut p, "\"ONE\"", "\"1\"");
        assert!(p.render().contains("Renamed") || p.render().contains("<title>Renamed</title>"));
    }

    #[test]
    fn new_top_level_element_and_bad_edit() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"a\" } }\n";
        let mut p = IncrementalParser::new(src).unwrap();
        // Append a new section at EOF (segmented as a fresh chunk).
        let end = p.source().len();
        p.apply_edit(end, end, "@section { @paragraph { \"b\" } }\n")
            .unwrap();
        assert_eq!(p.ast(), &full(p.source()));
        // Unbalanced edit must keep previous state and report error.
        let before = p.source().to_string();
        let start = p.source().find("\"a\"").unwrap();
        assert!(p.apply_edit(start, start + 3, "\"a\" }").is_err());
        assert_eq!(p.source(), before);
    }

    #[test]
    fn multiline_insert_shifts_spans() {
        let src = "@page { title = \"T\" }\n@section { @paragraph { \"a\" } }\n@footer { @paragraph { \"z\" } }\n";
        let mut p = IncrementalParser::new(src).unwrap();
        check_edit(&mut p, "\"a\"", "\"line1\nline2\"");
        // The footer chunk moved down/right; spans must match full parse.
        assert_eq!(p.ast(), &full(p.source()));
    }
}
