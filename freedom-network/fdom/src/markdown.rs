//! Markdown escape syntax (fdom v2.0): a safe, allocation-light subset.
//!
//! Supported blocks: ATX headings (`#`..`######`), unordered (`-`/`*`) and
//! ordered lists, fenced code blocks (```` ``` ````), blockquotes (`>`), and
//! paragraphs. Supported inline: `**strong**`, `*emphasis*`, backtick code,
//! and `[text](url)` links restricted by the same safe-href policy as
//! `@link`. A backslash before `` \ ` * _ { } [ ] ( ) # + - . ! `` escapes
//! that character literally. All source text is HTML-escaped, so raw HTML
//! in Markdown input is inert.

/// Render Markdown source to safe HTML.
pub fn render_markdown(source: &str) -> String {
    let mut out = String::new();
    let mut lines = source.lines().peekable();
    let mut para: Vec<&str> = Vec::new();
    let flush_para = |out: &mut String, para: &mut Vec<&str>| {
        if !para.is_empty() {
            let joined = para.join("\n");
            out.push_str(&format!("<p>{}</p>\n", render_inline(joined.trim())));
            para.clear();
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush_para(&mut out, &mut para);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("```") {
            flush_para(&mut out, &mut para);
            let mut code = String::new();
            let lang = rest.trim();
            for l in lines.by_ref() {
                if l.trim() == "```" {
                    break;
                }
                code.push_str(l);
                code.push('\n');
            }
            if lang.is_empty() {
                out.push_str(&format!("<pre><code>{}</code></pre>\n", escape(&code)));
            } else {
                out.push_str(&format!(
                    "<pre><code class=\"language-{}\">{}</code></pre>\n",
                    escape(lang),
                    escape(&code)
                ));
            }
            continue;
        }
        if let Some(level) = heading_level(trimmed) {
            flush_para(&mut out, &mut para);
            let text = trimmed[level..].trim_start_matches('#').trim();
            out.push_str(&format!("<h{0}>{1}</h{0}>\n", level, render_inline(text)));
            continue;
        }
        if let Some(item) = unordered_item(trimmed) {
            flush_para(&mut out, &mut para);
            out.push_str("<ul>\n");
            out.push_str(&format!("<li>{}</li>\n", render_inline(item)));
            while let Some(n) = lines.peek() {
                if let Some(it) = unordered_item(n.trim()) {
                    lines.next();
                    out.push_str(&format!("<li>{}</li>\n", render_inline(it)));
                } else {
                    break;
                }
            }
            out.push_str("</ul>\n");
            continue;
        }
        if let Some(item) = ordered_item(trimmed) {
            flush_para(&mut out, &mut para);
            out.push_str("<ol>\n");
            out.push_str(&format!("<li>{}</li>\n", render_inline(item)));
            while let Some(n) = lines.peek() {
                if let Some(it) = ordered_item(n.trim()) {
                    lines.next();
                    out.push_str(&format!("<li>{}</li>\n", render_inline(it)));
                } else {
                    break;
                }
            }
            out.push_str("</ol>\n");
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            flush_para(&mut out, &mut para);
            let mut quote = vec![rest.trim_start()];
            while let Some(n) = lines.peek() {
                if let Some(r) = n.trim().strip_prefix('>') {
                    lines.next();
                    quote.push(r.trim_start());
                } else {
                    break;
                }
            }
            out.push_str(&format!(
                "<blockquote><p>{}</p></blockquote>\n",
                render_inline(&quote.join(" "))
            ));
            continue;
        }
        para.push(line);
    }
    flush_para(&mut out, &mut para);
    out
}

fn heading_level(trimmed: &str) -> Option<usize> {
    let n = trimmed.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&n) && trimmed[n..].starts_with(' ') {
        Some(n)
    } else {
        None
    }
}
fn unordered_item(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
}
fn ordered_item(trimmed: &str) -> Option<&str> {
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    trimmed[digits.len()..].strip_prefix(". ")
}

/// Inline rendering with escaping. Backslash escapes literal punctuation.
pub fn render_inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    let escapable = [
        '\\', '`', '*', '_', '{', '}', '[', ']', '(', ')', '#', '+', '-', '.', '!',
    ];
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() && escapable.contains(&chars[i + 1]) {
            push_escape_char(chars[i + 1], &mut out);
            i += 2;
            continue;
        }
        if c == '`' {
            if let Some(end) = find_char(&chars, i + 1, '`') {
                let code: String = chars[i + 1..end].iter().collect();
                out.push_str(&format!("<code>{}</code>", escape(&code)));
                i = end + 1;
                continue;
            }
        }
        if c == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_seq(&chars, i + 2, &['*', '*']) {
                let inner: String = chars[i + 2..end].iter().collect();
                out.push_str(&format!("<strong>{}</strong>", render_inline(&inner)));
                i = end + 2;
                continue;
            }
        }
        if c == '*' || c == '_' {
            if let Some(end) = find_char(&chars, i + 1, c) {
                if end > i + 1 {
                    let inner: String = chars[i + 1..end].iter().collect();
                    out.push_str(&format!("<em>{}</em>", render_inline(&inner)));
                    i = end + 1;
                    continue;
                }
            }
        }
        if c == '[' {
            if let Some(close) = find_char(&chars, i + 1, ']') {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(pclose) = find_char(&chars, close + 2, ')') {
                        let label: String = chars[i + 1..close].iter().collect();
                        let url: String = chars[close + 2..pclose].iter().collect();
                        let url = if crate::renderer::is_unsafe_href(&url) {
                            "#".to_string()
                        } else {
                            url
                        };
                        out.push_str(&format!(
                            "<a href=\"{}\">{}</a>",
                            escape(&url),
                            escape(&label)
                        ));
                        i = pclose + 1;
                        continue;
                    }
                }
            }
        }
        push_escape_char(c, &mut out);
        i += 1;
    }
    out
}

fn find_char(chars: &[char], from: usize, target: char) -> Option<usize> {
    (from..chars.len()).find(|&i| chars[i] == target)
}
fn find_seq(chars: &[char], from: usize, seq: &[char]) -> Option<usize> {
    (from..chars.len().saturating_sub(seq.len() - 1)).find(|&i| &chars[i..i + seq.len()] == seq)
}

fn push_escape_char(c: char, out: &mut String) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        _ => out.push(c),
    }
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        push_escape_char(c, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_and_inline() {
        let md = "# Title\n\nPara with **bold** and *it* and `code`.\n\n- one\n- two\n\n1. first\n2. second\n\n> quoted\n";
        let html = render_markdown(md);
        assert!(html.contains("<h1>Title</h1>"), "{}", html);
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<em>it</em>"));
        assert!(html.contains("<code>code</code>"));
        assert!(html.contains("<ul>") && html.contains("<li>one</li>"));
        assert!(html.contains("<ol>") && html.contains("<li>first</li>"));
        assert!(html.contains("<blockquote><p>quoted</p></blockquote>"));
    }
    #[test]
    fn escapes_and_safe_links() {
        let html = render_markdown(
            r"Escaped \*star\* and <script>x</script> [ok](page.fdom) [bad](javascript:evil)",
        );
        assert!(html.contains("*star*"), "{}", html);
        assert!(html.contains("&lt;script&gt;"), "{}", html);
        assert!(html.contains("href=\"page.fdom\""));
        assert!(html.contains("href=\"#\""), "{}", html);
        assert!(!html.contains("javascript:"));
    }
    #[test]
    fn fenced_code() {
        let html = render_markdown("```rust\nlet x = 1 < 2;\n```");
        assert!(html.contains("language-rust"));
        assert!(html.contains("1 &lt; 2"));
    }
}
