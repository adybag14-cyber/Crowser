//! The URL of a hyperlink element, piece by piece: `a.pathname` and the
//! like (<https://html.spec.whatwg.org/multipage/#api-for-a-and-area-elements>).
//!
//! The `href` attribute is the only state: each read resolves it against
//! the element's document, and each write puts the edited URL back.

use catpaw_dom::NodeId;
use catpaw_js::Fallible;
use url::Url;

use crate::generated as web;
use crate::page::Cx;
use crate::{Web, element, node};

pub(crate) fn document_encoding(cx: &Cx<'_>) -> &'static encoding_rs::Encoding {
    encoding_rs::Encoding::for_label(cx.page.document_state.borrow().charset.as_bytes())
        .unwrap_or(encoding_rs::UTF_8)
        .output_encoding()
}

// The URL standard encodes numeric references only when the encoder cannot
// represent a scalar. Do not rewrite literal ampersands or existing escapes.
fn query_bytes(text: &str, encoding: &'static encoding_rs::Encoding) -> Vec<u8> {
    use encoding_rs::EncoderResult;
    let mut encoder = encoding.new_encoder();
    let mut out = Vec::with_capacity(text.len());
    let mut remaining = text;
    let mut buffer = [0; 1024];
    loop {
        let (result, read, written) =
            encoder.encode_from_utf8_without_replacement(remaining, &mut buffer, true);
        out.extend_from_slice(&buffer[..written]);
        remaining = &remaining[read..];
        match result {
            EncoderResult::Unmappable(c) => {
                out.extend_from_slice(format!("%26%23{}%3B", u32::from(c)).as_bytes());
            }
            EncoderResult::OutputFull => {}
            EncoderResult::InputEmpty => return out,
        }
    }
}

pub(crate) fn resolve(
    base: &Url,
    href: &str,
    encoding: &'static encoding_rs::Encoding,
) -> Option<Url> {
    if encoding == encoding_rs::UTF_8 || !href.contains('?') {
        return base.join(href.trim_matches(|c: char| c <= ' ')).ok();
    }
    Url::options()
        .base_url(Some(base))
        .encoding_override(Some(&|s| std::borrow::Cow::Owned(query_bytes(s, encoding))))
        .parse(href.trim_matches(|c: char| c <= ' '))
        .ok()
}

/// The URL an element's `href` attribute resolves to, if it does.
fn link_url(cx: &Cx<'_>, element: NodeId) -> Option<Url> {
    let href = element::get_attr(cx, element, "href")?;
    resolve(&node::base_url(cx, element)?, &href, document_encoding(cx))
}

fn read(cx: &Cx<'_>, element: NodeId, part: impl FnOnce(&Url) -> &str) -> Fallible<String> {
    node::check(cx, element)?;
    Ok(link_url(cx, element).map_or_else(String::new, |url| part(&url).to_string()))
}

/// Edits the element's URL and writes it back. Without a URL there is
/// nothing to edit.
fn edit(cx: &mut Cx<'_>, element: NodeId, change: impl FnOnce(&mut Url)) -> Fallible<()> {
    node::check(cx, element)?;
    let Some(mut url) = link_url(cx, element) else {
        return Ok(());
    };
    change(&mut url);
    element::set_attr(cx, element, "href", url.to_string())
}

impl web::HyperlinkElementUtilsImpl for Web {
    fn origin(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(link_url(cx, this).map_or_else(String::new, |url| url::quirks::origin(&url)))
    }

    fn protocol(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(link_url(cx, this).map_or_else(
            || ":".to_string(),
            |url| url::quirks::protocol(&url).to_string(),
        ))
    }

    fn set_protocol(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_protocol(url, &value);
        })
    }

    fn username(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::username)
    }

    fn set_username(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_username(url, &value);
        })
    }

    fn password(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::password)
    }

    fn set_password(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_password(url, &value);
        })
    }

    fn host(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::host)
    }

    fn set_host(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_host(url, &value);
        })
    }

    fn hostname(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::hostname)
    }

    fn set_hostname(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_hostname(url, &value);
        })
    }

    fn port(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::port)
    }

    fn set_port(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| {
            let _ = url::quirks::set_port(url, &value);
        })
    }

    fn pathname(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::pathname)
    }

    fn set_pathname(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| url::quirks::set_pathname(url, &value))
    }

    fn search(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::search)
    }

    fn set_search(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        let encoding = document_encoding(cx);
        edit(cx, this, |url| {
            if encoding == encoding_rs::UTF_8
                || value.is_empty()
                || !matches!(url.scheme(), "http" | "https" | "ftp" | "file")
            {
                url::quirks::set_search(url, &value);
                return;
            }
            let text = value.strip_prefix('?').unwrap_or(&value);
            let bytes = query_bytes(&text.replace(['\t', '\n', '\r'], ""), encoding);
            let mut escaped = String::new();
            for b in bytes {
                if b.is_ascii() && b != b'#' {
                    escaped.push(char::from(b))
                } else {
                    escaped.push_str(&format!("%{b:02X}"))
                }
            }
            url.set_query(Some(&escaped));
        })
    }

    fn hash(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        read(cx, this, url::quirks::hash)
    }

    fn set_hash(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        edit(cx, this, |url| url::quirks::set_hash(url, &value))
    }
}
