//! Paint one arena at a requested scale and clip. Layout stays in CSS pixels.
use crate::{
    job::Job,
    net,
    page::{Content, Tab},
    read::{all, first, tag},
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use catpaw_layout::{BuildInput, LayoutTree, Viewport};
use catpaw_paint::{Options, tiny_skia::Pixmap};
use catpaw_style::{StyleEngine, StyleOptions};
use catpaw_web::agent;
use image::{RgbaImage, codecs::jpeg::JpegEncoder};
use serde_json::{Value as V, json};

pub struct Shot {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub mime: &'static str,
}
impl Shot {
    pub fn value(&self) -> V {
        json!({"content_type":self.mime,"width":self.width,"height":self.height,"base64":STANDARD.encode(&self.bytes)})
    }
}
fn bitmap(bytes: &[u8]) -> Option<Pixmap> {
    if let Some(svg) = catpaw_web::svg_raster::render(bytes, None) {
        return Some(svg);
    }
    catpaw_web::raster_images::still(bytes, 8192)
}
/// The bundled font collection is addressable through generic families.
pub(crate) fn font_fallback(css: &str) -> String {
    if !css
        .as_bytes()
        .windows(4)
        .any(|s| s.eq_ignore_ascii_case(b"font"))
    {
        return css.into();
    }
    use std::sync::OnceLock;
    static FAMILY: OnceLock<regex::Regex> = OnceLock::new();
    let pat=FAMILY.get_or_init(||regex::Regex::new(r#"(?i)([\s:])(?:['"]?(?:Arial|Helvetica|Verdana|Tahoma|Roboto|Segoe UI)['"]?)(\s*[;}])"#).unwrap());
    pat.replace_all(css, "${1}sans-serif${2}").into_owned()
}
pub fn paint(
    tab: &Tab,
    j: &Job,
    mut text: Option<&mut Vec<crate::pdf::Line>>,
) -> Result<RgbaImage> {
    tab.with_dom(|d| {
        let base = first(d, d.document(), "base[href]")
            .and_then(|n| tab.url.join(d.attr(n, "href")?).ok())
            .unwrap_or_else(|| tab.url.clone());
        let style_options = StyleOptions {
            viewport_width: j.width as f32,
            viewport_height: j.height as f32,
            device_pixel_ratio: j.scale,
            base_url: base.clone(),
            dark_mode: j.dark,
        };
        let mut styles = StyleEngine::new(&style_options);
        if let Content::Live(page) = &tab.content {
            catpaw_web::copy_registrations(page.state(), &mut styles);
        }
        let mut web_fonts = crate::fonts::WebFonts::default();
        styles.set_quirks_mode(d.quirks_mode());
        if !j.blocked("style") {
            let mut sheets = crate::sheets::Sheets {
                tab,
                job: j,
                options: &style_options,
                styles: &mut styles,
                fonts: &mut web_fonts,
                imports: 0,
            };
            for n in all(d, d.document(), "style,link[rel~=stylesheet]")
                .into_iter()
                .take(256)
            {
                if let Content::Live(page) = &tab.content
                    && let Some(view) = catpaw_web::cssom::capture_sheet(page.state(), n)
                {
                    if let Some((media, css)) = view
                        && (media.is_empty()
                            || catpaw_style::MediaQueryList::parse(&media.join(", "))
                                .matches(&style_options))
                    {
                        let sheet_url = d.attr(n, "href").and_then(|url| base.join(url).ok());
                        sheets.add(&css, sheet_url.as_ref().unwrap_or(&base), &mut Vec::new());
                    }
                    continue;
                }
                if d.attr(n, "media").is_some_and(|s| {
                    !s.trim().is_empty()
                        && !catpaw_style::MediaQueryList::parse(s).matches(&style_options)
                }) || d.attr(n, "disabled").is_some()
                {
                    continue;
                }
                if tag(d, n) == "style" {
                    let css = d.text_content(n);
                    sheets.add(&css, &base, &mut Vec::new())
                } else if let Some(url) = d.attr(n, "href").and_then(|s| base.join(s).ok())
                    && let Ok(asset) =
                        net::asset_response(&tab.options, j, &url, tab.folder.as_deref())
                {
                    sheets.external(&asset, &mut Vec::new(), tab.encoding)
                }
            }
            if let Content::Live(page) = &tab.content {
                for (media, css) in catpaw_web::cssom::capture_adopted(page.state()) {
                    if media.is_empty()
                        || catpaw_style::MediaQueryList::parse(&media.join(", "))
                            .matches(&style_options)
                    {
                        sheets.add(&css, &base, &mut Vec::new());
                    }
                }
                catpaw_web::apply_shadow_sheets(page.state(), d, &mut styles);
            }
        }
        if !j.fixed_font.is_empty() {
            styles.add_author_stylesheet(&format!(
                "pre,code,kbd,samp{{font-family:{},monospace}}",
                crate::page::quote(&j.fixed_font)
            ))
        }
        if j.kind == "pdf" && !j.print_background {
            styles.add_author_stylesheet(
                "*{background-color:transparent!important;background-image:none!important}",
            )
        }
        let mut counted = std::collections::HashSet::new();
        let image_time = match &tab.content {
            Content::Live(page) => page.state().clock.peek(),
            Content::Static(_) => j.advance_ms as f64 + j.delay_ms as f64,
        };
        let mut images = std::collections::HashMap::new();
        let mut densities = std::collections::HashMap::new();
        let mut vector_sources = std::collections::HashMap::new();
        if !j.blocked("image") {
            let mut size = 0usize;
            for n in all(
                d,
                d.document(),
                "img,video[poster],object[data],embed[src],input[type=image i][src]",
            )
            .into_iter()
            .take(128)
            {
                if matches!(tag(d, n), "object" | "embed")
                    && let Content::Live(page) = &tab.content
                    && page.state().frames.child_of(n).is_some()
                {
                    continue;
                }
                let source = match tag(d, n) {
                    "img" => catpaw_web::image_source(d, n, &style_options),
                    "video" => d.attr(n, "poster").map(|s| (s, 1.)),
                    "object" => d.attr(n, "data").map(|s| (s, 1.)),
                    _ => d.attr(n, "src").map(|s| (s, 1.)),
                };
                let Some((src, density)) = source.filter(|(s, _)| !s.trim().is_empty()) else {
                    continue;
                };
                let Ok(url) = base.join(src.trim()) else {
                    continue;
                };
                densities.insert(n, density);
                if let Content::Live(page) = &tab.content
                    && let Some(image) = page.state().canvases.display_image(n, image_time)
                {
                    if counted.insert(std::sync::Arc::as_ptr(&image) as usize) {
                        size += image.data().len();
                    }
                    if size > 128 * 1024 * 1024 {
                        break;
                    }
                    if let Some((svg, _)) = page.state().canvases.vector_for(n) {
                        vector_sources.insert(n, (svg, density));
                    }
                    images.insert(n, image);
                    continue;
                }
                if let Some(bytes) = tab
                    .images
                    .get(url.as_str())
                    .map(std::borrow::Cow::Borrowed)
                    .or_else(|| {
                        net::asset(&tab.options, j, &url, tab.folder.as_deref())
                            .ok()
                            .map(std::borrow::Cow::Owned)
                    })
                    && let Some(map) = catpaw_web::svg_raster::render(&bytes, None)
                        .map(std::sync::Arc::new)
                        .or_else(|| catpaw_web::raster_images::displayed(&bytes, image_time, 8192))
                {
                    size += map.data().len();
                    if size > 128 * 1024 * 1024 {
                        break;
                    }
                    if size + bytes.len() <= 128 * 1024 * 1024
                        && let Some(svg) = catpaw_web::svg_raster::background(&bytes)
                    {
                        size += bytes.len();
                        vector_sources.insert(n, (svg, density));
                    }
                    images.insert(n, map);
                }
            }
        }
        let fonts = web_fonts.load(tab, j, d.document());
        styles.set_fonts(&fonts, 0);
        let backgrounds = std::cell::RefCell::new(std::collections::HashMap::new());
        let background_size = std::cell::Cell::new(0usize);
        let background = |name: &str| -> Option<catpaw_paint::BackgroundImage> {
            if j.blocked("image") || j.blocked("style") {
                return None;
            }
            if let Some(previous) = backgrounds.borrow().get(name).cloned() {
                return previous;
            }
            if backgrounds.borrow().len() >= 64 || background_size.get() >= 64 * 1024 * 1024 {
                return None;
            }
            let url = base.join(name).ok()?;
            if !crate::fonts::resource_allowed(tab, &url) {
                return None;
            }
            let mut resource = url.clone();
            resource.set_fragment(None);
            let image = net::asset_response(&tab.options, j, &resource, tab.folder.as_deref())
                .ok()
                .filter(|asset| crate::fonts::resource_allowed(tab, &asset.url))
                .and_then(|asset| {
                    let bytes = asset.bytes;
                    let (content, size) = if let Some(svg) =
                        catpaw_web::svg_raster::background_resource(&bytes, url.fragment())
                    {
                        (
                            svg,
                            bytes.len() * if url.fragment().is_some() { 2 } else { 1 },
                        )
                    } else {
                        let pixels = bitmap(&bytes)?;
                        let size = pixels.data().len();
                        (
                            catpaw_paint::BackgroundImage::Raster(std::rc::Rc::new(pixels)),
                            size,
                        )
                    };
                    let total = size.checked_add(background_size.get())?;
                    if total > 64 * 1024 * 1024 {
                        return None;
                    }
                    background_size.set(total);
                    Some(content)
                });
            backgrounds
                .borrow_mut()
                .insert(name.to_owned(), image.clone());
            image
        };
        let timeline = match &tab.content {
            Content::Live(p) => catpaw_web::capture_animations(p.state()),
            _ => None,
        };
        let (window_scroll, scroll_offsets) = match &tab.content {
            Content::Live(p) => (
                agent::window_scroll(p.state()),
                catpaw_web::capture_scroll_offsets(p.state()),
            ),
            _ => Default::default(),
        };
        let mut render = |styles: &mut StyleEngine| -> Result<Pixmap> {
            styles.restyle(d);
            if let Some(state) = &timeline {
                styles.use_snapshot(d, state);
            }
            // Screenshots and print use a separate render tree. Keep
            // container query lengths in sync with its actual viewport.
            let mut pass = 0;
            let mut tree = loop {
                let tree = LayoutTree::build(BuildInput {
                    dom: d,
                    styles,
                    fonts: &fonts,
                    image_size: &|node| {
                        if d.is_html_element(node, "video")
                            && let Content::Live(page) = &tab.content
                            && let Some(size) =
                                catpaw_web::media_elements::video_size(page.state(), node)
                        {
                            return Some(size);
                        }
                        images.get(&node).map(|image| {
                            let density = densities.get(&node).copied().unwrap_or(1.);
                            (
                                catpaw_web::corrected_size(image.width(), density),
                                catpaw_web::corrected_size(image.height(), density),
                            )
                        })
                    },
                    viewport: Viewport {
                        width: j.width as _,
                        height: j.height as _,
                    },
                    window_scroll,
                    scroll_offsets: &scroll_offsets,
                });
                pass += 1;
                if pass >= 12 || !styles.has_size_containers() {
                    break tree;
                }
                let resized = styles.update_containers(|node| {
                    let rect = tree.content_box(tree.box_of(node)?);
                    Some((rect.width, rect.height))
                });
                if !resized {
                    let page = if let Content::Live(page) = &tab.content {
                        Some(page.state().as_ref())
                    } else {
                        None
                    };
                    let changed = styles.update_scroll_states(|node| {
                        catpaw_web::scroll_state(page, d, &tree, &scroll_offsets, node)
                    });
                    if !changed {
                        break tree;
                    }
                }
                styles.restyle(d);
            };
            let mut opts = Options {
                width: j.width,
                height: j.height,
                scale: j.scale,
                scroll: (0., 0.),
            };
            let active = if let Content::Live(p) = &tab.content {
                Some(p.state())
            } else {
                None
            };
            let svg_frame = active.and_then(|page| catpaw_web::svg_motion::frame(page, d));
            if let Some(frame) = &svg_frame {
                tree.apply_svg_frame(d, styles, frame);
            }
            if let Some(c) = &j.clip {
                ensure!(c.width > 0. && c.height > 0., "bad_request: empty clip");
                opts.scroll = (c.x, c.y);
                opts.width = c.width.ceil() as u32;
                opts.height = c.height.ceil() as u32;
            } else if !j.selector.is_empty() {
                let id = first(d, d.document(), &j.selector)
                    .context("no_such_element: capture target not found")?;
                let rect = tree
                    .bounding_rect(d, id)
                    .context("no_such_element: no visible box")?;
                opts.scroll = (rect.x, rect.y);
                opts.width = rect.width.ceil() as u32;
                opts.height = rect.height.ceil() as u32;
            } else if j.full_page {
                if let Some(root) = tree.root() {
                    let metrics = tree.scroll_metrics(root);
                    opts.width = opts.width.max(metrics.scroll_width.ceil() as u32);
                    opts.height = opts.height.max(metrics.scroll_height.ceil() as u32);
                }
            } else if let Some(p) = active {
                opts.scroll = agent::window_scroll(p)
            }
            ensure!(
                opts.width > 0
                    && opts.height > 0
                    && opts.width <= 32768
                    && opts.height <= 32768
                    && opts.width as f32 * opts.height as f32 * j.scale.powi(2) <= 64_000_000.,
                "too_large: capture dimensions out of bounds"
            );
            if let Some(lines) = text.take() {
                crate::pdf::text_layer(d, styles, &tree, &opts, lines);
            }
            let mut vectors = std::collections::HashMap::new();
            let mut used = 0usize;
            for node in d
                .descendants(d.document())
                .filter(|id| tag(d, *id) == "svg")
                .take(128)
            {
                let Some(id) = tree.box_of(node) else {
                    continue;
                };
                let rect = tree.content_box(id);
                let size = (
                    (rect.width * j.scale).round() as u32,
                    (rect.height * j.scale).round() as u32,
                );
                // Apply the rasterizer's dimension limits before serializing
                // a potentially large DOM. A zero-area SVG can still supply
                // definitions through the separate fragment effect path.
                if size.0 == 0
                    || size.1 == 0
                    || size.0 > 16_384
                    || size.1 > 16_384
                    || u64::from(size.0) * u64::from(size.1) > 16_777_216
                {
                    continue;
                }
                if let Some(pix) = catpaw_web::svg_raster::render(
                    catpaw_layout::svg::image_at(
                        d,
                        styles,
                        node,
                        rect.width,
                        rect.height,
                        tree.viewport(),
                        svg_frame.as_deref(),
                    )
                    .as_bytes(),
                    Some(size),
                ) {
                    used += pix.data().len();
                    if used > 64 * 1024 * 1024 {
                        break;
                    }
                    vectors.insert(node, std::sync::Arc::new(pix));
                }
            }
            let frame_budget = std::cell::Cell::new(16 * 1024 * 1024);
            let highlights = active
                .map(|page| catpaw_web::text_highlights(page, &tree, d))
                .unwrap_or_default();
            let content = catpaw_paint::Content {
                fragment_effect: Some(catpaw_web::svg_raster::fragment_effect),
                highlights: &highlights,
                background: &background,
                vector: &|id| vector_sources.get(&id).cloned(),
                replaced: &|id| {
                    vectors
                        .get(&id)
                        .or_else(|| images.get(&id))
                        .cloned()
                        .or_else(|| {
                            catpaw_web::embedded_viewport(active?, id, &frame_budget)
                                .map(std::sync::Arc::new)
                        })
                        .or_else(|| active?.canvases.pixmap(id).map(std::sync::Arc::new))
                        .or_else(|| {
                            catpaw_web::media_elements::video_frame(active?, id)
                                .map(|v| std::sync::Arc::new(v.0))
                        })
                },
                controls: &|id| catpaw_web::capture_control_face(active.map(AsRef::as_ref), d, id),
                focused: active.and_then(|p| agent::focused(p)),
            };
            Ok(catpaw_paint::render_content(&tree, d, &opts, &content))
        };
        let mut map = render(&mut styles)?;
        if j.clip.is_none()
            && j.selector.is_empty()
            && !j.full_page
            && !j.transparent
            && let Content::Live(page) = &tab.content
        {
            catpaw_web::view_transitions::composite(page.state(), &mut map);
        }
        if j.transparent {
            // Infer source alpha by compositing against two known backdrops.
            styles.add_author_stylesheet("html {background-color:black!important}");
            let black = render(&mut styles)?;
            for (w, b) in map
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(black.data().as_chunks::<4>().0.iter())
            {
                let a = 255 - w[0].saturating_sub(b[0]);
                w[3] = a;
                for i in 0..3 {
                    w[i] = if a == 0 {
                        0
                    } else {
                        (b[i] as u32 * 255 / a as u32).min(255) as u8
                    }
                }
            }
        }
        RgbaImage::from_raw(map.width(), map.height(), map.take())
            .context("internal: invalid pixel buffer")
    })
}
/// Persistent sessions already own a styled, laid-out document. Repaint
/// it for an ordinary viewport capture. A resource-dependent page or
/// different output device needs the separate resource and print pipeline.
fn live_viewport(tab: &Tab, j: &Job) -> Option<RgbaImage> {
    let Content::Live(live) = &tab.content else {
        return None;
    };
    let state = live.state();
    if !state.config.controller_poll
        || j.full_page
        || j.transparent
        || j.clip.is_some()
        || !j.selector.is_empty()
        || !j.fixed_font.is_empty()
        || j.print_media
        || j.blocked("image")
        || j.blocked("style")
        || state.viewport_size() != (j.width, j.height)
        || state.config.device_pixel_ratio as f32 != j.scale
        || j.width == 0
        || j.height == 0
        || j.width > 32768
        || j.height > 32768
        || j.width as f32 * j.height as f32 * j.scale.powi(2) > 64_000_000.
    {
        return None;
    }
    {
        let dom = state.dom.try_borrow().ok()?;
        if dom.document_data().is_xml {
            return None;
        }
        for node in dom.shadow_including_tree(dom.document()) {
            let Some(el) = dom.element(node) else {
                continue;
            };
            match &*el.name.local {
                "svg" | "img" | "picture" | "object" | "embed" | "video" | "iframe" | "frame"
                | "link" => return None,
                "input"
                    if el
                        .attr("type")
                        .is_some_and(|v| v.eq_ignore_ascii_case("image")) =>
                {
                    return None;
                }
                "style" if dom.text_content(node).contains('@') => return None,
                _ => {}
            }
        }
    }
    let map = catpaw_web::capture_viewport(state)?;
    RgbaImage::from_raw(map.width(), map.height(), map.take())
}

pub fn shot(tab: &Tab, j: &Job) -> Result<Shot> {
    let img = match live_viewport(tab, j) {
        Some(img) => img,
        None => paint(tab, j, None)?,
    };
    encode_shot(img, j)
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

thread_local! {
    static PNG_COMPRESS: std::cell::RefCell<Option<flate2::Compress>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn clear_caches() {
    PNG_COMPRESS.with(|c| *c.borrow_mut() = None);
}

fn zlib_compress(input: &[u8]) -> Result<Vec<u8>> {
    PNG_COMPRESS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let comp =
            guard.get_or_insert_with(|| flate2::Compress::new(flate2::Compression::new(2), true));
        comp.reset();
        let mut out = Vec::with_capacity((input.len() / 16).clamp(4096, 262_144));
        loop {
            let before_in = comp.total_in() as usize;
            let status = comp
                .compress_vec(&input[before_in..], &mut out, flate2::FlushCompress::Finish)
                .map_err(|e| anyhow::anyhow!("png compress: {e}"))?;
            match status {
                flate2::Status::StreamEnd => break,
                flate2::Status::Ok | flate2::Status::BufError => {
                    let grow = out.capacity().clamp(8192, 262_144);
                    out.reserve(grow);
                }
            }
        }
        Ok(out)
    })
}

fn encode_png(img: RgbaImage, transparent: bool) -> Result<Vec<u8>> {
    let (width, height) = img.dimensions();
    let w = width as usize;
    let h = height as usize;
    let mut raw = img.into_raw();
    let idat = if transparent {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(
            Vec::with_capacity((w * h / 16).clamp(4096, 262_144)),
            flate2::Compression::new(2),
        );
        let stride = w * 4;
        let mut filtered = vec![0u8; stride + 1];
        for y in 0..h {
            let row = &raw[y * stride..(y + 1) * stride];
            if y == 0 {
                z.write_all(&[0])?;
                z.write_all(row)?;
            } else {
                let prev = &raw[(y - 1) * stride..y * stride];
                filtered[0] = 2;
                for ((dst, &c), &p) in filtered[1..].iter_mut().zip(row).zip(prev) {
                    *dst = c.wrapping_sub(p);
                }
                z.write_all(&filtered)?;
            }
        }
        z.finish()?
    } else if w > 0 && h > 0 {
        let src_stride = w * 4;
        let rgb_stride = w * 3;
        let out_stride = rgb_stride + 1;
        let mut prev_rgba = vec![0u8; src_stride];
        let mut prev = vec![0u8; rgb_stride];
        let mut cur = vec![0u8; rgb_stride];
        for y in 0..h {
            let src_off = y * src_stride;
            let dst_off = y * out_stride;
            if y > 0 && raw[src_off..src_off + src_stride] == prev_rgba[..] {
                raw[dst_off] = 2;
                raw[dst_off + 1..dst_off + out_stride].fill(0);
                continue;
            }
            prev_rgba.copy_from_slice(&raw[src_off..src_off + src_stride]);
            // out_stride (3w + 1) <= src_stride (4w) for all w >= 1, so writing
            // filtered row y into raw[dst_off..dst_off + out_stride] never
            // overlaps unread source rows y..h.
            for (dst, px) in cur
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(prev_rgba.as_chunks::<4>().0.iter())
            {
                dst[0] = px[0];
                dst[1] = px[1];
                dst[2] = px[2];
            }
            if y == 0 {
                raw[dst_off] = 0;
                raw[dst_off + 1..dst_off + out_stride].copy_from_slice(&cur);
            } else if cur == prev {
                raw[dst_off] = 2;
                raw[dst_off + 1..dst_off + out_stride].fill(0);
            } else {
                raw[dst_off] = 2;
                for ((dst, &c), &p) in raw[dst_off + 1..dst_off + out_stride]
                    .iter_mut()
                    .zip(&cur)
                    .zip(&prev)
                {
                    *dst = c.wrapping_sub(p);
                }
            }
            std::mem::swap(&mut prev, &mut cur);
        }
        zlib_compress(&raw[..h * out_stride])?
    } else {
        zlib_compress(&[])?
    };
    catpaw_paint::recycle_pixel_buffer(raw);
    let mut bytes = Vec::with_capacity(idat.len() + 64);
    bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = if transparent { 6 } else { 2 };
    write_png_chunk(&mut bytes, b"IHDR", &ihdr);
    write_png_chunk(&mut bytes, b"IDAT", &idat);
    write_png_chunk(&mut bytes, b"IEND", &[]);
    Ok(bytes)
}

pub(crate) fn encode_shot(img: RgbaImage, j: &Job) -> Result<Shot> {
    let (width, height) = img.dimensions();
    let (bytes, mime) = if matches!(j.format.as_str(), "jpeg" | "jpg") {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, j.quality)
            .encode_image(&image::DynamicImage::ImageRgba8(img).to_rgb8())?;
        (bytes, "image/jpeg")
    } else {
        (encode_png(img, j.transparent)?, "image/png")
    };
    Ok(Shot {
        bytes,
        width,
        height,
        mime,
    })
}
