//! Determining the character encoding of an HTML document.
//!
//! Follows the order of the HTML specification's "determine the character
//! encoding" algorithm: byte order mark, transport-layer charset, the
//! `<meta>` prescan of the first 1024 bytes, then a default. The default
//! deviates from the spec's locale table on purpose: undeclared documents
//! that are valid UTF-8 decode as UTF-8. For legacy content use the
//! browser-oriented detector with ISO-2022-JP autodetection disabled.

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodingSource {
    Bom,
    Transport,
    MetaPrescan,
    Default,
}

#[derive(Debug)]
pub struct DecodedDocument {
    pub text: String,
    /// The WHATWG encoding name actually used (e.g. `UTF-8`, `windows-1252`).
    pub encoding: &'static str,
    pub source: EncodingSource,
    pub had_errors: bool,
}

// Unlike TextDecoder, document decoding accepts the replacement encoding.
// Its decoder emits a single replacement character for nonempty input.
// Falling back to UTF-8 here could expose otherwise inert markup.
/// Decodes an HTML document's bytes.
pub fn decode_document(bytes: &[u8], transport_charset: Option<&str>) -> DecodedDocument {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        let (text, had_errors) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        return DecodedDocument {
            text: text.into_owned(),
            encoding: encoding.name(),
            source: EncodingSource::Bom,
            had_errors,
        };
    }
    if let Some(encoding) =
        transport_charset.and_then(|label| Encoding::for_label(label.as_bytes()))
    {
        let (text, had_errors) = encoding.decode_without_bom_handling(bytes);
        return DecodedDocument {
            text: text.into_owned(),
            encoding: encoding.name(),
            source: EncodingSource::Transport,
            had_errors,
        };
    }
    if let Some(encoding) = prescan_meta_charset(bytes) {
        let (text, had_errors) = encoding.decode_without_bom_handling(bytes);
        return DecodedDocument {
            text: text.into_owned(),
            encoding: encoding.name(),
            source: EncodingSource::MetaPrescan,
            had_errors,
        };
    }
    let encoding = if std::str::from_utf8(bytes).is_ok() {
        UTF_8
    } else {
        use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
        // The transport and meta prescan win even if their text has errors.
        // Only sniff a bounded sample of an otherwise undecodable document.
        let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
        let limit = bytes.len().min(1024 * 1024);
        let sample = &bytes[..limit];
        // A lone accented letter provides no reliable language evidence.
        if sample.iter().filter(|b| !b.is_ascii()).take(2).count() < 2 {
            WINDOWS_1252
        } else {
            detector.feed(sample, limit == bytes.len());
            detector.guess(None, Utf8Detection::Deny)
        }
    };
    let (text, had_errors) = encoding.decode_without_bom_handling(bytes);
    DecodedDocument {
        text: text.into_owned(),
        encoding: encoding.name(),
        source: EncodingSource::Default,
        had_errors,
    }
}

/// Prescan only the first 1024 bytes. Parse enough of the tag structure
/// to skip comments, quoted attributes, and non-meta tags without decoding
/// the rest of the document or allocating a lowercase copy of every page.
pub fn prescan_meta_charset(bytes: &[u8]) -> Option<&'static Encoding> {
    let mut input = &bytes[..bytes.len().min(1024)];
    while let Some(start) = input.iter().position(|&b| b == b'<') {
        input = &input[start + 1..];
        if let Some(comment) = input.strip_prefix(b"!--") {
            let end = comment.windows(3).position(|w| w == b"-->")?;
            input = &comment[end + 3..];
            continue;
        }
        if matches!(input.first(), Some(b'!' | b'?' | b'/')) {
            let end = input.iter().position(|&c| c == b'>')?;
            input = &input[end + 1..];
            continue;
        }
        if !input.first().is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        let name_end = input
            .iter()
            .position(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))?;
        let meta = input[..name_end].eq_ignore_ascii_case(b"meta");
        input = &input[name_end..];
        let (mut charset, mut pragma, mut content) = (None, None, None);
        loop {
            input = input.trim_ascii_start();
            if let Some(rest) = input.strip_prefix(b"/") {
                input = rest;
                continue;
            }
            if let Some(rest) = input.strip_prefix(b">") {
                input = rest;
                break;
            }
            if input.is_empty() {
                return None;
            }
            // Include a leading '=' in the name on malformed input. Every
            // pass consumes at least one byte.
            let end = 1 + input[1..]
                .iter()
                .position(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>' | b'='))?;
            let name = &input[..end];
            input = input[end..].trim_ascii_start();
            let mut value = &[][..];
            if let Some(rest) = input.strip_prefix(b"=") {
                input = rest.trim_ascii_start();
                if let Some(q @ (b'\'' | b'"')) = input.first().copied() {
                    let end = 1 + input[1..].iter().position(|&b| b == q)?;
                    value = &input[1..end];
                    input = &input[end + 1..];
                } else {
                    let end = input
                        .iter()
                        .position(|b| b.is_ascii_whitespace() || *b == b'>')?;
                    value = &input[..end];
                    input = &input[end..];
                }
            }
            if !meta {
                continue;
            }
            if name.eq_ignore_ascii_case(b"charset") {
                charset.get_or_insert(value);
            } else if name.eq_ignore_ascii_case(b"content") {
                content.get_or_insert(value);
            } else if name.eq_ignore_ascii_case(b"http-equiv") {
                pragma.get_or_insert(value.eq_ignore_ascii_case(b"content-type"));
            }
        }
        let label = charset.or_else(|| {
            if pragma == Some(true) {
                content.and_then(content_charset)
            } else {
                None
            }
        });
        let Some(enc) = label.and_then(Encoding::for_label) else {
            continue;
        };
        return Some(
            if enc == encoding_rs::UTF_16BE || enc == encoding_rs::UTF_16LE {
                UTF_8
            } else if enc == encoding_rs::X_USER_DEFINED {
                WINDOWS_1252
            } else {
                enc
            },
        );
    }
    None
}

/// A content attribute only supplies the encoding with an explicit
/// content-type pragma. Its own parameter value can also be quoted.
fn content_charset(mut bytes: &[u8]) -> Option<&[u8]> {
    while let Some(start) = bytes
        .windows(7)
        .position(|w| w.eq_ignore_ascii_case(b"charset"))
    {
        bytes = bytes[start + 7..].trim_ascii_start();
        let Some(value) = bytes.strip_prefix(b"=") else {
            continue;
        };
        let value = value.trim_ascii_start();
        if let Some(q @ (b'\'' | b'"')) = value.first().copied() {
            let end = value[1..].iter().position(|&b| b == q)?;
            return Some(&value[1..1 + end]);
        }
        let end = value
            .iter()
            .position(|b| b.is_ascii_whitespace() || *b == b';')
            .unwrap_or(value.len());
        return Some(&value[..end]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_wins() {
        let d = decode_document(b"\xEF\xBB\xBFhi", Some("windows-1252"));
        assert_eq!(d.text, "hi");
        assert_eq!(d.source, EncodingSource::Bom);
        assert_eq!(d.encoding, "UTF-8");
    }

    #[test]
    fn transport_charset_is_used() {
        let d = decode_document(b"caf\xE9", Some("ISO-8859-1"));
        assert_eq!(d.text, "café");
        assert_eq!(d.source, EncodingSource::Transport);
        assert_eq!(d.encoding, "windows-1252");
    }

    #[test]
    fn meta_prescan_finds_charset_variants() {
        let html = b"<html><head><meta charset=\"shift_jis\"></head>";
        assert_eq!(prescan_meta_charset(html).unwrap().name(), "Shift_JIS");
        let html = b"<META HTTP-EQUIV='Content-Type' CONTENT='text/html; charset=gb2312'>";
        assert_eq!(prescan_meta_charset(html).unwrap().name(), "GBK");
        let html = b"<meta name=viewport content=width=device-width><meta charset=utf-16le>";
        assert_eq!(prescan_meta_charset(html).unwrap().name(), "UTF-8");
        assert!(prescan_meta_charset(b"<meta name=x>").is_none());
    }

    #[test]
    fn guess_legacy_html_without_overriding_metadata() {
        for (source, encoding) in [
            (
                "<article>日本語で書かれた文章を正しく表示します。明日の天気は晴れのち曇りです。</article>",
                encoding_rs::SHIFT_JIS,
            ),
            (
                "<article>Кириллический текст открывается в браузере без указания кодировки.</article>",
                encoding_rs::WINDOWS_1251,
            ),
        ] {
            let (bytes, _, errors) = encoding.encode(source);
            assert!(!errors);
            let d = decode_document(&bytes, None);
            assert_eq!(d.text, source);
            assert_eq!(d.encoding, encoding.name());
            assert_eq!(d.source, EncodingSource::Default);
            let override_d = decode_document(&bytes, Some("UTF-8"));
            assert_eq!(override_d.encoding, "UTF-8");
            assert_eq!(override_d.source, EncodingSource::Transport);
        }
    }

    #[test]
    fn default_prefers_utf8_when_valid() {
        let d = decode_document("日本語".as_bytes(), None);
        assert_eq!(d.text, "日本語");
        assert_eq!(d.source, EncodingSource::Default);
        assert_eq!(d.encoding, "UTF-8");
        let d = decode_document(b"na\xEFve", None);
        assert_eq!(d.text, "naïve");
        assert_eq!(d.encoding, "windows-1252");
    }

    #[test]
    fn replacement_is_a_document_encoding() {
        for (bytes, label) in [
            (&b"<meta charset=csiso2022kr>text"[..], None),
            (&b"text"[..], Some("hz-gb-2312")),
        ] {
            let d = decode_document(bytes, label);
            assert_eq!(d.encoding, "replacement");
            assert_eq!(d.text, "\u{fffd}");
            assert!(d.had_errors);
        }
    }

    #[test]
    fn unknown_labels_fall_through() {
        let d = decode_document(b"abc", Some("utf-7"));
        assert_eq!(d.source, EncodingSource::Default);
    }
}
