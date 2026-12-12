//! Element registry (fdom v1.1): single source of truth for the extended
//! element library. Used by validation (unknown-element warnings) and by
//! the documentation generator (`docs` module).

/// Normalize a tag as written in source (`@Link`, `link`, `@h1`) to the
/// canonical lowercase, `@`-less form.
pub fn normalize_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('@').to_lowercase()
}

#[derive(Debug, Clone, Copy)]
pub struct ElementInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub html: &'static str,
    pub attributes: &'static [&'static str],
    pub example: &'static str,
}

pub const ELEMENTS: &[ElementInfo] = &[
    ElementInfo { name: "page", description: "Document metadata block (@page); required title, optional author/description/lang/theme/dir.", html: "(document <head>)", attributes: &["title", "author", "description", "lang", "dir", "theme"], example: "@page {\n  title = \"My Site\",\n  lang = \"en\",\n  theme = \"dark\"\n}" },
    ElementInfo { name: "header", description: "Page/navigation header.", html: "<header>", attributes: &[], example: "@header { @heading { \"Site\" } }" },
    ElementInfo { name: "nav", description: "Navigation links container.", html: "<nav>", attributes: &[], example: "@nav { @link { href = \"index.fdom\", text = \"Home\" } }" },
    ElementInfo { name: "section", description: "Main content sectioning container.", html: "<section>", attributes: &[], example: "@section { @paragraph { \"Body\" } }" },
    ElementInfo { name: "aside", description: "Supplementary/sidebar content.", html: "<aside>", attributes: &[], example: "@aside { @heading { \"Links\" } }" },
    ElementInfo { name: "footer", description: "Page footer.", html: "<footer>", attributes: &[], example: "@footer { @paragraph { \"(c) 2026\" } }" },
    ElementInfo { name: "heading", description: "Heading; @h1-@h6 pick the level (@heading = h2).", html: "<h1>-<h6>", attributes: &["font-size", "color", "align"], example: "@h1 { \"Title\" }" },
    ElementInfo { name: "paragraph", description: "Paragraph of text.", html: "<p>", attributes: &["color", "background", "align", "font-size", "font-weight"], example: "@paragraph { \"Hello\" }" },
    ElementInfo { name: "text", description: "Inline text without a block wrapper.", html: "(text)", attributes: &["lang"], example: "@text { \"word\" }" },
    ElementInfo { name: "span", description: "Inline generic container.", html: "<span>", attributes: &["class", "color"], example: "@span { \"x\" }" },
    ElementInfo { name: "strong", description: "Strong importance inline text.", html: "<strong>", attributes: &[], example: "@strong { \"bold\" }" },
    ElementInfo { name: "emphasis", description: "Emphasized inline text.", html: "<em>", attributes: &[], example: "@emphasis { \"italic\" }" },
    ElementInfo { name: "quote", description: "Block quotation.", html: "<blockquote>", attributes: &[], example: "@quote { \"Words.\" }" },
    ElementInfo { name: "code", description: "Code block (escaped, preformatted).", html: "<pre><code>", attributes: &[], example: "@code { \"fn main() {}\" }" },
    ElementInfo { name: "pre", description: "Preformatted text block.", html: "<pre>", attributes: &[], example: "@pre { \"raw  text\" }" },
    ElementInfo { name: "list", description: "Unordered list; string children become items.", html: "<ul><li>", attributes: &[], example: "@list { \"One\", \"Two\" }" },
    ElementInfo { name: "ordered", description: "Numbered list.", html: "<ol><li>", attributes: &[], example: "@ordered { \"First\" }" },
    ElementInfo { name: "dictionary", description: "Definition list via term=/definition= attributes or @term/@definition children.", html: "<dl><dt><dd>", attributes: &["term", "definition"], example: "@dictionary { term = \"Freedom\", definition = \"Being free.\" }" },
    ElementInfo { name: "term", description: "Definition term inside @dictionary.", html: "<dt>", attributes: &[], example: "@term { \"Freedom\" }" },
    ElementInfo { name: "definition", description: "Definition description inside @dictionary.", html: "<dd>", attributes: &[], example: "@definition { \"Being free.\" }" },
    ElementInfo { name: "link", description: "Hyperlink. href must be relative, a .freedom path, or https://.", html: "<a href>", attributes: &["href", "text", "title"], example: "@link { href = \"about.fdom\", text = \"About\" }" },
    ElementInfo { name: "image", description: "Image; alt text required for accessibility.", html: "<img>", attributes: &["src", "alt", "width", "height"], example: "@image { src = \"hero.png\", alt = \"Hero\", width = 600 }" },
    ElementInfo { name: "video", description: "Video player (no auto-download beyond explicit src).", html: "<video>", attributes: &["src", "controls", "width", "height"], example: "@video { src = \"m.mp4\", controls = true }" },
    ElementInfo { name: "audio", description: "Audio player.", html: "<audio>", attributes: &["src", "controls"], example: "@audio { src = \"s.mp3\", controls = true }" },
    ElementInfo { name: "table", description: "Table container.", html: "<table>", attributes: &[], example: "@table { @row { @cell { \"A\" } } }" },
    ElementInfo { name: "row", description: "Table row.", html: "<tr>", attributes: &[], example: "@row { @cell { \"A\" } }" },
    ElementInfo { name: "cell", description: "Table cell; header = true renders <th>.", html: "<td>/<th>", attributes: &["header"], example: "@cell { header = true, \"H\" }" },
    ElementInfo { name: "form", description: "Static form display (submit only to a Freedom handler). method is get/post.", html: "<form>", attributes: &["target", "method"], example: "@form { target = \"go.fdom\", method = \"post\", @button { text = \"Send\" } }" },
    ElementInfo { name: "field", description: "Form field (input, or textarea/select via type).", html: "<input>", attributes: &["type", "name", "placeholder", "value"], example: "@field { type = \"text\", name = \"user\" }" },
    ElementInfo { name: "button", description: "Button; text attribute or children label it.", html: "<button>", attributes: &["text", "type"], example: "@button { text = \"Submit\" }" },
    ElementInfo { name: "box", description: "Generic styled container (alias @div).", html: "<div>", attributes: &["class", "color", "background", "padding", "margin", "border"], example: "@box { class = \"note\", @text { \"Hi\" } }" },
    ElementInfo { name: "div", description: "Generic container (alias of @box).", html: "<div>", attributes: &["class"], example: "@div { @paragraph { \"x\" } }" },
    ElementInfo { name: "card", description: "Pre-styled card container; title attribute becomes a heading.", html: "<article>", attributes: &["title", "class"], example: "@card { title = \"T\", @paragraph { \"Body\" } }" },
    ElementInfo { name: "meta", description: "Metadata emitted as <meta name content> tags.", html: "<meta>", attributes: &["keywords", "robots", "description", "author"], example: "@meta { keywords = \"freedom, privacy\" }" },
    ElementInfo { name: "data", description: "Embedded structured data, rendered inert in <template>.", html: "<template>", attributes: &["format", "content"], example: "@data { format = \"json\", content = \"{}\" }" },
    ElementInfo { name: "comment", description: "Comment; never rendered.", html: "(none)", attributes: &[], example: "@comment { \"draft\" }" },
    ElementInfo { name: "grid", description: "CSS Grid container (v2.0). columns = number or template string; rows/gap similar.", html: "<div class=fdom-grid>", attributes: &["columns", "rows", "gap", "class"], example: "@grid { columns = 3, gap = \"12px\", @card { @text { \"A\" } } }" },
    ElementInfo { name: "grid-item", description: "Grid child; span/column-span/row-span placement (v2.0).", html: "<div>", attributes: &["span", "column-span", "row-span"], example: "@grid-item { span = 2, @text { \"Wide\" } }" },
    ElementInfo { name: "markdown", description: "Markdown block (v2.0): headings, lists, emphasis, code, safe links; backslash escapes Markdown.", html: "(converted blocks)", attributes: &[], example: "@markdown { \"## Hi\\n**bold**\" }" },
    ElementInfo { name: "details", description: "Native collapsible block (limited interaction, no script).", html: "<details>", attributes: &["open", "title"], example: "@details { title = \"More\", @paragraph { \"Hidden\" } }" },
    ElementInfo { name: "summary", description: "Summary label for @details.", html: "<summary>", attributes: &[], example: "@summary { \"More\" }" },
];

pub fn lookup(tag: &str) -> Option<&'static ElementInfo> {
    let n = normalize_tag(tag);
    if n.len() == 2
        && n.starts_with('h')
        && ('1'..='6').contains(&n[1..2].chars().next().unwrap_or('0'))
    {
        return ELEMENTS.iter().find(|e| e.name == "heading");
    }
    ELEMENTS.iter().find(|e| e.name == n)
}

pub fn is_known(tag: &str) -> bool {
    lookup(tag).is_some()
}

/// All registered element names (excluding the @h1-@h6 aliases of heading).
pub fn element_names() -> Vec<&'static str> {
    ELEMENTS.iter().map(|e| e.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headings_alias() {
        assert!(is_known("@h1"));
        assert!(is_known("H6"));
        assert!(!is_known("blink"));
        assert_eq!(normalize_tag("@Link"), "link");
    }
    #[test]
    fn registry_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for e in ELEMENTS {
            assert!(seen.insert(e.name), "duplicate {}", e.name);
            assert!(!e.description.is_empty() && !e.example.is_empty());
        }
        assert!(ELEMENTS.len() >= 35);
    }
}
