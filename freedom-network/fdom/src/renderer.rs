use crate::parser::{AstNode, Value};
use crate::plugin::PluginRegistry;
use crate::sourcemap::SourceMap;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub struct RenderOptions {
    pub plugins: PluginRegistry,
    pub source_name: String,
    pub sourcemap: bool,
}

impl RenderOptions {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_plugins(mut self, plugins: PluginRegistry) -> Self {
        self.plugins = plugins;
        self
    }
    pub fn with_source_name(mut self, name: impl Into<String>) -> Self {
        self.source_name = name.into();
        self
    }
    pub fn with_sourcemap(mut self, on: bool) -> Self {
        self.sourcemap = on;
        self
    }
}

pub struct Renderer;

struct Writer<'a> {
    out: String,
    line: usize,
    col: usize,
    map: Option<SourceMap>,
    plugins: &'a PluginRegistry,
}

impl<'a> Writer<'a> {
    fn new(plugins: &'a PluginRegistry, map: Option<SourceMap>) -> Self {
        Writer {
            out: String::with_capacity(4096),
            line: 1,
            col: 1,
            map,
            plugins,
        }
    }
    fn push(&mut self, s: &str) {
        for ch in s.chars() {
            if ch == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
        self.out.push_str(s);
    }
    fn record(&mut self, span: crate::diagnostics::SourceSpan, name: Option<String>) {
        if let Some(m) = &mut self.map {
            let (l, c) = (self.line, self.col);
            m.record(l, c, span, name);
        }
    }
    fn render_node(&mut self, node: &AstNode) {
        match node {
            AstNode::Document {
                metadata,
                children,
                span,
            } => self.render_document(metadata, children, *span),
            AstNode::Element {
                tag,
                attributes,
                children,
                span,
            } => self.render_element(node, tag, attributes, children, *span),
            AstNode::Text { value, .. } => {
                let e = Self::escape_html(value);
                self.push(&e);
            }
        }
    }

    fn render_document(
        &mut self,
        metadata: &HashMap<String, Value>,
        children: &[AstNode],
        span: crate::diagnostics::SourceSpan,
    ) {
        self.record(span, Some("page".to_string()));
        let title = metadata
            .get("title")
            .and_then(|v| v.as_string())
            .unwrap_or("Document");
        let theme = metadata
            .get("theme")
            .and_then(|v| v.as_string())
            .unwrap_or("dark");
        let lang = metadata.get("lang").and_then(|v| v.as_string());
        let dir = metadata.get("dir").and_then(|v| v.as_string());
        let css = Self::get_theme_css(theme);

        let mut html = String::from("<!DOCTYPE html>\n<html");
        if let Some(l) = lang {
            html.push_str(&format!(" lang=\"{}\"", Self::escape_html(l)));
        }
        if let Some(d) = dir {
            html.push_str(&format!(" dir=\"{}\"", Self::escape_html(d)));
        }
        html.push_str(">\n<head>\n");
        html.push_str(&format!("<title>{}</title>\n", Self::escape_html(title)));
        html.push_str("<meta charset=\"utf-8\">\n");
        html.push_str(
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n",
        );
        if let Some(desc) = metadata.get("description").and_then(|v| v.as_string()) {
            html.push_str(&format!(
                "<meta name=\"description\" content=\"{}\">\n",
                Self::escape_html(desc)
            ));
        }
        if let Some(author) = metadata.get("author").and_then(|v| v.as_string()) {
            html.push_str(&format!(
                "<meta name=\"author\" content=\"{}\">\n",
                Self::escape_html(author)
            ));
        }
        html.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self' data:; script-src 'none'; object-src 'none'; base-uri 'self'; form-action 'self'\">\n");
        html.push_str("<style>\n");
        html.push_str(&css);
        html.push_str(".fdom-grid { display: grid; }\n.fdom-badge { display: inline-block; padding: 2px 8px; border-radius: 10px; background: #888; color: #fff; }\n.fdom-table { border-collapse: collapse; }\n.fdom-table td, .fdom-table th { border: 1px solid #888; padding: 6px; }\n");
        html.push_str("</style>\n</head>\n<body>\n");
        self.push(&html);
        for child in children {
            self.render_node(child);
        }
        self.push("</body>\n</html>");
    }

    fn render_element(
        &mut self,
        node: &AstNode,
        tag: &str,
        attributes: &HashMap<String, Value>,
        children: &[AstNode],
        span: crate::diagnostics::SourceSpan,
    ) {
        let norm = crate::registry::normalize_tag(tag);
        // Plugin elements first; their HTML is opaque (no source-map entries
        // are recorded inside plugin output).
        {
            let plugins = self.plugins;
            let children_str = |kids: &[AstNode]| -> String {
                let mut w = Writer::new(plugins, None);
                for c in kids {
                    w.render_node(c);
                }
                w.out
            };
            if let Some(html) = plugins.render(node, &children_str) {
                self.record(span, Some(norm.clone()));
                self.push(&html);
                return;
            }
        }
        self.record(span, Some(norm.clone()));
        let style = Self::build_style(attributes);
        let style_attr = if style.is_empty() {
            String::new()
        } else {
            format!(" style=\"{}\"", Self::escape_html(&style))
        };
        let class_extra = attributes
            .get("class")
            .and_then(|v| v.as_string())
            .unwrap_or("");
        let class_attr = |base: &str| -> String {
            let cls = if class_extra.is_empty() {
                base.to_string()
            } else {
                format!("{} {}", base, class_extra).trim().to_string()
            };
            if cls.is_empty() {
                String::new()
            } else {
                format!(" class=\"{}\"", Self::escape_html(&cls))
            }
        };
        let kids = |w: &mut Writer<'a>| {
            for c in children {
                w.render_node(c);
            }
        };
        let raw_text = || -> String { children.iter().map(|c| c.text_content()).collect() };

        match norm.as_str() {
            "page" => kids(self),
            "header" => {
                let a = class_attr("fdom-header");
                self.push(&format!("<header{}>\n", a));
                kids(self);
                self.push("</header>\n");
            }
            "nav" => {
                let a = class_attr("fdom-nav");
                self.push(&format!("<nav{}>\n", a));
                kids(self);
                self.push("</nav>\n");
            }
            "section" => {
                let a = class_attr("fdom-section");
                self.push(&format!("<section{}>\n", a));
                kids(self);
                self.push("</section>\n");
            }
            "footer" => {
                let a = class_attr("fdom-footer");
                self.push(&format!("<footer{}>\n", a));
                kids(self);
                self.push("</footer>\n");
            }
            "aside" => {
                let a = class_attr("fdom-aside");
                self.push(&format!("<aside{}>\n", a));
                kids(self);
                self.push("</aside>\n");
            }
            "heading" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = if norm == "heading" {
                    match attributes.get("level").and_then(|v| v.as_number()) {
                        Some(n) if (1.0..=6.0).contains(&n) => format!("h{}", n as u32),
                        _ => "h2".to_string(),
                    }
                } else {
                    norm.clone()
                };
                self.push(&format!("<{}{}>", level, style_attr));
                kids(self);
                self.push(&format!("</{}>\n", level));
            }
            "paragraph" => {
                self.push(&format!("<p{}>", style_attr));
                kids(self);
                self.push("</p>\n");
            }
            "text" | "span" => {
                if norm == "span" {
                    self.push(&format!("<span{}>", style_attr));
                    kids(self);
                    self.push("</span>");
                } else {
                    kids(self);
                }
            }
            "strong" => {
                self.push("<strong>");
                kids(self);
                self.push("</strong>");
            }
            "emphasis" => {
                self.push("<em>");
                kids(self);
                self.push("</em>");
            }
            "quote" => {
                self.push("<blockquote>");
                kids(self);
                self.push("</blockquote>\n");
            }
            "link" => {
                let href_raw = attributes
                    .get("href")
                    .and_then(|v| v.as_string())
                    .unwrap_or("#");
                let href = Self::safe_href(href_raw);
                let title = attributes
                    .get("title")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                let mut open = format!("<a href=\"{}\"", Self::escape_html(&href));
                if !title.is_empty() {
                    open.push_str(&format!(" title=\"{}\"", Self::escape_html(title)));
                }
                if href.starts_with("https://") {
                    open.push_str(" rel=\"noopener noreferrer\"");
                }
                open.push('>');
                self.push(&open);
                if children.is_empty() {
                    let text = attributes
                        .get("text")
                        .and_then(|v| v.as_string())
                        .unwrap_or("Link");
                    let e = Self::escape_html(text);
                    self.push(&e);
                } else {
                    kids(self);
                }
                self.push("</a>");
            }
            "image" => {
                let src = attributes
                    .get("src")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                let alt = attributes
                    .get("alt")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                let mut open = format!(
                    "<img src=\"{}\" alt=\"{}\"",
                    Self::escape_html(&Self::safe_img_src(src)),
                    Self::escape_html(alt)
                );
                if let Some(w) = attributes
                    .get("width")
                    .and_then(|v| v.as_number())
                    .filter(|n| *n >= 0.0)
                {
                    open.push_str(&format!(" width=\"{}\"", w as u32));
                }
                if let Some(h) = attributes
                    .get("height")
                    .and_then(|v| v.as_number())
                    .filter(|n| *n >= 0.0)
                {
                    open.push_str(&format!(" height=\"{}\"", h as u32));
                }
                if let Some(cls) = attributes.get("class").and_then(|v| v.as_string()) {
                    if !cls.is_empty() {
                        open.push_str(&format!(" class=\"{}\"", Self::escape_html(cls)));
                    }
                }
                open.push_str(" />\n");
                self.push(&open);
            }
            "code" => {
                self.push(&format!("<pre><code{}>", style_attr));
                let e = Self::escape_html(&raw_text());
                self.push(&e);
                self.push("</code></pre>\n");
            }
            "pre" => {
                self.push(&format!("<pre{}>", style_attr));
                let e = Self::escape_html(&raw_text());
                self.push(&e);
                self.push("</pre>\n");
            }
            "list" => {
                self.push("<ul>\n");
                for c in children {
                    self.push("<li>");
                    self.render_node(c);
                    self.push("</li>\n");
                }
                self.push("</ul>\n");
            }
            "ordered" => {
                self.push("<ol>\n");
                for c in children {
                    self.push("<li>");
                    self.render_node(c);
                    self.push("</li>\n");
                }
                self.push("</ol>\n");
            }
            "dictionary" => {
                self.push("<dl>\n");
                if let (Some(t), Some(d)) = (
                    attributes.get("term").and_then(|v| v.as_string()),
                    attributes.get("definition").and_then(|v| v.as_string()),
                ) {
                    self.push(&format!(
                        "<dt>{}</dt>\n<dd>{}</dd>\n",
                        Self::escape_html(t),
                        Self::escape_html(d)
                    ));
                }
                kids(self);
                self.push("</dl>\n");
            }
            "term" => {
                self.push("<dt>");
                kids(self);
                self.push("</dt>\n");
            }
            "definition" => {
                self.push("<dd>");
                kids(self);
                self.push("</dd>\n");
            }
            "table" => {
                let a = class_attr("fdom-table");
                self.push(&format!("<table{}>\n", a));
                kids(self);
                self.push("</table>\n");
            }
            "row" => {
                self.push("<tr>\n");
                kids(self);
                self.push("</tr>\n");
            }
            "cell" => {
                let head = attributes
                    .get("header")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let tagname = if head { "th" } else { "td" };
                self.push(&format!("<{}>", tagname));
                kids(self);
                self.push(&format!("</{}>", tagname));
            }
            "form" => {
                let target = Self::safe_href(
                    attributes
                        .get("target")
                        .and_then(|v| v.as_string())
                        .unwrap_or("#"),
                );
                let method = attributes
                    .get("method")
                    .and_then(|v| v.as_string())
                    .unwrap_or("get")
                    .to_lowercase();
                let method = if method == "post" { "post" } else { "get" };
                self.push(&format!(
                    "<form action=\"{}\" method=\"{}\">\n",
                    Self::escape_html(&target),
                    method
                ));
                kids(self);
                self.push("</form>\n");
            }
            "field" => {
                let ty = attributes
                    .get("type")
                    .and_then(|v| v.as_string())
                    .unwrap_or("text");
                let name = attributes
                    .get("name")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                let placeholder = attributes
                    .get("placeholder")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                let value = attributes
                    .get("value")
                    .and_then(|v| v.as_string())
                    .unwrap_or("");
                match ty.to_lowercase().as_str() {
                    "textarea" => self.push(&format!(
                        "<textarea name=\"{}\" placeholder=\"{}\">{}</textarea>",
                        Self::escape_html(name),
                        Self::escape_html(placeholder),
                        Self::escape_html(value)
                    )),
                    "select" => {
                        self.push(&format!("<select name=\"{}\">", Self::escape_html(name)));
                        kids(self);
                        self.push("</select>");
                    }
                    "checkbox" | "radio" | "hidden" | "submit" | "password" | "email"
                    | "number" | "search" | "tel" | "url" => {
                        self.push(&format!(
                            "<input type=\"{}\" name=\"{}\" placeholder=\"{}\" value=\"{}\">",
                            ty.to_lowercase(),
                            Self::escape_html(name),
                            Self::escape_html(placeholder),
                            Self::escape_html(value)
                        ));
                    }
                    _ => self.push(&format!(
                        "<input type=\"text\" name=\"{}\" placeholder=\"{}\" value=\"{}\">",
                        Self::escape_html(name),
                        Self::escape_html(placeholder),
                        Self::escape_html(value)
                    )),
                }
            }
            "button" => {
                let ty = attributes
                    .get("type")
                    .and_then(|v| v.as_string())
                    .unwrap_or("submit")
                    .to_lowercase();
                let ty = if matches!(ty.as_str(), "submit" | "button" | "reset") {
                    ty
                } else {
                    "submit".to_string()
                };
                self.push(&format!("<button type=\"{}\">", ty));
                if children.is_empty() {
                    if let Some(t) = attributes.get("text").and_then(|v| v.as_string()) {
                        let e = Self::escape_html(t);
                        self.push(&e);
                    }
                } else {
                    kids(self);
                }
                self.push("</button>");
            }
            "video" | "audio" => {
                let src = Self::safe_media_src(
                    attributes
                        .get("src")
                        .and_then(|v| v.as_string())
                        .unwrap_or(""),
                );
                let controls = attributes
                    .get("controls")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let mut open = format!("<{} src=\"{}\"", norm, Self::escape_html(&src));
                if controls {
                    open.push_str(" controls");
                }
                if let Some(w) = attributes
                    .get("width")
                    .and_then(|v| v.as_number())
                    .filter(|n| *n >= 0.0)
                {
                    open.push_str(&format!(" width=\"{}\"", w as u32));
                }
                if let Some(h) = attributes
                    .get("height")
                    .and_then(|v| v.as_number())
                    .filter(|n| *n >= 0.0)
                {
                    open.push_str(&format!(" height=\"{}\"", h as u32));
                }
                open.push('>');
                self.push(&open);
                kids(self);
                self.push(&format!("</{}>\n", norm));
            }
            "box" | "div" => {
                self.push(&format!("<div{}{}>\n", class_attr(""), style_attr));
                kids(self);
                self.push("</div>\n");
            }
            "card" => {
                let a = class_attr("fdom-card");
                self.push(&format!("<article{}>\n", a));
                if let Some(t) = attributes.get("title").and_then(|v| v.as_string()) {
                    self.push(&format!("<h3>{}</h3>\n", Self::escape_html(t)));
                }
                kids(self);
                self.push("</article>\n");
            }
            "meta" => {
                let mut keys: Vec<&String> = attributes.keys().collect();
                keys.sort();
                for k in keys {
                    if let Some(v) = attributes.get(k).and_then(|x| x.as_string()) {
                        self.push(&format!(
                            "<meta name=\"{}\" content=\"{}\">\n",
                            Self::escape_html(k),
                            Self::escape_html(v)
                        ));
                    }
                }
            }
            "data" => {
                let fmt = attributes
                    .get("format")
                    .and_then(|v| v.as_string())
                    .unwrap_or("json");
                let content = attributes
                    .get("content")
                    .and_then(|v| v.as_string())
                    .map(|s| s.to_string())
                    .unwrap_or_else(&raw_text);
                self.push(&format!(
                    "<template data-fdom-format=\"{}\">{}</template>\n",
                    Self::escape_html(fmt),
                    Self::escape_html(&content)
                ));
            }
            "comment" => {}
            "grid" => {
                let gstyle = Self::build_grid_style(attributes);
                let a = class_attr("fdom-grid");
                self.push(&format!(
                    "<div{} style=\"{}\">\n",
                    a,
                    Self::escape_html(&gstyle)
                ));
                kids(self);
                self.push("</div>\n");
            }
            "grid-item" => {
                let mut gs = String::from("display:block;");
                let span_of = |k: &str| {
                    attributes
                        .get(k)
                        .and_then(|v| v.as_number())
                        .filter(|n| *n >= 1.0)
                };
                if let Some(n) = span_of("span").or_else(|| span_of("column-span")) {
                    gs.push_str(&format!("grid-column: span {};", n.round() as u32));
                }
                if let Some(n) = span_of("row-span") {
                    gs.push_str(&format!("grid-row: span {};", n.round() as u32));
                }
                self.push(&format!("<div style=\"{}\">\n", Self::escape_html(&gs)));
                kids(self);
                self.push("</div>\n");
            }
            "markdown" => {
                let raw = raw_text();
                let html = crate::markdown::render_markdown(&raw);
                self.push(&html);
            }
            "details" => {
                let open = attributes
                    .get("open")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.push(if open {
                    "<details open>\n"
                } else {
                    "<details>\n"
                });
                let has_summary = children.iter().any(|c| {
                    c.tag().map(crate::registry::normalize_tag) == Some("summary".to_string())
                });
                if !has_summary {
                    if let Some(t) = attributes.get("title").and_then(|v| v.as_string()) {
                        self.push(&format!("<summary>{}</summary>\n", Self::escape_html(t)));
                    }
                }
                kids(self);
                self.push("</details>\n");
            }
            "summary" => {
                self.push("<summary>");
                kids(self);
                self.push("</summary>\n");
            }
            _ => {
                // Unknown/custom tags degrade to a safe generic container.
                self.push(&format!(
                    "<div data-fdom-tag=\"{}\">\n",
                    Self::escape_html(&norm)
                ));
                kids(self);
                self.push("</div>\n");
            }
        }
    }

    fn build_grid_style(attributes: &HashMap<String, Value>) -> String {
        let mut s = String::from("display:grid;");
        let track = |key: &str, prop: &str, s: &mut String| match attributes.get(key) {
            Some(Value::Number(n)) if *n >= 1.0 => s.push_str(&format!(
                "{}: repeat({}, minmax(0, 1fr));",
                prop,
                n.round() as u32
            )),
            Some(Value::String(v)) if is_safe_track_list(v) => {
                s.push_str(&format!("{}: {};", prop, v))
            }
            _ => {}
        };
        track("columns", "grid-template-columns", &mut s);
        track("rows", "grid-template-rows", &mut s);
        match attributes.get("gap") {
            Some(Value::Number(n)) if *n >= 0.0 => {
                s.push_str(&format!("gap: {}px;", n.round() as u32))
            }
            Some(Value::String(v)) if is_safe_track_list(v) => s.push_str(&format!("gap: {};", v)),
            _ => {}
        }
        s
    }

    fn build_style(attributes: &HashMap<String, Value>) -> String {
        let mut style = String::new();
        let str_val = |k: &str| {
            attributes
                .get(k)
                .and_then(|v| v.as_string())
                .and_then(safe_style_value)
        };
        let size_val = |k: &str| -> Option<String> {
            match attributes.get(k) {
                Some(Value::Number(n)) if *n >= 0.0 => Some(format!("{}px", n.round() as i64)),
                Some(Value::String(s)) => safe_style_value(s),
                _ => None,
            }
        };
        if let Some(v) = str_val("color") {
            style.push_str(&format!("color: {};", v));
        }
        if let Some(v) = str_val("background") {
            style.push_str(&format!("background: {};", v));
        }
        if let Some(v) = size_val("padding") {
            style.push_str(&format!("padding: {};", v));
        }
        if let Some(v) = size_val("margin") {
            style.push_str(&format!("margin: {};", v));
        }
        if let Some(v) = str_val("border") {
            style.push_str(&format!("border: {};", v));
        }
        if let Some(v) = str_val("align") {
            style.push_str(&format!("text-align: {};", v));
        }
        if let Some(v) = size_val("font-size") {
            style.push_str(&format!("font-size: {};", v));
        }
        if let Some(v) = str_val("font-weight") {
            style.push_str(&format!("font-weight: {};", v));
        }
        style
    }

    pub fn escape_html(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                _ => out.push(c),
            }
        }
        out
    }

    /// True if `href` carries a scheme the fdom security model forbids.
    /// Browsers strip tabs/newlines and leading C0 controls/space from
    /// URLs, so the check runs on a copy with control characters and
    /// spaces removed (e.g. `"java\tscript:..."` is still caught). Per
    /// SPECIFICATION §7.4, the only allowed scheme is `https:`; relative
    /// paths, `#fragment`/`?query` references, and `.freedom` paths have
    /// no scheme before the first `/`, `#`, or `?` and are allowed.
    pub fn is_unsafe_href(href: &str) -> bool {
        let n = normalized_for_scheme(href);
        let Some(colon) = n.find(':') else {
            return false;
        };
        let first_sep = n.find(['/', '#', '?']).unwrap_or(usize::MAX);
        if colon >= first_sep {
            return false;
        }
        let scheme = &n[..colon];
        let valid_scheme = !scheme.is_empty()
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        valid_scheme && scheme != "https"
    }
    pub fn safe_href(href: &str) -> String {
        if Self::is_unsafe_href(href) {
            "#".to_string()
        } else {
            href.trim().to_string()
        }
    }
    pub fn safe_img_src(src: &str) -> String {
        let t = src.trim();
        if normalized_for_scheme(t).starts_with("data:image/") {
            return t.to_string();
        }
        if Self::is_unsafe_href(t) {
            String::new()
        } else {
            t.to_string()
        }
    }
    pub fn safe_media_src(src: &str) -> String {
        let t = src.trim();
        let n = normalized_for_scheme(t);
        if n.starts_with("data:video/") || n.starts_with("data:audio/") {
            return t.to_string();
        }
        if Self::is_unsafe_href(t) {
            String::new()
        } else {
            t.to_string()
        }
    }

    fn get_theme_css(theme: &str) -> String {
        match theme.to_lowercase().as_str() {
            "light" => "body { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto; background: #ffffff; color: #000000; margin: 0; padding: 20px; }\nh1, h2, h3, h4, h5, h6 { color: #333; margin-top: 1.5em; }\na { color: #0066cc; text-decoration: none; }\na:hover { text-decoration: underline; }\ncode, pre { background: #f0f0f0; padding: 10px; border-radius: 4px; }\nblockquote { border-left: 4px solid #ccc; padding-left: 20px; }\n".to_string(),
            "high-contrast" => "body { font-family: Arial, sans-serif; background: #000000; color: #ffffff; margin: 0; padding: 20px; }\nh1, h2, h3, h4, h5, h6 { color: #ffff00; }\na { color: #00ff00; text-decoration: underline; }\nstrong, em { font-weight: bold; }\n".to_string(),
            _ => "body { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto; background: #1a1a1a; color: #e0e0e0; margin: 0; padding: 20px; }\nh1, h2, h3, h4, h5, h6 { color: #ffffff; margin-top: 1.5em; }\na { color: #4a9eff; text-decoration: none; }\na:hover { text-decoration: underline; }\ncode, pre { background: #2a2a2a; padding: 10px; border-radius: 4px; color: #4a9eff; }\nblockquote { border-left: 4px solid #4a9eff; padding-left: 20px; color: #b0b0b0; }\n".to_string(),
        }
    }
}

/// Lowercased copy with control characters and spaces removed, for
/// scheme detection only (never emitted).
fn normalized_for_scheme(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && *c != ' ')
        .collect::<String>()
        .to_lowercase()
}

/// A style value is emitted inside `style="..."`. Reject anything that
/// could end the declaration or the attribute, or load a resource:
/// `;`, braces, quotes, backslash/backtick, angle brackets, control
/// characters, and `url(`/`expression(` (case-insensitive).
fn safe_style_value(v: &str) -> Option<String> {
    let t = v.trim();
    if t.is_empty() {
        return None;
    }
    if t.chars().any(|c| {
        c.is_control() || matches!(c, ';' | '{' | '}' | '<' | '>' | '"' | '\'' | '\\' | '`')
    }) {
        return None;
    }
    let lower = t.to_lowercase();
    if lower.contains("url(") || lower.contains("expression(") {
        return None;
    }
    Some(t.to_string())
}

fn is_safe_track_list(v: &str) -> bool {
    !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || " %.,()-".contains(c))
}

/// Module-level safe-href check shared with `diagnostics` and `markdown`.
pub fn is_unsafe_href(href: &str) -> bool {
    Writer::is_unsafe_href(href)
}

impl Renderer {
    pub fn render(ast: &AstNode) -> String {
        Self::render_with_options(ast, &RenderOptions::default())
    }
    pub fn render_with_options(ast: &AstNode, opts: &RenderOptions) -> String {
        Self::render_with_options_map(ast, opts).0
    }
    pub fn render_with_sourcemap(
        ast: &AstNode,
        source_name: impl Into<String>,
    ) -> (String, SourceMap) {
        let opts = RenderOptions::new()
            .with_source_name(source_name)
            .with_sourcemap(true);
        Self::render_with_options_map(ast, &opts)
    }
    fn render_with_options_map(ast: &AstNode, opts: &RenderOptions) -> (String, SourceMap) {
        let map = if opts.sourcemap {
            let name = if opts.source_name.is_empty() {
                "document.fdom".to_string()
            } else {
                opts.source_name.clone()
            };
            Some(SourceMap::new(name))
        } else {
            None
        };
        let mut w = Writer::new(&opts.plugins, map);
        w.render_node(ast);
        let mut map = w
            .map
            .take()
            .unwrap_or_else(|| SourceMap::new("document.fdom"));
        map.finish();
        (w.out, map)
    }
    pub fn escape_html(text: &str) -> String {
        Writer::escape_html(text)
    }
    pub fn is_unsafe_href(href: &str) -> bool {
        Writer::is_unsafe_href(href)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn render_src(src: &str) -> String {
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let ast = Parser::new_with_spans(toks).parse().unwrap();
        Renderer::render(&ast)
    }

    #[test]
    fn text_is_escaped() {
        let html = render_src(
            r#"@page { title = "T" } @section { @paragraph { "<script>alert(1)</script>" } }"#,
        );
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<script>alert"));
    }

    #[test]
    fn lang_and_csp_emitted() {
        let html = render_src(
            r#"@page { title = "T", lang = "en", description = "D" } @section { @paragraph { "x" } }"#,
        );
        assert!(html.contains("<html lang=\"en\">"), "{}", html);
        assert!(html.contains("script-src 'none'"));
        assert!(html.contains("name=\"description\""));
    }

    #[test]
    fn grid_and_details_and_markdown() {
        let html = render_src("@page { title = \"T\" } @grid { columns = 2, gap = \"8px\", @grid-item { span = 2, @text { \"W\" } } }");
        assert!(html.contains("display:grid"), "{}", html);
        assert!(html.contains("repeat(2, minmax(0, 1fr))"));
        assert!(html.contains("grid-column: span 2"));

        let html = render_src(
            "@page { title = \"T\" } @details { title = \"More\", @paragraph { \"P\" } }",
        );
        assert!(html.contains("<details>"));
        assert!(html.contains("<summary>More</summary>"));

        let html = render_src("@page { title = \"T\" } @markdown { \"## Hi\" }");
        assert!(html.contains("<h2>Hi</h2>"), "{}", html);
    }

    #[test]
    fn unsafe_link_neutralized() {
        let html = render_src(
            r#"@page { title = "T" } @section { @link { href = "javascript:evil()", text = "x" } }"#,
        );
        assert!(html.contains("href=\"#\""), "{}", html);
        assert!(!html.contains("javascript:"));
    }

    #[test]
    fn href_scheme_policy() {
        // Only https: is allowed for scheme-ful URLs (SPECIFICATION §7.4);
        // tab-obfuscated javascript: and plain http: are neutralized.
        for bad in [
            "http://example.com/x",
            "javascript:evil()",
            "JaVaScRiPt:evil()",
            "java\tscript:evil()",
            "data:text/html,x",
            "mailto:a@b.c",
        ] {
            assert!(Writer::is_unsafe_href(bad), "expected unsafe: {:?}", bad);
            assert_eq!(Writer::safe_href(bad), "#", "{:?}", bad);
        }
        for ok in [
            "https://example.com/x",
            "page.fdom",
            "docs/a:b.fdom",
            "#frag:1",
            "example.freedom/page.fdom",
        ] {
            assert!(!Writer::is_unsafe_href(ok), "expected safe: {:?}", ok);
        }
        let html = render_src(
            r#"@page { title = "T" } @section { @link { href = "http://example.com", text = "x" } }"#,
        );
        assert!(html.contains("href=\"#\""), "{}", html);
        assert!(!html.contains("http://example.com"), "{}", html);
    }

    #[test]
    fn style_values_cannot_inject_declarations() {
        let html = render_src(
            r#"@page { title = "T" } @box { color = "red; background: url(http://evil.example/x)", @text { "x" } }"#,
        );
        assert!(!html.contains("evil.example"), "{}", html);
        assert!(!html.contains("url("), "{}", html);
        // Ordinary values still pass through.
        let html = render_src(
            r#"@page { title = "T" } @box { color = "rgba(255,0,0,0.1)", padding = "10px", border = "1px solid gray", @text { "x" } }"#,
        );
        assert!(html.contains("color: rgba(255,0,0,0.1);"), "{}", html);
        assert!(html.contains("padding: 10px;"), "{}", html);
        assert!(html.contains("border: 1px solid gray;"), "{}", html);
    }

    #[test]
    fn heading_close_tag_newline() {
        let html = render_src(r#"@page { title = "T" } @h1 { "H" }"#);
        assert!(html.contains("</h1>\n"), "{}", html);
        assert!(!html.contains("\\n"));
    }

    #[test]
    fn sourcemap_lookup() {
        let src = "@page { title = \"T\" }\n@section {\n  @paragraph { \"x\" }\n}\n";
        let mut lx = Lexer::new(src);
        let toks = lx.tokenize_spanned().unwrap();
        let ast = Parser::new_with_spans(toks).parse().unwrap();
        let (html, map) = Renderer::render_with_sourcemap(&ast, "a.fdom");
        assert_eq!(map.version, 1);
        let sec_pos = html.find("<section").unwrap();
        let (mut line, mut col) = (1usize, 1usize);
        for ch in html[..sec_pos].chars() {
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        let orig = map
            .lookup_generated(line, col)
            .expect("mapping for section");
        assert_eq!(orig.name.as_deref(), Some("section"));
        assert_eq!(orig.line, 2);
    }
}
