//! Documentation generator (fdom v1.1): renders the element registry to a
//! standalone HTML reference page or a Markdown reference. Pure functions
//! of the registry, so generated docs always match the shipped elements.

use crate::registry::{ElementInfo, ELEMENTS};

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sorted_elements() -> Vec<&'static ElementInfo> {
    let mut v: Vec<&ElementInfo> = ELEMENTS.iter().collect();
    v.sort_by(|a, b| a.name.cmp(b.name));
    v
}

/// Standalone HTML reference for every registered element.
pub fn generate_html_reference() -> String {
    let mut out = String::from("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>.fdom Element Reference</title>\n<style>body{font-family:sans-serif;max-width:900px;margin:2em auto;padding:0 1em}code{background:#eee;padding:1px 4px}pre{background:#eee;padding:10px;overflow:auto}</style>\n</head>\n<body>\n<h1>.fdom Element Reference</h1>\n<p>Generated from the fdom element registry (crate version ");
    out.push_str(crate::VERSION);
    out.push_str("). Elements @h1-@h6 are aliases of @heading.</p>\n<nav><ul>\n");
    for e in sorted_elements() {
        out.push_str(&format!(
            "<li><a href=\"#e-{0}\">@{0}</a></li>\n",
            escape(e.name)
        ));
    }
    out.push_str("</ul></nav>\n");
    for e in sorted_elements() {
        out.push_str(&format!(
            "<section id=\"e-{}\">\n<h2>@{} &rarr; {}</h2>\n<p>{}</p>\n",
            escape(e.name),
            escape(e.name),
            escape(e.html),
            escape(e.description)
        ));
        if e.attributes.is_empty() {
            out.push_str("<p><strong>Attributes:</strong> none</p>\n");
        } else {
            out.push_str("<p><strong>Attributes:</strong> ");
            for (i, a) in e.attributes.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("<code>{}</code>", escape(a)));
            }
            out.push_str("</p>\n");
        }
        out.push_str(&format!(
            "<pre><code>{}</code></pre>\n</section>\n",
            escape(e.example)
        ));
    }
    out.push_str("</body>\n</html>");
    out
}

/// Markdown reference for every registered element.
pub fn generate_markdown_reference() -> String {
    let mut out = String::from(
        "# .fdom Element Reference\n\nGenerated from the fdom element registry (crate version ",
    );
    out.push_str(crate::VERSION);
    out.push_str("). Elements @h1-@h6 are aliases of @heading.\n");
    for e in sorted_elements() {
        out.push_str(&format!(
            "\n## @{}\n\n{}\n\n- HTML: `{}`\n",
            e.name, e.description, e.html
        ));
        if e.attributes.is_empty() {
            out.push_str("- Attributes: none\n");
        } else {
            out.push_str(&format!(
                "- Attributes: {}\n",
                e.attributes
                    .iter()
                    .map(|a| format!("`{}`", a))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        out.push_str(&format!("\n```fdom\n{}\n```\n", e.example));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn docs_cover_registry() {
        let html = generate_html_reference();
        let md = generate_markdown_reference();
        for e in ELEMENTS {
            assert!(
                html.contains(&format!(">@{} ", e.name))
                    || html.contains(&format!("id=\"e-{}\"", e.name)),
                "html missing {}",
                e.name
            );
            assert!(
                md.contains(&format!("## @{}", e.name)),
                "md missing {}",
                e.name
            );
        }
        assert!(html.contains("fdom-grid") || html.contains("@grid"));
        assert!(html.contains(crate::VERSION));
        // Examples in generated docs are escaped, never raw elements.
        assert!(!html.contains("<pre>@page"));
    }
    #[test]
    fn docs_sorted() {
        let md = generate_markdown_reference();
        let pos = |n: &str| md.find(&format!("## @{}", n)).unwrap();
        assert!(pos("aside") < pos("box"));
        assert!(pos("grid") < pos("header"));
    }
}
