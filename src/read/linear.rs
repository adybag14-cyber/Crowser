//! Serialize a passive, explicitly balanced HTML document in one pass.
//! This narrower grammar has no foster parenting, adoption agency,
//! raw text, character references or other tree repair. On ambiguity
//! abandon the buffer and let the regular HTML tree builder take over.
//! No output is committed until the entire document has been checked.

fn space(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\t' | 12)
}

fn skip_space(bytes: &[u8], at: &mut usize) {
    while bytes.get(*at).is_some_and(|&b| space(b)) {
        *at += 1
    }
}

/// Parse and normalize a start tag. Attribute names are unique within
/// the tag. Quotes, character references and Unicode outside the simple
/// grammar all go to the full parser when they need escaping.
fn start<'a>(source: &'a str, pos: &mut usize, out: &mut String) -> Option<&'a str> {
    let bytes = source.as_bytes();
    if *bytes.get(*pos)? != b'<' {
        return None;
    }
    *pos += 1;
    let from = *pos;
    while bytes.get(*pos)?.is_ascii_alphanumeric() {
        *pos += 1
    }
    let name = &source[from..*pos];
    if name.is_empty() || name.bytes().any(|c| c.is_ascii_uppercase()) {
        return None;
    }
    out.push('<');
    out.push_str(name);
    let mut seen = [""; 16];
    let mut count = 0;
    loop {
        if *bytes.get(*pos)? == b'>' {
            *pos += 1;
            out.push('>');
            return Some(name);
        }
        if !space(*bytes.get(*pos)?) {
            return None;
        }
        skip_space(bytes, pos);
        if *bytes.get(*pos)? == b'>' {
            continue;
        }
        let key = *pos;
        while matches!(*bytes.get(*pos)?,b'a'..=b'z'|b'0'..=b'9'|b'-'|b'_'|b':') {
            *pos += 1
        }
        let attribute = &source[key..*pos];
        if attribute.is_empty()
            || attribute.starts_with("on")
            || attribute == "is"
            || count == seen.len()
            || seen[..count].contains(&attribute)
        {
            return None;
        }
        seen[count] = attribute;
        count += 1;
        out.push(' ');
        out.push_str(attribute);
        out.push_str("=\"");
        let saved = *pos;
        skip_space(bytes, pos);
        if *bytes.get(*pos)? == b'=' {
            *pos += 1;
            skip_space(bytes, pos);
            let quote = *bytes.get(*pos)?;
            if !matches!(quote, b'\'' | b'"') {
                return None;
            }
            *pos += 1;
            let begin = *pos;
            let end = source[begin..].find(char::from(quote))? + begin;
            let value = &source[begin..end];
            if quote == b'\'' && value.contains('"') {
                return None;
            }
            out.push_str(value);
            *pos = end + 1;
        } else {
            *pos = saved;
        }
        out.push('"');
    }
}

fn opens(input: &str, name: &str) -> bool {
    input
        .strip_prefix('<')
        .and_then(|s| s.strip_prefix(name))
        .and_then(|s| s.as_bytes().first())
        .is_some_and(|&b| b == b'>' || space(b))
}

fn text(s: &str) -> bool {
    !s.contains(['<', '>'])
}

pub(crate) fn serialize(source: &str) -> Option<(String, &str)> {
    if source.is_empty()
        || source.len() > 4 * 1024 * 1024
        || source.contains(['&', '\0', '\r', '\u{a0}'])
        || source.starts_with('\u{feff}')
    {
        return None;
    }
    let mut pos = 0;
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len() + 64);
    skip_space(bytes, &mut pos);
    const DOCTYPE: &str = "<!DOCTYPE html>";
    if source
        .get(pos..pos + DOCTYPE.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(DOCTYPE))
    {
        out.push_str(DOCTYPE);
        pos += DOCTYPE.len();
        skip_space(bytes, &mut pos);
    }
    let explicit_html = opens(&source[pos..], "html");
    if explicit_html {
        start(source, &mut pos, &mut out)?;
        skip_space(bytes, &mut pos)
    } else {
        out.push_str("<html>");
    }
    let explicit_head = opens(&source[pos..], "head");
    if explicit_head {
        start(source, &mut pos, &mut out)?;
    } else {
        out.push_str("<head>")
    }
    let mut title = "";
    if opens(&source[pos..], "title") {
        start(source, &mut pos, &mut out)?;
        let end = source[pos..].find("</title>")? + pos;
        title = &source[pos..end];
        if !text(title) {
            return None;
        }
        out.push_str(title);
        out.push_str("</title>");
        pos = end + 8;
    }
    if explicit_head {
        source[pos..].strip_prefix("</head>")?;
        pos += 7;
    }
    out.push_str("</head>");
    if bytes.get(pos).is_some_and(|&b| space(b)) {
        return None;
    }
    let explicit_body = opens(&source[pos..], "body");
    if explicit_body {
        start(source, &mut pos, &mut out)?;
    } else {
        out.push_str("<body>");
    }
    let mut stack = [""; 96];
    let mut depth = 0usize;
    let mut anchors = 0;
    let mut phrasing = 0;
    while pos < bytes.len() {
        let input = &source[pos..];
        if input.starts_with("</") {
            if depth == 0 {
                break;
            }
            let end = input.find('>')?;
            let name = input.get(2..end)?;
            if name != stack[depth - 1] {
                return None;
            }
            depth -= 1;
            if depth < phrasing {
                phrasing = 0
            }
            if name == "a" {
                anchors -= 1;
            }
            out.push_str(&input[..=end]);
            pos += end + 1;
            continue;
        }
        if !input.starts_with('<') {
            let end = input.find('<').unwrap_or(input.len());
            let raw = &input[..end];
            if !text(raw) {
                return None;
            }
            out.push_str(raw);
            pos += end;
            continue;
        }
        let name = start(source, &mut pos, &mut out)?;
        let parent = depth.checked_sub(1).map(|i| stack[i]);
        let inline = match name {
            "section" | "article" | "div" | "main" | "header" | "footer" | "nav" | "aside"
            | "figure" | "figcaption" | "blockquote" | "ul" | "ol" | "address" | "search" => false,
            "li" if matches!(parent, Some("ul" | "ol")) => false,
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if phrasing == 0 => true,
            "a" if anchors == 0 => {
                anchors = 1;
                true
            }
            "span" | "time" | "em" | "b" | "i" | "strong" | "code" | "var" | "samp" | "kbd"
            | "mark" | "small" | "s" | "u" | "sup" | "sub" | "q" | "abbr" | "bdi" | "bdo"
            | "dfn" | "cite" | "data" => true,
            "br" | "wbr" | "img" => continue,
            "hr" if phrasing == 0 => continue,
            _ => return None,
        };
        if (!inline && phrasing != 0) || depth == stack.len() {
            return None;
        }
        if inline && phrasing == 0 {
            phrasing = depth + 1
        }
        stack[depth] = name;
        depth += 1;
    }
    if depth != 0 {
        return None;
    }
    if explicit_body {
        source[pos..].strip_prefix("</body>")?;
        pos += 7;
    }
    if explicit_html {
        source[pos..].strip_prefix("</html>")?;
        pos += 7;
    }
    if pos != source.len() {
        return None;
    }
    out.push_str("</body></html>");
    Some((out, title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use catpaw_dom::{parse_html, to_html};

    fn differential(source: &str) -> bool {
        let Some((actual, title)) = serialize(source) else {
            return false;
        };
        let d = parse_html(source, &Default::default()).dom;
        assert_eq!(actual, to_html(&d, d.document(), true), "{source}");
        assert_eq!(super::super::collapse(title), super::super::title(&d));
        true
    }

    #[test]
    fn balanced_documents_match_the_full_tree_builder() {
        for head in [
            "",
            "<!DOCTYPE html>",
            "<title>Guide</title>",
            "<!doctype html><title>  A\t name </title>",
            "<head></head>",
        ] {
            for body in [
                "<article><h2>Title</h2>Text</article>",
                "<p>Cat <em>and</em> dog</p>",
                "<div data-name='étude' hidden>茶</div>",
                "<main><ol><li>1</li><li>2</li></ol></main>",
                "<p><a href='/foo'><b>Text</b></a></p>",
                "<header><img alt='pin' src='a.png'></header>",
                "<br>",
                "Hi",
                "",
            ] {
                let source = format!("{head}{body}");
                if !source.is_empty() {
                    assert!(differential(&source), "{source}")
                }
            }
        }
        assert!(differential(
            "<html lang='en'><head><title>Words</title></head><body id='top'><hr>Text</body></html>"
        ));
        for outer in [
            "p", "strong", "li", "ul", "a", "div", "header", "span", "section", "h1", "h2", "bdi",
            "article",
        ] {
            for inner in [
                "p", "li", "a", "h1", "div", "b", "u", "ol", "body", "html", "title",
            ] {
                differential(&format!("<{outer}><{inner}>text</{inner}></{outer}>"));
            }
        }
    }

    #[test]
    fn ambiguous_or_active_html_falls_back_without_partial_output() {
        for source in [
            "<p>a<p>b",
            "<a><a></a></a>",
            "<p><section></section></p>",
            "<p id='x' id='y'>ok</p>",
            "<img src='ok' onerror='run()'>",
            "<script>alert(1)</script>",
            "<script/>",
            "<div>a&amp;b</div>",
            "<p>a\u{a0}b</p>",
            "<p>x\ry</p>",
            "<main>bad",
            "<table><div>foster</div></table>",
            "<svg><path/></svg>",
            "<title></title><iframe></iframe>",
            "<meta http-equiv='refresh' content='0'>",
            "<p a='b\"c'>",
            "<a href='broken>",
            "<div / >",
            "<p></p>\0",
            "<p></p>!<",
            "<div><b></div></b>",
        ] {
            assert!(serialize(source).is_none(), "{source}");
        }
    }
}
