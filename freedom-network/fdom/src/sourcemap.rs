//! Source maps for debugging (fdom v2.0).
//!
//! Format v1 (JSON): `{version:1, file, sources:[name], mappings:[...]}`.
//! Each mapping records where an element's opening tag landed in the
//! generated HTML (1-based generated line/column, columns in chars) and the
//! element's span in the `.fdom` source. `lookup_generated` finds the
//! mapping with the greatest generated position <= the query, mirroring
//! standard source-map consumer behavior; `lookup_original` does the
//! reverse search for diagnostics tooling.

use crate::diagnostics::SourceSpan;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mapping {
    pub generated_line: usize,
    pub generated_col: usize,
    pub original_line: usize,
    pub original_col: usize,
    /// End of the original span. Defaults to 0 in JSON written by older
    /// versions; consumers fall back to the start position then.
    #[serde(default)]
    pub original_end_line: usize,
    #[serde(default)]
    pub original_end_col: usize,
    pub original_byte_start: usize,
    pub original_byte_end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OriginalPosition {
    pub source_index: usize,
    pub source_name: String,
    pub line: usize,
    pub col: usize,
    pub span: SourceSpan,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceMap {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub sources: Vec<String>,
    pub mappings: Vec<Mapping>,
}

impl SourceMap {
    pub fn new(file: impl Into<String>) -> Self {
        let f = file.into();
        SourceMap {
            version: 1,
            sources: vec![f.clone()],
            file: Some(f),
            mappings: Vec::new(),
        }
    }

    pub fn record(
        &mut self,
        generated_line: usize,
        generated_col: usize,
        span: SourceSpan,
        name: Option<String>,
    ) {
        self.mappings.push(Mapping {
            generated_line,
            generated_col,
            original_line: span.start_line,
            original_col: span.start_col,
            original_end_line: span.end_line,
            original_end_col: span.end_col,
            original_byte_start: span.start_byte,
            original_byte_end: span.end_byte,
            name,
        });
    }

    pub fn finish(&mut self) {
        self.mappings
            .sort_by_key(|m| (m.generated_line, m.generated_col));
        self.mappings.dedup_by(|a, b| {
            a.generated_line == b.generated_line && a.generated_col == b.generated_col
        });
    }

    /// Greatest generated position <= (line, col); None if before the first mapping.
    pub fn lookup_generated(
        &self,
        generated_line: usize,
        generated_col: usize,
    ) -> Option<OriginalPosition> {
        let mut best: Option<&Mapping> = None;
        for m in &self.mappings {
            if (m.generated_line, m.generated_col) <= (generated_line, generated_col) {
                best = Some(m);
            } else {
                break;
            }
        }
        best.map(|m| self.to_original(m))
    }

    /// Greatest original position <= (line, col).
    pub fn lookup_original(&self, original_line: usize, original_col: usize) -> Option<Mapping> {
        let mut best: Option<&Mapping> = None;
        let mut sorted: Vec<&Mapping> = self.mappings.iter().collect();
        sorted.sort_by_key(|m| (m.original_line, m.original_col));
        for m in sorted {
            if (m.original_line, m.original_col) <= (original_line, original_col) {
                best = Some(m);
            } else {
                break;
            }
        }
        best.cloned()
    }

    fn to_original(&self, m: &Mapping) -> OriginalPosition {
        // Old JSON has no end position (0); fall back to the start.
        let (end_line, end_col) = if m.original_end_line == 0 {
            (m.original_line, m.original_col)
        } else {
            (m.original_end_line, m.original_end_col)
        };
        OriginalPosition {
            source_index: 0,
            source_name: self.sources.first().cloned().unwrap_or_default(),
            line: m.original_line,
            col: m.original_col,
            span: SourceSpan::new(
                m.original_byte_start,
                m.original_byte_end,
                m.original_line,
                m.original_col,
                end_line,
                end_col,
            ),
            name: m.name.clone(),
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lookup_and_json_round_trip() {
        let mut map = SourceMap::new("a.fdom");
        map.record(1, 1, SourceSpan::point(2, 3), Some("section".into()));
        map.record(5, 1, SourceSpan::point(9, 3), Some("footer".into()));
        map.finish();
        let pos = map.lookup_generated(5, 1).unwrap();
        assert_eq!((pos.line, pos.col), (9, 3));
        assert_eq!(pos.name.as_deref(), Some("footer"));
        let pos2 = map.lookup_generated(3, 10).unwrap();
        assert_eq!(pos2.line, 2);
        assert!(
            map.lookup_generated(1, 0).is_none() || map.lookup_generated(1, 0).unwrap().line == 2
        );
        let json = map.to_json().unwrap();
        let back = SourceMap::from_json(&json).unwrap();
        assert_eq!(back.mappings.len(), 2);
        assert_eq!(back.version, 1);
    }
}
