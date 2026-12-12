//! Plugin architecture (fdom v2.0): domain-specific elements without
//! forking the renderer. A plugin claims one tag name; when the renderer
//! meets that element it delegates and uses the returned HTML verbatim
//! (plugins must escape their own output — see `renderer::escape_html`
//! re-export via `crate::renderer::Renderer` helpers in user code, or use
//! `render_children` to reuse built-in rendering for child content).

use crate::parser::AstNode;
use std::collections::HashMap;
use std::sync::Arc;

pub trait ElementPlugin: Send + Sync {
    /// Tag this plugin handles, with or without '@' (normalized).
    fn tag(&self) -> &str;
    /// Return Some(html) to handle the element, None to fall through to the
    /// built-in renderer. `render_children` renders an element's children
    /// with the built-in renderer (plugins and source maps still apply).
    fn render(
        &self,
        element: &AstNode,
        render_children: &dyn Fn(&[AstNode]) -> String,
    ) -> Option<String>;
}

/// Ordered plugin set. First matching plugin that returns Some wins.
#[derive(Clone, Default)]
pub struct PluginRegistry {
    plugins: Vec<Arc<dyn ElementPlugin>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(&mut self, plugin: Arc<dyn ElementPlugin>) -> &mut Self {
        self.plugins.push(plugin);
        self
    }
    pub fn with_plugin(mut self, plugin: Arc<dyn ElementPlugin>) -> Self {
        self.plugins.push(plugin);
        self
    }
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }
    pub fn len(&self) -> usize {
        self.plugins.len()
    }
    pub fn tags(&self) -> Vec<String> {
        self.plugins
            .iter()
            .map(|p| crate::registry::normalize_tag(p.tag()))
            .collect()
    }
    pub fn render(
        &self,
        element: &AstNode,
        render_children: &dyn Fn(&[AstNode]) -> String,
    ) -> Option<String> {
        let tag = element.tag()?;
        let norm = crate::registry::normalize_tag(tag);
        for p in &self.plugins {
            if crate::registry::normalize_tag(p.tag()) == norm {
                if let Some(html) = p.render(element, render_children) {
                    return Some(html);
                }
            }
        }
        None
    }
}

impl std::fmt::Debug for PluginRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginRegistry")
            .field("tags", &self.tags())
            .finish()
    }
}

/// Convenience plugin rendering `@tag { ... }` as a styled span whose text
/// is its children — handy in tests and small sites.
pub struct BadgePlugin;
impl ElementPlugin for BadgePlugin {
    fn tag(&self) -> &str {
        "badge"
    }
    fn render(
        &self,
        _element: &AstNode,
        render_children: &dyn Fn(&[AstNode]) -> String,
    ) -> Option<String> {
        if let AstNode::Element { children, .. } = _element {
            Some(format!(
                "<span class=\"fdom-badge\">{}</span>",
                render_children(children)
            ))
        } else {
            None
        }
    }
}

/// Attribute map shorthand for plugin authors.
pub type Attributes = HashMap<String, crate::parser::Value>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::renderer::{RenderOptions, Renderer};

    struct ShoutPlugin;
    impl ElementPlugin for ShoutPlugin {
        fn tag(&self) -> &str {
            "@shout"
        }
        fn render(
            &self,
            element: &AstNode,
            render_children: &dyn Fn(&[AstNode]) -> String,
        ) -> Option<String> {
            if let AstNode::Element { children, .. } = element {
                Some(format!(
                    "<span class=\"shout\">{}</span>",
                    render_children(children).to_uppercase()
                ))
            } else {
                None
            }
        }
    }

    #[test]
    fn custom_element_via_plugin() {
        let src = "@page { title = \"T\" } @section { @shout { \"hey\" } @badge { \"new\" } }";
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let ast = Parser::new_with_spans(toks).parse().unwrap();
        let opts = RenderOptions::new().with_plugins(
            PluginRegistry::new()
                .with_plugin(Arc::new(ShoutPlugin))
                .with_plugin(Arc::new(BadgePlugin)),
        );
        let html = Renderer::render_with_options(&ast, &opts);
        assert!(
            html.contains("<span class=\"shout\">HEY</span>"),
            "{}",
            html
        );
        assert!(
            html.contains("<span class=\"fdom-badge\">new</span>"),
            "{}",
            html
        );
        // Plugin tags are known to validation: no FDOM102 for them.
        let tags = opts.plugins.tags();
        let refs: Vec<&str> = tags.iter().map(|s| s.as_str()).collect();
        let diags = crate::diagnostics::validate_document_with_plugins(&ast, &refs);
        assert!(!diags.iter().any(|d| d.code() == "FDOM102"), "{:?}", diags);
    }
}
