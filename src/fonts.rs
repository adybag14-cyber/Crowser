//! Document-local @font-face resources for screenshot and print layout.
//! Keep downloaded bytes away from the process-wide bundled font context.
use crate::{job::Job, net, page::Tab};
use catpaw_style::{MediaQueryList, StyleOptions};
use catpaw_text::{
    Fonts,
    fontique::{Blob, FontInfoOverride, FontStyle, FontWeight},
};
use cssparser::{Delimiter, ParseError, Parser, Token};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use url::Url;

const FACE_LIMIT: usize = 16 * 1024 * 1024;
const PAGE_LIMIT: usize = 32 * 1024 * 1024;

#[derive(Default)]
struct Face {
    family: String,
    sources: Vec<Url>,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
}

fn descriptor(p: &mut Parser<'_>, face: &mut Face, base: &Url) -> Result<(), ParseError<()>> {
    let name = p.expect_ident_cloned()?;
    p.expect_colon()?;
    match name.to_ascii_lowercase().as_str() {
        "font-family" => {
            let mut family = String::new();
            while let Ok(t) = p.next() {
                let word = match t {
                    Token::Ident(s) => s,
                    Token::QuotedString(s) if family.is_empty() => s,
                    _ => return Err(ParseError::unexpected_token()),
                };
                if !family.is_empty() {
                    family.push(' ')
                }
                family.push_str(word);
            }
            if !family.is_empty() {
                face.family = family;
            }
        }
        "src" => {
            let mut sources = Vec::new();
            while !p.is_exhausted() {
                if let Ok(s) = p.try_parse(|p| p.expect_url()) {
                    if sources.len() < 8
                        && let Ok(url) = base.join(&s)
                    {
                        sources.push(url);
                    }
                } else if p.next().is_err() {
                    break;
                }
            }
            if !sources.is_empty() {
                face.sources = sources;
            }
        }
        "font-weight" => {
            let weight = match p.next()? {
                Token::Number { value, .. } if (1.0..=1000.0).contains(value) => *value,
                Token::Ident(s) if s.eq_ignore_ascii_case("bold") => 700.,
                Token::Ident(s) if s.eq_ignore_ascii_case("normal") => 400.,
                _ => return Err(ParseError::unexpected_token()),
            };
            face.weight = Some(FontWeight::new(weight));
        }
        "font-style" => {
            face.style = match p.expect_ident()?.to_ascii_lowercase().as_str() {
                "normal" => Some(FontStyle::Normal),
                "italic" => Some(FontStyle::Italic),
                "oblique" => Some(FontStyle::Oblique(None)),
                _ => None,
            };
        }
        _ => {}
    }
    while p.next().is_ok() {}
    Ok(())
}

fn scan(p: &mut Parser<'_>, base: &Url, opts: &StyleOptions, depth: usize, faces: &mut Vec<Face>) {
    while let Ok(t) = p.next() {
        let Token::AtKeyword(keyword) = t else {
            continue;
        };
        let name = keyword.to_ascii_lowercase();
        if name == "font-face" && faces.len() < 32 && p.expect_curly_bracket_block().is_ok() {
            let _ = p.parse_nested_block(|d| -> Result<(), ParseError<()>> {
                let mut face = Face::default();
                while !d.is_exhausted() {
                    let _ = d.parse_until_after(Delimiter::Semicolon, |part| {
                        descriptor(part, &mut face, base)
                    });
                }
                if !face.family.is_empty() && !face.sources.is_empty() {
                    faces.push(face)
                }
                Ok(())
            });
        } else if depth < 8 && matches!(name.as_str(), "media" | "layer" | "supports") {
            let start = p.position();
            loop {
                match p.next() {
                    Ok(Token::CurlyBracketBlock) => {
                        let condition = p.slice_from(start).trim_end_matches('{').trim();
                        let matches = match name.as_str() {
                            "media" => MediaQueryList::parse(condition).matches(opts),
                            "supports" => catpaw_style::supports::supports(condition),
                            _ => true,
                        };
                        if matches {
                            let _ = p.parse_nested_block(|d| -> Result<(), ParseError<()>> {
                                scan(d, base, opts, depth + 1, faces);
                                Ok(())
                            });
                        }
                        break;
                    }
                    Ok(Token::Semicolon) | Err(_) => break,
                    _ => {}
                }
            }
        }
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn decode(raw: Vec<u8>, limit: usize) -> Option<Vec<u8>> {
    if raw.len() > limit {
        return None;
    }
    let magic = raw.get(..4)?;
    let sfnt = if matches!(magic, b"wOFF" | b"wOF2") {
        let size = u32_at(&raw, 16)?;
        if size > limit || size < 12 || u32_at(&raw, 8)? != raw.len() {
            return None;
        }
        let tables = u16::from_be_bytes(raw.get(12..14)?.try_into().ok()?) as usize;
        if tables == 0 || tables > 256 {
            return None;
        }
        if magic == b"wOFF" {
            // Bound the inflate buffer for every table, including the sum.
            let mut total = 0usize;
            for n in 0..tables {
                total = total.checked_add(u32_at(&raw, 44 + n * 20 + 12)?)?;
                if total > size {
                    return None;
                }
            }
            wuff::decompress_woff1(&raw).ok()?
        } else {
            wuff::decompress_woff2(&raw).ok()?
        }
    } else {
        raw
    };
    if sfnt.len() > limit {
        return None;
    }
    catpaw_text::skrifa::FontRef::from_index(&sfnt, 0).ok()?;
    Some(sfnt)
}

#[derive(Default)]
pub struct WebFonts {
    faces: Vec<Face>,
}
impl WebFonts {
    pub fn stylesheet(&mut self, css: &str, base: &Url, opts: &StyleOptions) {
        if self.faces.len() < 32 && css.contains('@') {
            scan(&mut Parser::new(css), base, opts, 0, &mut self.faces);
        }
    }
    pub fn load(self, tab: &Tab, job: &Job) -> Arc<Mutex<Fonts>> {
        if self.faces.is_empty() || job.blocked("font") {
            return catpaw_text::shared_fonts();
        }
        let mut fonts = Fonts::new();
        let mut remaining = PAGE_LIMIT;
        let mut requests = 0;
        let started = Instant::now();
        let timeout = Duration::from_millis(job.timeout_ms);
        let mut opt = tab.options.clone();
        opt.net.max_redirects = 0;
        opt.net.max_decoded_bytes = FACE_LIMIT;
        opt.net.max_response_bytes = FACE_LIMIT;
        'family: for face in self.faces {
            for source in face.sources {
                if remaining == 0 || requests >= 32 || started.elapsed() >= timeout {
                    break 'family;
                }
                if !resource_allowed(tab, &source) {
                    continue;
                }
                requests += 1;
                opt.net.timeout = timeout
                    .saturating_sub(started.elapsed())
                    .max(Duration::from_millis(1));
                let Ok(raw) = net::asset(&opt, job, &source, tab.folder.as_deref()) else {
                    continue;
                };
                let Some(bytes) = decode(raw, remaining.min(FACE_LIMIT)) else {
                    continue;
                };
                remaining -= bytes.len();
                let info = FontInfoOverride {
                    family_name: Some(&face.family),
                    weight: face.weight,
                    style: face.style,
                    ..Default::default()
                };
                let registered = fonts
                    .font_cx
                    .collection
                    .register_fonts(Blob::new(Arc::new(bytes)), Some(info));
                if !registered.is_empty() {
                    continue 'family;
                }
            }
        }
        Arc::new(Mutex::new(fonts))
    }
}

pub(crate) fn resource_allowed(tab: &Tab, url: &Url) -> bool {
    match url.scheme() {
        "data" => true,
        "file" => tab.folder.is_some(),
        "http" | "https" => url.origin() == tab.url.origin(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scans_selected_rules_and_resolves_relative_sources() {
        let mut fonts = WebFonts::default();
        let base = Url::parse("https://example.org/theme/fonts.css").unwrap();
        let options = StyleOptions {
            base_url: base.clone(),
            viewport_width: 800.,
            viewport_height: 600.,
            device_pixel_ratio: 1.,
            dark_mode: false,
        };
        fonts.stylesheet(
            r#"/* @font-face { font-family: wrong; src:url(ignore.ttf); } */
           @media (min-width: 900px) { @font-face { font-family: too big; src:url(big.ttf); } }
           @media (min-width: 400px) { @font-face {font-family:'Some Face'; font-weight:700;
           src:local("Some Face"), url('../file.woff2') format("woff2"), url(test.ttf); } }
           @font-face{font-family: Multiple Words; src:url(data:font/ttf;base64,AwA=)}
        "#,
            &base,
            &options,
        );
        assert_eq!(fonts.faces.len(), 2);
        assert_eq!(fonts.faces[0].family, "Some Face");
        assert_eq!(
            fonts.faces[0].sources[0].as_str(),
            "https://example.org/file.woff2"
        );
        assert_eq!(
            fonts.faces[0].sources[1].as_str(),
            "https://example.org/theme/test.ttf"
        );
        assert_eq!(fonts.faces[1].family, "Multiple Words");
        assert_eq!(fonts.faces[1].sources[0].scheme(), "data");
    }

    #[test]
    fn rejects_invalid_and_oversized_fonts() {
        for raw in [b"wOF2bad".to_vec(), vec![0; 32], b"wOFF".to_vec()] {
            assert!(decode(raw, FACE_LIMIT).is_none());
        }
        let mut oversized = vec![0; 64];
        oversized[..4].copy_from_slice(b"wOF2");
        oversized[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode(oversized, FACE_LIMIT).is_none());
    }
}
