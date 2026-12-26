//! Load import rules in source order. Each sheet has its own base URL.
//! Keep imported resources within the existing document access policy.
use crate::{fonts::WebFonts, job::Job, net, page::Tab};
use catpaw_style::{MediaQueryList, StyleEngine, StyleOptions};
use cssparser::{Parser, Token};
use url::Url;

pub struct Sheets<'a> {
    pub tab: &'a Tab,
    pub job: &'a Job,
    pub options: &'a StyleOptions,
    pub styles: &'a mut StyleEngine,
    pub fonts: &'a mut WebFonts,
    pub imports: usize,
}

fn imports(css: &str, base: &Url, opts: &StyleOptions) -> Vec<Url> {
    let mut result = Vec::new();
    if !css.contains('@') {
        return result;
    }
    let mut p = Parser::new(css);
    while let Ok(Token::AtKeyword(at)) = p.next() {
        let charset = at.eq_ignore_ascii_case("charset");
        if !charset && !at.eq_ignore_ascii_case("import") {
            break;
        }
        let Ok(value) = p.expect_url_or_string() else {
            break;
        };
        let start = p.position();
        while let Ok(t) = p.next() {
            if matches!(t, Token::Semicolon) {
                break;
            }
        }
        let media = p.slice_from(start).trim_end_matches(';').trim();
        if !charset
            && (media.is_empty() || MediaQueryList::parse(media).matches(opts))
            && let Ok(u) = base.join(&value)
        {
            result.push(u);
            if result.len() >= 32 {
                break;
            }
        }
    }
    result
}

impl Sheets<'_> {
    pub fn add(&mut self, css: &str, base: &Url, stack: &mut Vec<Url>) {
        self.add_decoded(css, base, stack, self.tab.encoding);
    }

    pub fn external(&mut self, asset: &net::Asset, stack: &mut Vec<Url>, environment: &str) {
        let (text, charset) =
            catpaw_web::decode_css(&asset.bytes, asset.mime.as_deref(), environment);
        self.add_decoded(&text, &asset.url, stack, charset);
    }

    fn add_decoded(&mut self, css: &str, base: &Url, stack: &mut Vec<Url>, charset: &str) {
        // An XHTML raw-text element parsed by the HTML front end retains
        // the outer CDATA delimiters in its text node.
        let trimmed = css.trim();
        let css = trimmed
            .strip_prefix("<![CDATA[")
            .and_then(|s| s.strip_suffix("]]>"))
            .unwrap_or(css);
        if self.imports < 32 && stack.len() < 8 && css.contains('@') {
            for url in imports(css, base, self.options) {
                if self.imports >= 32 {
                    break;
                }
                if url == *base
                    || stack.contains(&url)
                    || !crate::fonts::resource_allowed(self.tab, &url)
                {
                    continue;
                }
                let mut options = self.tab.options.clone();
                options.net.max_redirects = 0;
                options.net.max_decoded_bytes = 2 * 1024 * 1024;
                options.net.max_response_bytes = 2 * 1024 * 1024;
                self.imports += 1;
                if let Ok(b) =
                    net::asset_response(&options, self.job, &url, self.tab.folder.as_deref())
                    && b.bytes.len() <= 2 * 1024 * 1024
                {
                    stack.push(base.clone());
                    self.external(&b, stack, charset);
                    stack.pop();
                }
            }
        }
        self.fonts.stylesheet(css, base, self.options);
        self.styles
            .add_author_stylesheet_at(&crate::capture::font_fallback(css), base);
    }
}
