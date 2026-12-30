//! Bounded @font-face parsing and WOFF decoding shared by live documents,
//! worker canvases and screenshot rendering.
use catpaw_style::{MediaQueryList, StyleOptions};
use catpaw_text::fontique::{FontStyle, FontWeight};
use cssparser::{Delimiter, ParseError, Parser, Token};
use url::Url;
pub const FACE_LIMIT: usize = 16 * 1024 * 1024;
pub const PAGE_LIMIT: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub struct Face {
    pub family: String,
    pub family_declared: bool,
    pub sources: Vec<Url>,
    pub weight: Option<FontWeight>,
    pub style: Option<FontStyle>,
    pub slant_range: Option<(f32, f32)>,
    pub features: Vec<([u8; 4], u16)>,
    pub ranges: Vec<(u32, u32)>,
    pub variations: Vec<([u8; 4], f32)>,
}

fn unicode_ranges(p: &mut Parser<'_>) -> Result<Vec<(u32, u32)>, ParseError<()>> {
    let mut values = Vec::new();
    loop {
        if values.len() == 2048 {
            return Err(ParseError::unexpected_token());
        }
        let range = cssparser::UnicodeRange::parse(p)?;
        values.push((range.start, range.end));
        if p.is_exhausted() {
            break;
        }
        p.expect_comma()?;
    }
    values.sort_unstable();
    let mut result = Vec::<(u32, u32)>::new();
    for (start, end) in values {
        if let Some(last) = result.last_mut()
            && last.1 + 1 >= start
        {
            last.1 = last.1.max(end);
        } else {
            result.push((start, end));
        }
    }
    if result == [(0, 0x10ffff)] {
        result.clear();
    }
    Ok(result)
}

type Tag = [u8; 4];

fn settings<T>(
    p: &mut Parser<'_>,
    mut parse: impl FnMut(&mut Parser<'_>) -> Result<T, ParseError<()>>,
) -> Result<Vec<(Tag, T)>, ParseError<()>> {
    if p.try_parse(|p| p.expect_ident_matching("normal")).is_ok() {
        p.expect_exhausted()?;
        return Ok(Vec::new());
    }
    let mut values = Vec::new();
    loop {
        let name = p.expect_string()?;
        let tag: Tag = name
            .as_bytes()
            .try_into()
            .map_err(|_| ParseError::unexpected_token())?;
        if !tag.iter().all(|b| (32..=126).contains(b)) || values.len() == 256 {
            return Err(ParseError::unexpected_token());
        }
        let value = parse(p)?;
        values.push((tag, value));
        if p.is_exhausted() {
            break;
        }
        p.expect_comma()?;
    }
    // The last value supplied for a tag wins, including in a list with
    // multiple unrelated tags between its occurrences.
    values.reverse();
    values.sort_by_key(|v| v.0);
    values.dedup_by_key(|v| v.0);
    Ok(values)
}

fn feature(p: &mut Parser<'_>) -> Result<u16, ParseError<()>> {
    if let Ok(v) = p.try_parse(|p| p.expect_integer()) {
        if v < 0 {
            return Err(ParseError::unexpected_token());
        }
        return Ok(u16::try_from(v).unwrap_or(u16::MAX));
    }
    if p.try_parse(|p| p.expect_ident_matching("off")).is_ok() {
        return Ok(0);
    }
    let _ = p.try_parse(|p| p.expect_ident_matching("on"));
    Ok(1)
}
fn variation(p: &mut Parser<'_>) -> Result<f32, ParseError<()>> {
    let v = p.expect_number()?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(ParseError::unexpected_token())
    }
}

fn oblique_angle(p: &mut Parser<'_>) -> Result<f32, ParseError<()>> {
    let Token::Dimension { value, unit, .. } = p.next()? else {
        return Err(ParseError::unexpected_token());
    };
    let degrees = match unit.to_ascii_lowercase().as_str() {
        "deg" => *value,
        "rad" => value.to_degrees(),
        "grad" => *value * 0.9,
        "turn" => *value * 360.0,
        _ => return Err(ParseError::unexpected_token()),
    };
    if !(-90.0..=90.0).contains(&degrees) {
        return Err(ParseError::unexpected_token());
    }
    Ok(degrees)
}

impl Face {
    /// Store CSS degrees here. The OpenType slnt axis uses the opposite sign.
    /// Parse the full descriptor before replacing a preceding valid declaration.
    pub(super) fn set_style(&mut self, p: &mut Parser<'_>) -> Result<(), ParseError<()>> {
        let (style, range) = match p.expect_ident()?.to_ascii_lowercase().as_str() {
            "auto" => (None, None),
            "normal" => (Some(FontStyle::Normal), Some((0., 0.))),
            "italic" => (Some(FontStyle::Italic), None),
            "oblique" => {
                let a = if p.is_exhausted() {
                    14.
                } else {
                    oblique_angle(p)?
                };
                let b = if p.is_exhausted() {
                    a
                } else {
                    oblique_angle(p)?
                };
                let (lo, hi) = (a.min(b), a.max(b));
                (
                    Some(FontStyle::Oblique(Some(14.0_f32.clamp(lo, hi)))),
                    Some((lo, hi)),
                )
            }
            _ => return Err(ParseError::unexpected_token()),
        };
        p.expect_exhausted()?;
        self.style = style;
        self.slant_range = range;
        Ok(())
    }
    pub(super) fn apply_descriptors(&mut self, features: &str, variations: &str, ranges: &str) {
        if let Ok(ranges) = unicode_ranges(&mut Parser::new(ranges)) {
            self.ranges = ranges;
        }
        if let Ok(f) = settings(&mut Parser::new(features), feature) {
            self.features = f;
        }
        if let Ok(v) = settings(&mut Parser::new(variations), variation) {
            self.variations = v;
        }
    }
}

fn descriptor(p: &mut Parser<'_>, face: &mut Face, base: &Url) -> Result<(), ParseError<()>> {
    let name = p.expect_ident_cloned()?;
    p.expect_colon()?;
    match name.to_ascii_lowercase().as_str() {
        "font-family" => {
            let family = if let Ok(name) = p.try_parse(|p| p.expect_string_cloned()) {
                p.expect_exhausted()?;
                name.to_string()
            } else {
                let mut value = p.expect_ident()?.to_string();
                while !p.is_exhausted() {
                    value.push(' ');
                    value.push_str(p.expect_ident()?);
                }
                value
            };
            face.family = family;
            face.family_declared = true;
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
        "unicode-range" => face.ranges = unicode_ranges(p)?,
        "font-feature-settings" => face.features = settings(p, feature)?,
        "font-variation-settings" => face.variations = settings(p, variation)?,
        "font-weight" => {
            let weight = match p.next()? {
                Token::Number { value, .. } if (1.0..=1000.0).contains(value) => *value,
                Token::Ident(s) if s.eq_ignore_ascii_case("bold") => 700.,
                Token::Ident(s) if s.eq_ignore_ascii_case("normal") => 400.,
                _ => return Err(ParseError::unexpected_token()),
            };
            face.weight = Some(FontWeight::new(weight));
        }
        "font-style" => face.set_style(p)?,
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
                if face.family_declared && !face.sources.is_empty() {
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
pub fn decode(raw: Vec<u8>, limit: usize) -> Option<Vec<u8>> {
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
    pub faces: Vec<Face>,
}
impl WebFonts {
    pub fn stylesheet(&mut self, css: &str, base: &Url, opts: &StyleOptions) {
        if self.faces.len() < 32 && css.contains('@') {
            scan(&mut Parser::new(css), base, opts, 0, &mut self.faces);
        }
    }

    pub fn script_source(family: String, text: &str, base: &Url) -> Option<Face> {
        let mut result = Face {
            family,
            ..Default::default()
        };
        let src = format!("src:{text}");
        descriptor(&mut Parser::new(&src), &mut result, base).ok()?;
        (!result.sources.is_empty()).then_some(result)
    }
}
