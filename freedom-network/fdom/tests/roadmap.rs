//! Integration tests for the documented fdom v1.1 + v2.0 roadmap.

use fdom::diagnostics::validate_document;
use fdom::{FdomProcessor, IncrementalParser, ProcessError};

#[test]
fn shipped_examples_render() {
    for (name, src) in [
        ("index", include_str!("../examples/index.fdom")),
        ("guide", include_str!("../examples/guide.fdom")),
        ("advanced", include_str!("../examples/advanced.fdom")),
    ] {
        let html = FdomProcessor::process(src).unwrap_or_else(|e| panic!("{}: {}", name, e));
        assert!(html.contains("<!DOCTYPE html>"), "{}", name);
        assert!(html.contains("script-src 'none'"), "{}", name);
    }
    let advanced = FdomProcessor::process(include_str!("../examples/advanced.fdom")).unwrap();
    assert!(advanced.contains("display:grid"), "{}", advanced);
    assert!(advanced.contains("<details>"));
    assert!(
        advanced.contains("<h2>Rendered from Markdown</h2>"),
        "{}",
        advanced
    );
    assert!(advanced.contains("<strong>bold</strong>"));
}

#[test]
fn diagnostics_have_line_numbers_and_snippets() {
    let src = "@page { title = \"T\" }\n@section {\n  @paragraph { \"unterminated }\n}\n";
    let err = FdomProcessor::parse_ast_checked(src).unwrap_err();
    assert_eq!(err.code(), "FDOM002");
    let rendered = err.render(src);
    // 1-based lines (SourceSpan convention): the unterminated string opens
    // on line 3 at the quote character.
    assert!(rendered.contains(":3:"), "{}", rendered);

    // Missing close brace reports at the EOF line.
    let src2 = "@page { title = \"T\" }\n@section { @paragraph { \"x\" }";
    let err2 = FdomProcessor::parse_ast_checked(src2).unwrap_err();
    assert_eq!(err2.code(), "FDOM202");
    assert_eq!(err2.span.unwrap().start_line, 2);
}

#[test]
fn validation_rules() {
    // Unknown element + image without alt + heading skip.
    let src = "@page { title = \"T\" } @section { @h1 { \"a\" } @h3 { \"b\" } @image { src = \"x.png\" } @wibble { \"?\" } }";
    let ast = FdomProcessor::parse_ast(src).unwrap();
    let diags = validate_document(&ast);
    let codes: Vec<&str> = diags.iter().map(|d| d.code()).collect();
    assert!(codes.contains(&"FDOM102"), "{:?}", codes);
    assert!(codes.contains(&"FDOM103"), "{:?}", codes);
    assert!(codes.contains(&"FDOM105"), "{:?}", codes);
}

#[test]
fn checked_processing_rejects_unsafe_href() {
    let src = "@page { title = \"T\" } @link { href = \"data:text/html;base64,PHNjcmlwdD4=\", text = \"x\" }";
    match FdomProcessor::process_checked(src) {
        Err(ProcessError::Validation(ds)) => assert!(ds.iter().any(|d| d.code() == "FDOM104")),
        other => panic!("expected validation error, got {:?}", other.map(|_| "ok")),
    }
    // Lenient process() neutralizes it instead.
    let html = FdomProcessor::process(src).unwrap();
    assert!(html.contains("href=\"#\""));
}

#[test]
fn incremental_matches_full_parse_across_edits() {
    let src = "@page { title = \"T\" }\n@section { @paragraph { \"alpha\" } }\n@section { @paragraph { \"beta\" } }\n@footer { @text { \"end\" } }\n";
    let mut p = IncrementalParser::new(src).unwrap();
    let edit = |p: &mut IncrementalParser, from: &str, to: &str| {
        let s = p.source().find(from).expect(from);
        p.apply_edit(s, s + from.len(), to).unwrap();
        assert_eq!(p.ast(), &FdomProcessor::parse_ast(p.source()).unwrap());
    };
    edit(&mut p, "\"alpha\"", "\"ALPHA\"");
    assert!(p.last_stats().reused_chunks >= 1);
    edit(&mut p, "\"beta\"", "\"beta\\nsecond line\"");
    edit(
        &mut p,
        "@footer { @text { \"end\" } }",
        "@footer { @paragraph { \"end\", @link { href = \"index.fdom\", text = \"home\" } } }",
    );
    edit(&mut p, "\"T\"", "\"New Title\"");
    assert!(p.render().contains("<title>New Title</title>"));
}

#[test]
fn source_map_points_back_to_source() {
    let src =
        "@page { title = \"T\" }\n@section {\n  @heading { \"H\" }\n  @paragraph { \"body\" }\n}\n";
    let (html, map) = FdomProcessor::process_with_sourcemap(src, "page.fdom").unwrap();
    // Find generated position of <p> and look its origin up.
    let byte = html.find("<p>").unwrap();
    let (mut line, mut col) = (1usize, 1usize);
    for ch in html[..byte].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    let pos = map.lookup_generated(line, col).unwrap();
    assert_eq!(pos.name.as_deref(), Some("paragraph"));
    assert_eq!(pos.line, 4);
    // JSON round-trip preserves mappings.
    let json = map.to_json().unwrap();
    let back = fdom::SourceMap::from_json(&json).unwrap();
    assert_eq!(back.mappings.len(), map.mappings.len());
}

#[test]
fn documentation_generator_covers_elements() {
    let html = FdomProcessor::generate_documentation();
    for needle in ["@grid", "@markdown", "@details", "@dictionary", "@video"] {
        assert!(html.contains(needle), "missing {}", needle);
    }
    let md = fdom::docs::generate_markdown_reference();
    assert!(md.contains("## @grid"));
    assert!(md.contains("```fdom"));
}

#[test]
fn multilingual_document_lang() {
    let src = "@page { title = \"Bonjour\", lang = \"fr\" } @section { @paragraph { \"Salut\" } }";
    let html = FdomProcessor::process(src).unwrap();
    assert!(html.contains("<html lang=\"fr\">"), "{}", html);
}

#[test]
fn arbitrary_plugin_tag_renders_via_registry() {
    use std::sync::Arc;
    struct TimePlugin;
    impl fdom::ElementPlugin for TimePlugin {
        fn tag(&self) -> &str {
            "updated"
        }
        fn render(
            &self,
            _e: &fdom::AstNode,
            render_children: &dyn Fn(&[fdom::AstNode]) -> String,
        ) -> Option<String> {
            if let fdom::AstNode::Element { children, .. } = _e {
                Some(format!("<time>{}</time>", render_children(children)))
            } else {
                None
            }
        }
    }
    let plugins = fdom::PluginRegistry::new().with_plugin(Arc::new(TimePlugin));
    let src = "@page { title = \"T\" } @section { @updated { \"2026-12-12\" } }";
    let html = FdomProcessor::process_with_plugins(src, plugins).unwrap();
    assert!(html.contains("<time>2026-12-12</time>"), "{}", html);
}
