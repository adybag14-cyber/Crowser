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

// DejaVu lacks Han glyphs. Keep the system face behind CSS families and
// share only its bytes across documents, never their @font-face registrations.
#[cfg(target_os = "macos")]
fn add_han_fallback(fonts: &mut Fonts) {
    use catpaw_text::fontique::Script;
    use std::sync::OnceLock;

    static HAN: OnceLock<Option<Blob<u8>>> = OnceLock::new();
    let Some(data) = HAN.get_or_init(|| {
        [
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
        ]
        .into_iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(|bytes| Blob::new(Arc::new(bytes)))
    }) else {
        return;
    };
    let collection = &mut fonts.font_cx.collection;
    let families = collection.register_fonts(data.clone(), None);
    collection.append_fallbacks(
        Script::from_bytes(*b"Hani"),
        families.into_iter().map(|(id, _)| id),
    );
}

#[derive(Default)]
pub struct WebFonts(catpaw_web::font_source::WebFonts);
impl WebFonts {
    pub fn stylesheet(&mut self, css: &str, base: &Url, opts: &StyleOptions) {
        self.0.stylesheet(css, base, opts);
    }
    pub fn load(self, tab: &Tab, job: &Job) -> Arc<Mutex<Fonts>> {
        if self.0.faces.is_empty() || job.blocked("font") {
            #[cfg(not(target_os = "macos"))]
            return catpaw_text::shared_fonts();
            #[cfg(target_os = "macos")]
            {
                static SHARED: std::sync::OnceLock<Arc<Mutex<Fonts>>> = std::sync::OnceLock::new();
                return SHARED
                    .get_or_init(|| {
                        let mut fonts = Fonts::new();
                        add_han_fallback(&mut fonts);
                        Arc::new(Mutex::new(fonts))
                    })
                    .clone();
            }
        }
        let mut fonts = Fonts::new();
        #[cfg(target_os = "macos")]
        add_han_fallback(&mut fonts);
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
