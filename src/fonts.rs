//! Document-local @font-face resources for screenshot and print layout.
//! Keep downloaded bytes away from the process-wide bundled font context.
use crate::{job::Job, net, page::Tab};
use catpaw_style::StyleOptions;
use catpaw_text::{
    Fonts,
    fontique::{Blob, FontInfoOverride},
};
use catpaw_web::font_source::{FACE_LIMIT, PAGE_LIMIT, decode};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use url::Url;

#[derive(Default)]
pub struct WebFonts(catpaw_web::font_source::WebFonts);
impl WebFonts {
    pub fn stylesheet(&mut self, css: &str, base: &Url, opts: &StyleOptions) {
        self.0.stylesheet(css, base, opts);
    }
    pub fn load(self, tab: &Tab, job: &Job, document: catpaw_dom::NodeId) -> Arc<Mutex<Fonts>> {
        if job.blocked("font") {
            return catpaw_text::shared_fonts();
        }
        let active = match &tab.content {
            crate::page::Content::Live(page) => {
                catpaw_web::capture_loaded_fonts(page.state(), document)
            }
            _ => None,
        };
        if self.0.faces.is_empty() && active.is_none() {
            return catpaw_text::shared_fonts();
        }
        let mut fonts = active.unwrap_or_else(Fonts::new);
        let mut remaining = PAGE_LIMIT;
        let mut requests = 0;
        let started = Instant::now();
        let timeout = Duration::from_millis(job.timeout_ms);
        let mut opt = tab.options.clone();
        opt.net.max_redirects = 0;
        opt.net.max_decoded_bytes = FACE_LIMIT;
        opt.net.max_response_bytes = FACE_LIMIT;
        'family: for face in self.0.faces {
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
                    family_name: Some(catpaw_style::fonts::family_key(&face.family)),
                    weight: face.weight,
                    style: face.style,
                    ..Default::default()
                };
                let blob = Blob::new(Arc::new(bytes));
                let id = blob.id();
                let registered = fonts.font_cx.collection.register_fonts(blob, Some(info));
                if !registered.is_empty() {
                    fonts.layout_cx.set_face_settings_with_slant(
                        id,
                        &face.features,
                        &face.variations,
                        face.slant_range,
                    );
                    fonts.layout_cx.set_coverage(id, &face.ranges);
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
        assert_eq!(fonts.0.faces.len(), 2);
        assert_eq!(fonts.0.faces[0].family, "Some Face");
        assert_eq!(
            fonts.0.faces[0].sources[0].as_str(),
            "https://example.org/file.woff2"
        );
        assert_eq!(
            fonts.0.faces[0].sources[1].as_str(),
            "https://example.org/theme/test.ttf"
        );
        assert_eq!(fonts.0.faces[1].family, "Multiple Words");
        assert_eq!(fonts.0.faces[1].sources[0].scheme(), "data");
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

#[test]
fn face_descriptors_keep_last_tag_and_reject_invalid_lists() {
    let url = Url::parse("https://example.org/style.css").unwrap();
    let options = StyleOptions {
        base_url: url.clone(),
        viewport_width: 800.,
        viewport_height: 600.,
        device_pixel_ratio: 1.,
        dark_mode: false,
    };
    let mut fonts = WebFonts::default();
    fonts.stylesheet(
        r#"@font-face {font-family:Test;src:url(example.ttf);
    font-feature-settings:"liga" off,"kern" 2,"liga" on;
    font-feature-settings:"bad" 1;
    font-variation-settings:"slnt" -11.5,"wght" 256,"wght" 550;
    font-variation-settings:"opsz" 12,;
 }"#,
        &url,
        &options,
    );
    let face = &fonts.0.faces[0];
    assert_eq!(face.features, vec![(*b"kern", 2), (*b"liga", 1)]);
    assert_eq!(face.variations, vec![(*b"slnt", -11.5), (*b"wght", 550.)]);
}

#[test]
fn unicode_ranges_merge_overlaps_and_ignore_malformed_replacements() {
    let url = Url::parse("https://example.org/site.css").unwrap();
    let options = StyleOptions {
        base_url: url.clone(),
        viewport_width: 800.,
        viewport_height: 600.,
        device_pixel_ratio: 1.,
        dark_mode: false,
    };
    let mut fonts = WebFonts::default();
    fonts.stylesheet(
        r#"@font-face{font-family:A;src:url(a.ttf);
   unicode-range:U+1F600-1F60F, U+010?, U+0031, U+003?, U+0040;
   unicode-range: U+0020, U+110000;
 }@font-face{font-family:B;src:url(b.ttf);unicode-range:U+0-10FFFF;}"#,
        &url,
        &options,
    );
    assert_eq!(
        fonts.0.faces[0].ranges,
        vec![(0x30, 0x40), (0x100, 0x10f), (0x1f600, 0x1f60f)]
    );
    assert!(fonts.0.faces[1].ranges.is_empty());
}
