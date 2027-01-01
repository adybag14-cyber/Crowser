//! `<canvas>` and its 2D context: the Web API over the raster backend in
//! `catpaw_paint::canvas`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use catpaw_dom::NodeId;
use catpaw_js::{Callback, Exception, Fallible, ObjectId, Uint8ArrayData, Value};
use catpaw_paint::canvas::{self, Canvas2d, Path2d, Style, TextAlign, TextBaseline};
use catpaw_paint::tiny_skia::{LineCap, LineJoin, Pixmap, Transform};

use crate::generated::{
    self as web, ImageDataPixelFormat as Format, PredefinedColorSpace as Space,
};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, node, platform_object};
use catpaw_paint::canvas::ColorSpace;

const DEFAULT_WIDTH: u32 = 300;
const DEFAULT_HEIGHT: u32 = 150;

#[derive(Clone)]
struct AvailableImage {
    pixels: std::sync::Arc<Pixmap>,
    clean: bool,
}

struct ImageRequest {
    picture: Option<u64>,
    url: String,
    density: f32,
    done: bool,
    serial: usize,
    external_size: Option<(u32, u32)>,
    cross_origin: Option<bool>,
    policy: web::ReferrerPolicy,
    /// A network bitmap is attached to the selected image request. A
    /// separate request for that URL may have different CORS permission.
    network: bool,
    pixels: Option<std::sync::Arc<Pixmap>>,
    preview: Option<std::sync::Arc<Pixmap>>,
    origin_clean: bool,
}

/// The bitmaps and contexts of the page's canvases.
#[derive(Default)]
pub struct Canvases {
    bitmaps: RefCell<HashMap<NodeId, Rc<RefCell<Canvas2d>>>>,
    contexts: RefCell<HashMap<NodeId, ObjectId>>,
    images: RefCell<HashMap<String, std::sync::Arc<Pixmap>>>,
    vectors: RefCell<HashMap<String, catpaw_paint::BackgroundImage>>,
    document: std::cell::OnceCell<std::rc::Weak<RefCell<catpaw_dom::Dom>>>,
    image_bytes: Cell<usize>,
    // The sequence strongly owns its first bitmap, so each identity
    // remains unique throughout its lifetime, even across CORS variants.
    animations: RefCell<HashMap<usize, crate::raster_images::Sequence>>,
    wide_sources: RefCell<HashMap<usize, WideSource>>,
    requests: RefCell<HashMap<NodeId, ImageRequest>>,
    intrinsic: std::cell::OnceCell<Rc<catpaw_layout::svg::ImageSizes>>,
    auto_sizes: RefCell<HashMap<NodeId, crate::responsive::AutoSize>>,
    auto_version: Cell<Option<u64>>,
    available: RefCell<HashMap<(String, Option<bool>), AvailableImage>>,
    lazy: RefCell<std::collections::HashSet<NodeId>>,
    active: Cell<usize>,
    waiting: RefCell<std::collections::VecDeque<PendingImage>>,
    sequence: Cell<usize>,
}

// Keep wide-gamut source samples for drawImage and patterns. The page
// painter consumes sRGB, so its converted bitmap is also the cache key.
// Hold that allocation for as long as its address identifies this source.
struct WideSource {
    display: std::sync::Arc<Pixmap>,
    original: Pixmap,
    space: ColorSpace,
}

fn png_source_space(bytes: &[u8]) -> Option<ColorSpace> {
    use jxl_oxide::color::{ColourEncoding, ColourSpace, TransferFunction};
    // Avoid a second decoder for untagged PNGs. Only inspect chunk headers
    // before IDAT, and leave decompression and CRC validation to png.
    let mut chunks = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    loop {
        match chunks.get(4..8)? {
            b"iCCP" => break,
            b"IDAT" | b"IEND" => return None,
            _ => {
                let len = u32::from_be_bytes(chunks[..4].try_into().ok()?) as usize;
                chunks = chunks.get(len.checked_add(12)?..)?;
            }
        }
    }
    let reader = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits {
            bytes: 4 * 1024 * 1024,
        },
    )
    .read_info()
    .ok()?;
    let info = reader.info();
    if info.coding_independent_code_points.is_some() || info.srgb.is_some() {
        return None;
    }
    let icc = info.icc_profile.as_deref()?;
    let profile = jxl_oxide::ColorEncodingWithProfile::with_icc(icc).ok()?;
    let ColourEncoding::Enum(enc) = profile.encoding() else {
        return None;
    };
    if enc.colour_space != ColourSpace::Rgb || icc.get(20..24)? != b"XYZ " {
        return None;
    }
    // Compare the D50-adapted colorants, not the media white point.
    // ICC v2 display profiles may report the unadapted white point and
    // omit the chromatic adaptation tag. Neither changes the PCS matrix.
    let space = match enc.tf {
        TransferFunction::Srgb => ColorSpace::DisplayP3,
        TransferFunction::Linear if enc.is_srgb_gamut() => ColorSpace::SrgbLinear,
        TransferFunction::Linear => ColorSpace::DisplayP3Linear,
        // Adobe RGB uses gamma 563/256.
        TransferFunction::Gamma { g, inverted: false } if g.abs_diff(21_992_188) < 160 => {
            ColorSpace::A98Rgb
        }
        _ => return None,
    };
    let count = u32::from_be_bytes(icc.get(128..132)?.try_into().ok()?) as usize;
    let tags = icc.get(132..)?.get(..count.checked_mul(12)?)?;
    for (index, name) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().enumerate() {
        let tag = tags.chunks_exact(12).find(|t| &t[..4] == name)?;
        let offset = u32::from_be_bytes(tag[4..8].try_into().ok()?) as usize;
        let data = icc.get(offset..)?.get(8..20)?;
        let mut primary = [0.; 3];
        primary[index] = 1.;
        let xyz = canvas::convert_rgb(primary, space, ColorSpace::XyzD50);
        for (component, expected) in data.chunks_exact(4).zip(xyz) {
            let actual = i32::from_be_bytes(component.try_into().ok()?) as f32 / 65536.;
            if (actual - expected).abs() > 0.001 {
                return None;
            }
        }
    }
    Some(space)
}

fn decode_image(bytes: &[u8]) -> Option<Pixmap> {
    if let Some(svg) = crate::svg_raster::render(bytes, None) {
        return Some(svg);
    }
    // A negative SVG dimension is an invalid presentation attribute,
    // not an invalid image. Retry such documents using their natural
    // sizing information, preserving any valid axis and viewBox.
    if bytes.starts_with(b"<svg")
        && let Some(catpaw_paint::BackgroundImage::Vector {
            width,
            height,
            ratio,
            render,
            ..
        }) = crate::svg_raster::background(bytes)
        && (width.is_none() || height.is_none())
    {
        let (w, h) = svg_natural_size(width, height, ratio, 1.);
        if w > 0 && h > 0 && w <= 16384 && h <= 16384 && u64::from(w) * u64::from(h) <= 16_777_216 {
            return render(w as f32, h as f32, w, h);
        }
        return None;
    }
    crate::raster_images::still(bytes, 16384)
}

/// Decode a page-owned Blob into an unconnected canvas in the same realm.
/// The input has already passed through the browser's fetch/Blob policy.
pub fn decode_blob(cx: &mut Cx<'_>, blob: ObjectId) -> Fallible<NodeId> {
    let (bytes, _) = crate::file_api::blob_contents(cx, blob)?;
    let image = decode_image(&bytes)
        .ok_or_else(|| Exception::invalid_state("The image could not be decoded"))?;
    let node = cx
        .page
        .dom
        .borrow_mut()
        .create_html_element("canvas", vec![]);
    crate::element::set_attr(cx, node, "width", image.width().to_string())?;
    crate::element::set_attr(cx, node, "height", image.height().to_string())?;
    let mut canvas = Canvas2d::new(1, 1);
    if let Some(space) = png_source_space(&bytes) {
        // Keep the decoded samples in their source primaries. The bitmap
        // snapshot uses a floating point P3 surface for Adobe RGB, whose
        // gamut extends outside both unorm8 canvas color spaces.
        canvas.raster_space = space;
        canvas.float16 = space == ColorSpace::A98Rgb;
    }
    canvas.replace_bitmap(image);
    cx.page
        .canvases
        .bitmaps
        .borrow_mut()
        .insert(node, Rc::new(RefCell::new(canvas)));
    Ok(node)
}

/// The embedder can fetch an image for display without granting scripts
/// access to its pixels. Use native request state even in this path so
/// changes of srcset can replace dimensions and invalidate layout.
pub fn external_image(cx: &mut Cx<'_>, url: &str, width: u32, height: u32) {
    let options = crate::media::device(cx.page);
    let base = cx.page.base_url();
    let elements: Vec<_> = {
        let dom = cx.dom();
        dom.descendants(dom.document())
            .filter(|&n| dom.is_html_element(n, "img"))
            .take(128)
            .collect()
    };
    for node in elements {
        let density = {
            let dom = cx.dom();
            if !dom.contains(node) || !dom.is_connected(node) {
                continue;
            }
            let auto = cx.page.canvases.auto_sizes.borrow().get(&node).copied();
            let Some((src, density)) =
                crate::responsive::source_with_size(&dom, node, &options, auto)
            else {
                continue;
            };
            if !base.join(src).is_ok_and(|src| src.as_str() == url) {
                continue;
            }
            density
        };
        let cache = &cx.page.canvases;
        if let Some(sizes) = cache.intrinsic.get() {
            sizes.remove(node);
        }
        let serial = cache.sequence.get().wrapping_add(1);
        cache.sequence.set(serial);
        cache.requests.borrow_mut().insert(
            node,
            ImageRequest {
                picture: picture_sources(&cx.dom(), node),
                url: url.to_owned(),
                density,
                serial,
                done: true,
                external_size: Some((
                    crate::corrected_size(width, density),
                    crate::corrected_size(height, density),
                )),
                cross_origin: None,
                policy: image_referrer_policy(cx.page, node),
                network: false,
                pixels: None,
                preview: None,
                origin_clean: url.starts_with("data:"),
            },
        );
        crate::layout::invalidate_resources(cx.page);
        crate::events::fire(
            cx,
            catpaw_js::EventTargetRef::Node(node),
            if width > 0 && height > 0 {
                "load"
            } else {
                "error"
            },
            false,
            false,
        );
    }
}

// A picture's source set includes only the sources before this image.
// A relevant mutation may select the same URL and still require a new
// load event. Ignore following siblings and unrelated attributes.
fn picture_sources(dom: &catpaw_dom::Dom, node: NodeId) -> Option<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let parent = dom.parent_element(node)?;
    if !dom.is_html_element(parent, "picture") {
        return None;
    }
    let mut state = DefaultHasher::new();
    parent.hash(&mut state);
    for source in dom.child_elements(parent).take_while(|&n| n != node) {
        if dom.is_html_element(source, "source") {
            source.hash(&mut state);
            for attr in ["srcset", "sizes", "media", "type"] {
                dom.attr(source, attr).hash(&mut state);
            }
        }
    }
    Some(state.finish())
}

pub(crate) fn image_button(dom: &catpaw_dom::Dom, node: NodeId) -> bool {
    dom.is_html_element(node, "input")
        && dom
            .attr(node, "type")
            .is_some_and(|v| v.eq_ignore_ascii_case("image"))
}

fn svg_image(dom: &catpaw_dom::Dom, node: NodeId) -> bool {
    dom.element(node)
        .is_some_and(|e| e.name.ns == catpaw_dom::ns!(svg) && &*e.name.local == "image")
}

// Attribute conversion precedes the actual DOM write. Read the final
// attributes in the queued task, so repeated assignments are coalesced
// by source selection, and failed writes never request the proposed URL.
pub fn queue_source_update(page: &PageState, node: NodeId, attr: &str) {
    let dom = page.dom.borrow();
    let svg = attr == "href" && svg_image(&dom, node);
    let input = matches!(attr, "src" | "type") && dom.is_html_element(node, "input");
    if !input && !svg {
        return;
    }
    drop(dom);
    event_loop::queue_task(page, "image source selection", move |cx| {
        if !cx.dom().contains(node) {
            return;
        }
        if input && !image_button(&cx.dom(), node) {
            discard_image(cx.page, node);
        } else {
            load_image(cx.page, node);
        }
    });
}

/// A changed or removed source can change the winner for a following img.
pub(crate) fn update_picture(page: &PageState, parent: NodeId) {
    let images: Vec<_> = {
        let dom = page.dom.borrow();
        if !dom.is_html_element(parent, "picture") {
            return;
        }
        dom.child_elements(parent)
            .filter(|&n| dom.is_html_element(n, "img"))
            .collect()
    };
    for n in images {
        load_image(page, n);
    }
}

/// A same-origin document mirror has nodes in the caller's arena. Its
/// requests and decoded pixels belong to the active child document.
/// Check the source and the element path before reading that state.
fn mirrored_image(page: &PageState, node: NodeId) -> Option<(Rc<PageState>, NodeId)> {
    let document = {
        let dom = page.dom.borrow();
        let doc = dom.owner_document(node);
        if doc == dom.document() {
            return None;
        }
        doc
    };
    let owner = page.frames.document_owner(document)?;
    let peer = crate::frames::peer_page(page, document)?;
    if !page.frames.viewing_source(owner, &peer.dom) {
        return None;
    }
    let view = page.dom.borrow();
    let mut path = Vec::new();
    let mut current = node;
    while current != document {
        let parent = view.parent(current)?;
        let index = view.child_elements(parent).position(|el| el == current)?;
        path.push((index, current));
        current = parent;
    }
    let child = peer.dom.try_borrow().ok()?;
    let mut id = child.document();
    for (index, mirror) in path.into_iter().rev() {
        id = child.child_elements(id).nth(index)?;
        let (a, b) = (view.element(mirror)?, child.element(id)?);
        if a.name != b.name || a.attrs != b.attrs {
            return None;
        }
    }
    drop(child);
    Some((peer, id))
}

pub fn image_element_info(page: &PageState, node: NodeId) -> (u32, u32, bool, String) {
    if let Some((peer, id)) = mirrored_image(page, node) {
        return peer.canvases.natural_info(id);
    }
    page.canvases.natural_info(node)
}

pub fn image_dimensions(page: &PageState, node: NodeId) -> (u32, u32) {
    let (width, height, ..) = image_element_info(page, node);
    crate::layout::with_layout(page, |tree, dom| {
        if let Some(id) = tree.box_of(node) {
            let content = tree.content_box(id);
            return (content.width.round() as u32, content.height.round() as u32);
        }
        let dim = |name| dom.attr(node, name).and_then(catpaw_dom::canvas_dimension);
        (
            dim("width").unwrap_or(width),
            dim("height").unwrap_or(height),
        )
    })
}

/// Start an image load during parsing or on a dynamic src assignment.
/// Network bitmaps carry the CORS result of their own response chain.
pub(crate) fn load_image(page: &PageState, node: NodeId) {
    select_image(page, node, false);
}

pub(crate) fn resume_lazy(page: &PageState) {
    // A change to the rendered box, object fit or dimension attributes can
    // select another candidate even after a lazy image has finished loading.
    // Coalesce these checks with the normal post-task intersection check.
    let cache = &page.canvases;
    if !cache.auto_sizes.borrow().is_empty() {
        let version = crate::layout::geometry_version(page);
        if cache.auto_version.replace(Some(version)) != Some(version) {
            let rendered: Vec<_> = {
                let dom = page.dom.borrow();
                let waiting = cache.lazy.borrow();
                let mut sizes = cache.auto_sizes.borrow_mut();
                sizes.retain(|&node, _| dom.contains(node) && dom.is_connected(node));
                sizes
                    .keys()
                    .filter(|n| !waiting.contains(n))
                    .copied()
                    .collect()
            };
            for node in rendered {
                select_image(page, node, true);
            }
        }
    }
    if cache.lazy.borrow().is_empty() {
        return;
    }
    let waiting: Vec<_> = page.canvases.lazy.borrow().iter().copied().collect();
    for node in waiting {
        let connected = {
            let dom = page.dom.borrow();
            dom.contains(node) && dom.is_connected(node)
        };
        if connected && crate::intersection_observer::near_viewport(page, node) {
            select_image(page, node, true);
        }
    }
}

// The HTML enumerated attribute is one keyword, unlike the list of
// fallback policies accepted by the HTTP Referrer-Policy header.
fn image_referrer_policy(page: &PageState, node: NodeId) -> web::ReferrerPolicy {
    page.dom
        .borrow()
        .attr(node, "referrerpolicy")
        .and_then(|value| crate::referrer::from_token(&value.to_ascii_lowercase()))
        .unwrap_or(web::ReferrerPolicy::Empty)
}

pub(crate) fn discard_image(page: &PageState, node: NodeId) {
    let cache = &page.canvases;
    if cache.requests.borrow_mut().remove(&node).is_some() {
        cache.lazy.borrow_mut().remove(&node);
        cache.auto_sizes.borrow_mut().remove(&node);
        if let Some(sizes) = cache.intrinsic.get() {
            sizes.remove(node);
        }
        crate::layout::invalidate_resources(page);
    }
}

fn select_image(page: &PageState, node: NodeId, resuming: bool) {
    if !page.config.load_images {
        return;
    }
    let (selected, empty_src) = {
        let dom = page.dom.borrow();
        if !dom.contains(node) {
            return;
        }
        let selected = if dom.is_html_element(node, "img") {
            let options = crate::media::device(page);
            // Keep the last rendered automatic size while hidden. Moving to
            // eager resumes an already selected deferred request.
            let cache = &page.canvases;
            let lazy = dom
                .attr(node, "loading")
                .is_some_and(|s| s.eq_ignore_ascii_case("lazy"));
            let auto = if dom
                .attr(node, "sizes")
                .is_some_and(crate::responsive::starts_with_auto)
                && dom.is_connected(node)
                && (lazy || cache.lazy.borrow().contains(&node))
            {
                if !lazy {
                    // Resume the selected request once. Eager images must
                    // not participate in further automatic size updates.
                    cache.auto_sizes.borrow_mut().remove(&node)
                } else {
                    if resuming && let Some(size) = crate::responsive::measure_auto_size(page, node)
                    {
                        cache.auto_sizes.borrow_mut().insert(node, size);
                    }
                    cache.auto_sizes.borrow().get(&node).copied()
                }
            } else {
                if !cache.auto_sizes.borrow().is_empty() {
                    cache.auto_sizes.borrow_mut().remove(&node);
                }
                None
            };
            crate::responsive::source_with_size(&dom, node, &options, auto)
                .map(|(src, density)| (src.to_owned(), density))
        } else if image_button(&dom, node) {
            dom.attr(node, "src")
                .filter(|s| !s.trim().is_empty())
                .map(|s| (s.to_owned(), 1.))
        } else if svg_image(&dom, node) {
            dom.element(node)
                .and_then(|e| {
                    e.attr("href")
                        .or_else(|| e.attr_ns(&catpaw_dom::ns!(xlink), "href"))
                })
                .filter(|s| !s.trim().is_empty() && !s.trim_start().starts_with('#'))
                .map(|s| (s.to_owned(), 1.))
        } else if let Some(src) = crate::frames::image_embed(&dom, node) {
            if !dom.is_connected(node) {
                return;
            }
            Some((src.to_owned(), 1.))
        } else {
            return;
        };
        (
            selected,
            dom.attr(node, "src").is_some_and(|s| s.trim().is_empty()),
        )
    };
    let cache = &page.canvases;
    cache.document.get_or_init(|| Rc::downgrade(&page.dom));
    let was_deferred = cache.lazy.borrow_mut().remove(&node);
    let Some((src, density)) = selected else {
        discard_image(page, node);
        if empty_src {
            event_loop::queue_task(page, "empty image", move |cx| {
                if cx.dom().contains(node)
                    && !cx.page.canvases.requests.borrow().contains_key(&node)
                {
                    crate::events::fire(
                        cx,
                        catpaw_js::EventTargetRef::Node(node),
                        "error",
                        false,
                        false,
                    );
                }
            });
        }
        return;
    };
    let Some(url) = page.resolve_document_url(src.trim()) else {
        discard_image(page, node);
        event_loop::queue_task(page, "invalid image URL", move |cx| {
            if cx.dom().contains(node) && !cx.page.canvases.requests.borrow().contains_key(&node) {
                crate::events::fire(
                    cx,
                    catpaw_js::EventTargetRef::Node(node),
                    "error",
                    false,
                    false,
                );
            }
        });
        return;
    };
    let network = matches!(url.scheme(), "http" | "https");
    if !network && !matches!(url.scheme(), "data" | "blob") {
        discard_image(page, node);
        return;
    }
    let cross_origin = page
        .dom
        .borrow()
        .attr(node, "crossorigin")
        .map(|v| v.eq_ignore_ascii_case("use-credentials"));
    let policy = image_referrer_policy(page, node);
    let picture = picture_sources(&page.dom.borrow(), node);
    let same_resource = cache.requests.borrow().get(&node).is_some_and(|r| {
        r.picture == picture
            && r.url == url.as_str()
            && r.cross_origin == cross_origin
            && r.policy == policy
    });
    let same_request = same_resource
        && cache
            .requests
            .borrow()
            .get(&node)
            .is_some_and(|r| r.density == density);
    if resuming
        && same_resource
        && !was_deferred
        && !same_request
        && cache.auto_sizes.borrow().contains_key(&node)
    {
        // Density corrections on the same selected resource do not cause a
        // second fetch or another load event.
        if let Some(request) = cache.requests.borrow_mut().get_mut(&node) {
            request.density = density;
        }
        if cache.image_decoded(node) {
            cache.record_intrinsic(page, node);
        }
        crate::layout::invalidate_resources(page);
        return;
    }
    if !was_deferred && same_request {
        return;
    }
    if let Some(sizes) = cache.intrinsic.get() {
        sizes.remove(node);
    }
    let available = cache
        .available
        .borrow()
        .get(&(url.to_string(), cross_origin))
        .cloned();
    let cached =
        available.is_some() || (!network && cache.images.borrow().contains_key(url.as_str()));
    let lazy = page
        .dom
        .borrow()
        .attr(node, "loading")
        .is_some_and(|v| v.eq_ignore_ascii_case("lazy"));
    let needs_measurement = lazy
        && cached
        && page
            .dom
            .borrow()
            .attr(node, "sizes")
            .is_some_and(crate::responsive::starts_with_auto)
        && !cache.auto_sizes.borrow().contains_key(&node);
    let defer = lazy && (!cached || needs_measurement) && !resuming && !page.config.sandbox_scripts;
    let serial = if same_request && was_deferred {
        cache.image_serial(node)
    } else {
        let n = cache.sequence.get().wrapping_add(1);
        cache.sequence.set(n);
        n
    };
    cache.requests.borrow_mut().insert(
        node,
        ImageRequest {
            picture,
            url: url.as_str().to_owned(),
            density,
            done: cached,
            serial,
            external_size: None,
            cross_origin,
            policy,
            network,
            origin_clean: available.as_ref().is_some_and(|v| v.clean) || !network,
            pixels: available.map(|v| v.pixels),
            preview: None,
        },
    );
    crate::layout::invalidate_resources(page);
    if defer {
        cache.lazy.borrow_mut().insert(node);
        return;
    }
    let blocking = !lazy;
    if blocking {
        crate::scripting::block_load(page);
    }
    let request = PendingImage {
        node,
        serial,
        url,
        blocking,
        cross_origin,
        policy,
    };
    if !cached && cache.active.get() >= MAX_ACTIVE_IMAGES {
        cache.waiting.borrow_mut().push_back(request);
    } else {
        start_image(page, request, cached);
    }
}

// Limit concurrent fetches, not the number of image elements over a
// document's lifetime. Queued eager requests already hold a load blocker.
const MAX_ACTIVE_IMAGES: usize = 128;

struct PendingImage {
    node: NodeId,
    serial: usize,
    url: url::Url,
    blocking: bool,
    cross_origin: Option<bool>,
    policy: web::ReferrerPolicy,
}

fn resume_images(page: &PageState) {
    let cache = &page.canvases;
    while cache.active.get() < MAX_ACTIVE_IMAGES {
        let Some(request) = cache.waiting.borrow_mut().pop_front() else {
            break;
        };
        if cache.image_serial(request.node) != request.serial
            || !page.dom.borrow().contains(request.node)
        {
            if request.blocking {
                crate::scripting::unblock_load(page);
            }
            continue;
        }
        start_image(page, request, false);
    }
}

fn start_image(page: &PageState, request: PendingImage, cached: bool) {
    let PendingImage {
        node,
        serial,
        url,
        blocking,
        cross_origin,
        policy,
    } = request;
    if !cached {
        let active = &page.canvases.active;
        active.set(active.get() + 1);
    }
    let finish = move |cx: &mut Cx<'_>, url: &str| {
        let cache = &cx.page.canvases;
        if cache
            .requests
            .borrow()
            .get(&node)
            .is_some_and(|r| r.serial == serial && r.url == url)
            && cx.dom().contains(node)
        {
            if let Some(entry) = cache.requests.borrow_mut().get_mut(&node) {
                entry.done = true;
            }
            crate::layout::invalidate_resources(cx.page);
            let event = if cache.image_decoded(node) {
                cache.record_intrinsic(cx.page, node);
                "load"
            } else {
                "error"
            };
            crate::events::fire(
                cx,
                catpaw_js::EventTargetRef::Node(node),
                event,
                false,
                false,
            );
        }
        if !cached {
            cache.active.set(cache.active.get() - 1);
            resume_images(cx.page);
        }
        if blocking {
            crate::scripting::unblock_load(cx.page);
        }
    };
    if cached {
        event_loop::queue_task(page, "cached image", move |cx| finish(cx, url.as_str()));
        return;
    }
    if matches!(url.scheme(), "http" | "https") {
        let selected = url.to_string();
        let candidate_list = {
            let dom = page.dom.borrow();
            dom.attr(node, "srcset")
                .is_some_and(|s| !s.trim().is_empty())
                || dom
                    .parent_element(node)
                    .is_some_and(|p| dom.is_html_element(p, "picture"))
        };
        crate::cors::fetch_resource(
            page,
            url,
            cross_origin,
            if candidate_list { "imageset" } else { "image" },
            policy,
            move |cx, result| {
                let cache = &cx.page.canvases;
                if let Ok((bytes, clean)) = result
                    && cache.image_serial(node) == serial
                    && cache.image_bytes.get() < 64 * 1024 * 1024
                {
                    let Some((pixels, total)) = cache.decode_bitmap(&bytes, cx.page.clock.peek())
                    else {
                        let used = cache.image_bytes.get();
                        let budget = crate::raster_images::IMAGE_BYTES.saturating_sub(used);
                        if let Some(partial) = crate::raster_images::preview(&bytes, 16384, budget)
                            && let Some(entry) = cache.requests.borrow_mut().get_mut(&node)
                            && entry.serial == serial
                        {
                            cache.image_bytes.set(used + partial.data().len());
                            entry.preview = Some(std::sync::Arc::new(partial));
                        } else {
                            cache.record_empty_vector(node, serial, &bytes, clean);
                        }
                        finish(cx, &selected);
                        return;
                    };
                    if total <= 64 * 1024 * 1024
                        && let Some(entry) = cache.requests.borrow_mut().get_mut(&node)
                    {
                        entry.origin_clean = clean;
                        entry.pixels = Some(pixels.clone());
                        cache.available.borrow_mut().insert(
                            (selected.clone(), cross_origin),
                            AvailableImage { pixels, clean },
                        );
                        cache.image_bytes.set(total);
                        if clean
                            && total + bytes.len() <= 64 * 1024 * 1024
                            && let Some(vector) = crate::svg_raster::background(&bytes)
                        {
                            cache.vectors.borrow_mut().insert(selected.clone(), vector);
                            cache.image_bytes.set(total + bytes.len());
                        }
                    }
                }
                finish(cx, &selected);
            },
        );
    } else {
        let req = crate::net::NetRequest::get(url.clone(), crate::net::RequestKind::Other);
        crate::net::start_request(page, req, move |cx, result| {
            if let Ok(resp) = result {
                let cache = &cx.page.canvases;
                cache.store_image_at(url.as_str(), &resp.body, cx.page.clock.peek());
                if cache.image(url.as_str()).is_none() {
                    cache.record_empty_vector(node, serial, &resp.body, true);
                }
            }
            finish(cx, url.as_str());
        });
    }
}

// CSS Images, default sizing algorithm. Only natural dimensions are
// density-corrected. Missing axes use the default object size, or the
// largest rectangle of the given ratio contained by that size.
fn svg_natural_size(
    width: Option<f32>,
    height: Option<f32>,
    ratio: Option<f32>,
    density: f32,
) -> (u32, u32) {
    let scale = if density > 0. { density } else { 1. };
    let w = width.map(|n| n / scale);
    let h = height.map(|n| n / scale);
    let (w, h) = match (w, h, ratio) {
        (Some(w), None, Some(r)) => (w, w / r),
        (None, Some(h), Some(r)) => (h * r, h),
        (None, None, Some(r)) => ((150. * r).min(300.), (300. / r).min(150.)),
        _ => (w.unwrap_or(300.), h.unwrap_or(150.)),
    };
    (w.round() as u32, h.round() as u32)
}

impl Canvases {
    // The bitmap-only size callback cannot distinguish a missing SVG
    // dimension from a default size or express the absence of a ratio.
    fn record_intrinsic(&self, page: &PageState, node: NodeId) {
        let size = if let Some((
            catpaw_paint::BackgroundImage::Vector {
                width,
                height,
                ratio,
                ..
            },
            density,
        )) = self.vector_for(node)
        {
            let scale = if density > 0. { density } else { 1. };
            catpaw_layout::Intrinsic {
                width: width.map(|v| v / scale),
                height: height.map(|v| v / scale),
                ratio,
                default_width: 300.,
                default_height: 150.,
            }
        } else if crate::frames::image_embed(&page.dom.borrow(), node).is_some()
            || image_button(&page.dom.borrow(), node)
        {
            let (width, height, ..) = self.natural_info(node);
            catpaw_layout::Intrinsic {
                width: Some(width as f32),
                height: Some(height as f32),
                ratio: (height > 0).then(|| width as f32 / height as f32),
                default_width: 300.,
                default_height: 150.,
            }
        } else {
            return;
        };
        self.intrinsic
            .get_or_init(|| catpaw_layout::svg::ImageSizes::new(&page.dom))
            .insert(node, size);
    }

    // A valid SVG whose intrinsic size has a zero axis has no pixmap.
    // Keep its dimensions and load state distinct from a broken image.
    fn record_empty_vector(&self, node: NodeId, serial: usize, bytes: &[u8], clean: bool) {
        if let Some(catpaw_paint::BackgroundImage::Vector {
            width,
            height,
            ratio,
            ..
        }) = crate::svg_raster::background(bytes)
            && (width == Some(0.) || height == Some(0.))
            && let Some(request) = self.requests.borrow_mut().get_mut(&node)
            && request.serial == serial
        {
            request.external_size = Some(svg_natural_size(width, height, ratio, request.density));
            request.origin_clean = clean;
        }
    }

    /// Layout currently accepts just a pair of dimensions and derives a
    /// ratio from it. For SVG without a natural ratio, resolve independent
    /// absolute HTML dimensions before handing it that pair. A specified
    /// width must not scale the fallback height, or vice versa.
    pub fn image_info(&self, el: NodeId) -> (u32, u32, bool, String) {
        let (mut w, mut h, done, url) = self.natural_info(el);
        if done
            && self.vector_for(el).is_some_and(|image| {
                matches!(
                    image.0,
                    catpaw_paint::BackgroundImage::Vector { ratio: None, .. }
                )
            })
            && let Some(document) = self.document.get().and_then(std::rc::Weak::upgrade)
            && let Ok(dom) = document.try_borrow()
        {
            let absolute = |name| {
                let raw = dom
                    .attr(el, name)?
                    .trim_start_matches([' ', '\t', '\n', '\r', '\x0c']);
                let end = raw.bytes().take_while(u8::is_ascii_digit).count();
                if !matches!(raw[end..].trim(), "" | "px") {
                    return None;
                }
                raw[..end].parse::<u32>().ok().filter(|&v| v > 0)
            };
            w = absolute("width").unwrap_or(w);
            h = absolute("height").unwrap_or(h);
        }
        (w, h, done, url)
    }

    fn natural_info(&self, el: NodeId) -> (u32, u32, bool, String) {
        let requests = self.requests.borrow();
        let Some(r) = requests.get(&el) else {
            return (0, 0, true, String::new());
        };
        let corrected = |v| crate::corrected_size(v, r.density);
        let current = if r.done { r.url.clone() } else { String::new() };
        if let Some((w, h)) = r.external_size {
            (w, h, true, current)
        } else if r.origin_clean
            && (!r.network || r.pixels.is_some())
            && let Some(catpaw_paint::BackgroundImage::Vector {
                width,
                height,
                ratio,
                ..
            }) = self.vectors.borrow().get(&r.url)
        {
            let (w, h) = svg_natural_size(*width, *height, *ratio, r.density);
            (w, h, r.done, current)
        } else if let Some(p) = self.image_for(el) {
            (corrected(p.width()), corrected(p.height()), r.done, current)
        } else {
            (0, 0, r.done, current)
        }
    }
    /// A decoded vector may have either or both dimensions equal to zero.
    pub fn image_decoded(&self, el: NodeId) -> bool {
        self.requests.borrow().get(&el).is_some_and(|entry| {
            entry.done
                && (entry.external_size.is_some()
                    || if entry.network {
                        entry.pixels.is_some()
                    } else {
                        self.images.borrow().contains_key(&entry.url)
                    })
        })
    }
    pub fn image_serial(&self, el: NodeId) -> usize {
        self.requests.borrow().get(&el).map_or(0, |r| r.serial)
    }
    pub fn requested_image(&self, url: &str) -> bool {
        self.requests.borrow().values().any(|r| r.url == url)
    }
    pub fn image_for(&self, el: NodeId) -> Option<std::sync::Arc<Pixmap>> {
        let requests = self.requests.borrow();
        let entry = requests.get(&el)?;
        if entry.network {
            entry.pixels.clone()
        } else {
            self.image(&entry.url)
        }
    }
    /// Only display uses the animation clock. Canvas reads of an image
    /// source keep the default image and the original origin-clean flag.
    pub fn display_image(&self, node: NodeId, now: f64) -> Option<std::sync::Arc<Pixmap>> {
        if let Some(preview) = self
            .requests
            .borrow()
            .get(&node)
            .and_then(|r| r.preview.clone())
        {
            return Some(preview);
        }
        let original = self.image_for(node)?;
        let key = std::sync::Arc::as_ptr(&original) as usize;
        if let Some(sequence) = self.animations.borrow().get(&key) {
            return Some(sequence.at(now));
        }
        Some(original)
    }

    fn decode_bitmap(&self, bytes: &[u8], now: f64) -> Option<(std::sync::Arc<Pixmap>, usize)> {
        let used = self.image_bytes.get();
        let free = crate::raster_images::IMAGE_BYTES.checked_sub(used)?;
        if let Some(sequence) = crate::raster_images::animation(bytes, now, free, 16384) {
            let image = sequence.first();
            let total = used + sequence.bytes;
            self.animations
                .borrow_mut()
                .insert(std::sync::Arc::as_ptr(&image) as usize, sequence);
            return Some((image, total));
        }
        let mut pixels = decode_image(bytes)?;
        let len = pixels.data().len();
        if len > free {
            return None;
        }
        if let Some(space) = png_source_space(bytes) {
            let original = (len <= free / 2).then(|| pixels.clone());
            canvas::convert_pixmap(&mut pixels, space, ColorSpace::Srgb);
            if let Some(original) = original {
                let display = std::sync::Arc::new(pixels);
                self.wide_sources.borrow_mut().insert(
                    std::sync::Arc::as_ptr(&display) as usize,
                    WideSource {
                        display: display.clone(),
                        original,
                        space,
                    },
                );
                return Some((display, used + 2 * len));
            }
        }
        Some((std::sync::Arc::new(pixels), used + len))
    }

    pub fn image(&self, url: &str) -> Option<std::sync::Arc<Pixmap>> {
        self.images.borrow().get(url).cloned()
    }
    pub fn vector(&self, url: &str) -> Option<catpaw_paint::BackgroundImage> {
        self.vectors.borrow().get(url).cloned()
    }
    pub fn vector_for(&self, node: NodeId) -> Option<(catpaw_paint::BackgroundImage, f32)> {
        let requests = self.requests.borrow();
        let request = requests.get(&node)?;
        if !request.origin_clean || (request.network && request.pixels.is_none()) {
            return None;
        }
        Some((self.vector(&request.url)?, request.density))
    }

    pub fn has_context(&self, node: NodeId) -> bool {
        self.contexts.borrow().contains_key(&node)
    }
    pub fn float_canvas(&self, node: NodeId) -> bool {
        self.bitmaps
            .borrow()
            .get(&node)
            .is_some_and(|bitmap| bitmap.borrow().float16)
    }
    pub fn snapshot_space(&self, node: NodeId) -> Space {
        self.bitmaps
            .borrow()
            .get(&node)
            .map_or(Space::Srgb, |v| match v.borrow().raster_space {
                ColorSpace::DisplayP3 | ColorSpace::A98Rgb => Space::DisplayP3,
                ColorSpace::DisplayP3Linear => Space::DisplayP3Linear,
                ColorSpace::SrgbLinear => Space::SrgbLinear,
                _ => Space::Srgb,
            })
    }
    pub fn origin_clean(&self, node: NodeId) -> bool {
        self.bitmaps
            .borrow()
            .get(&node)
            .is_none_or(|v| v.borrow().origin_clean)
    }
    pub fn taint(&self, node: NodeId) {
        if let Some(bitmap) = self.bitmaps.borrow().get(&node) {
            bitmap.borrow_mut().origin_clean = false;
        }
    }
    pub fn clear_pixels(&self, node: NodeId) {
        if let Some(bitmap) = self.bitmaps.borrow().get(&node) {
            bitmap.borrow_mut().clear_bitmap();
        }
    }
    /// Only the embedding browser may supply an already authorized image.
    pub fn store_image(&self, url: &str, bytes: &[u8]) {
        self.store_image_at(url, bytes, 0.0);
    }

    pub fn store_image_at(&self, url: &str, bytes: &[u8], now: f64) {
        let mut images = self.images.borrow_mut();
        if images.contains_key(url) || self.image_bytes.get() >= 64 * 1024 * 1024 {
            return;
        }
        let Some((pix, total)) = self.decode_bitmap(bytes, now) else {
            return;
        };
        if total <= 64 * 1024 * 1024 {
            if total + bytes.len() <= 64 * 1024 * 1024
                && let Some(vector) = crate::svg_raster::background(bytes)
            {
                self.vectors.borrow_mut().insert(url.to_owned(), vector);
                self.image_bytes.set(total + bytes.len());
            } else {
                self.image_bytes.set(total);
            }
            images.insert(url.to_owned(), pix);
        }
    }
    /// The bitmap of a canvas element, if a context was ever made.
    pub fn pixmap(&self, node: NodeId) -> Option<Pixmap> {
        self.bitmaps
            .borrow()
            .get(&node)
            .map(|c| c.borrow().snapshot_in(ColorSpace::Srgb).into_owned())
    }
}

type StyleObject = Option<web::StringOrCanvasGradientOrCanvasPattern>;

struct SavedStyles {
    fill: StyleObject,
    stroke: StyleObject,
    direction: web::CanvasDirection,
    smoothing: (bool, web::ImageSmoothingQuality),
}

pub struct ContextObject {
    canvas: NodeId,
    bitmap: Rc<RefCell<Canvas2d>>,
    /// The gradient or pattern object `fillStyle`/`strokeStyle` were set
    /// to, when not a color (colors are read back from the bitmap state).
    fill_object: RefCell<StyleObject>,
    stroke_object: RefCell<StyleObject>,
    /// Those objects as `save()` stacked them.
    style_stack: RefCell<Vec<SavedStyles>>,
    smoothing: Cell<(bool, web::ImageSmoothingQuality)>,
    color_space: Space,
    will_read_frequently: bool,
    direction: Cell<web::CanvasDirection>,
}
platform_object!(ContextObject, CanvasRenderingContext2D);

pub struct GradientObject {
    space: ColorSpace,
    style: RefCell<Style>,
    modern: Cell<bool>,
    interpolated: RefCell<Option<Style>>,
}
platform_object!(GradientObject, CanvasGradient);

pub struct PatternObject {
    origin_clean: bool,
    style: Style,
}
platform_object!(PatternObject, CanvasPattern);

pub struct Path2DObject {
    path: RefCell<Path2d>,
}
platform_object!(Path2DObject, Path2D);

pub struct TextMetricsObject {
    metrics: canvas::TextMetrics,
}
platform_object!(TextMetricsObject, TextMetrics);

pub struct ImageDataObject {
    color_space: Space,
    format: Format,
    width: u32,
    height: u32,
    data: Vec<u8>,
}
platform_object!(ImageDataObject, ImageData);

fn size_attr(page: &PageState, el: NodeId, name: &str, default: u32) -> u32 {
    page.dom
        .borrow()
        .attr(el, name)
        .and_then(catpaw_dom::canvas_dimension)
        .unwrap_or(default)
}

/// The canvas's bitmap, made at the element's size on first use.
fn bitmap_of(page: &PageState, el: NodeId) -> Rc<RefCell<Canvas2d>> {
    if let Some(b) = page.canvases.bitmaps.borrow().get(&el) {
        return b.clone();
    }
    let width = size_attr(page, el, "width", DEFAULT_WIDTH);
    let height = size_attr(page, el, "height", DEFAULT_HEIGHT);
    let bitmap = Rc::new(RefCell::new(Canvas2d::new(width, height)));
    page.canvases
        .bitmaps
        .borrow_mut()
        .insert(el, bitmap.clone());
    bitmap
}

/// A `width` or `height` attribute changed: the bitmap starts over at
/// the new size, as the spec says.
pub(crate) fn size_changed(page: &PageState, el: NodeId) {
    let bitmap = page.canvases.bitmaps.borrow().get(&el).cloned();
    if let Some(bitmap) = bitmap {
        let width = size_attr(page, el, "width", DEFAULT_WIDTH);
        let height = size_attr(page, el, "height", DEFAULT_HEIGHT);
        bitmap.borrow_mut().reset(width, height);
    }
    let context = page.canvases.contexts.borrow().get(&el).copied();
    if let Some(context) = context {
        page.try_with::<ContextObject, _>(context, reset_styles);
    }
}

fn reset_styles(c: &mut ContextObject) {
    *c.fill_object.borrow_mut() = None;
    *c.stroke_object.borrow_mut() = None;
    c.style_stack.borrow_mut().clear();
    c.smoothing.set((true, web::ImageSmoothingQuality::Low));
    c.direction.set(web::CanvasDirection::Inherit);
}

/// What a style attribute reports: the color the bitmap holds, or the
/// object it was set to.
fn style_report(c: &ContextObject, fill: bool) -> web::StringOrCanvasGradientOrCanvasPattern {
    let object = if fill {
        c.fill_object.borrow().clone()
    } else {
        c.stroke_object.borrow().clone()
    };
    let state = c.bitmap.borrow();
    let style = if fill {
        &state.state().fill
    } else {
        &state.state().stroke
    };
    match (style, object) {
        (Style::Color(_), Some(value @ web::StringOrCanvasGradientOrCanvasPattern::String(_))) => {
            value
        }
        (Style::Color(color), _) => {
            web::StringOrCanvasGradientOrCanvasPattern::String(canvas::serialize_color(*color))
        }
        (_, Some(object)) => object,
        // A gradient without its object: not reachable through the API.
        (_, None) => web::StringOrCanvasGradientOrCanvasPattern::String("#000000".to_string()),
    }
}

fn ctx<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&ContextObject) -> R) -> Fallible<R> {
    cx.page.with::<ContextObject, _>(this, |c| f(c))
}

fn with_canvas<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut Canvas2d) -> R) -> Fallible<R> {
    let (bitmap, fill, stroke) = ctx(cx, this, |c| {
        (
            c.bitmap.clone(),
            c.fill_object.borrow().clone(),
            c.stroke_object.borrow().clone(),
        )
    })?;
    let mut canvas = bitmap.borrow_mut();
    // Color stops remain live even when the gradient object was assigned
    // before the call to addColorStop.
    if let Some(style) = fill.as_ref().and_then(|s| style_from(cx, s)) {
        canvas.state_mut().fill = style;
    }
    if let Some(style) = stroke.as_ref().and_then(|s| style_from(cx, s)) {
        canvas.state_mut().stroke = style;
    }
    Ok(f(&mut canvas))
}

fn paint_space(space: Space) -> ColorSpace {
    match space {
        Space::Srgb => ColorSpace::Srgb,
        Space::SrgbLinear => ColorSpace::SrgbLinear,
        Space::DisplayP3 => ColorSpace::DisplayP3,
        Space::DisplayP3Linear => ColorSpace::DisplayP3Linear,
    }
}

pub fn context_color(cx: &Cx<'_>, this: ObjectId) -> Fallible<Space> {
    cx.page.with::<ContextObject, _>(this, |c| c.color_space)
}

pub fn image_format(cx: &Cx<'_>, this: ObjectId) -> Fallible<Format> {
    cx.page.with::<ImageDataObject, _>(this, |d| d.format)
}

pub fn context_format(cx: &Cx<'_>, this: ObjectId) -> Fallible<Format> {
    ctx(cx, this, |c| {
        if c.bitmap.borrow().float16 {
            Format::RgbaFloat16
        } else {
            Format::RgbaUnorm8
        }
    })
}

fn raster_space(cx: &Cx<'_>, this: ObjectId) -> Fallible<ColorSpace> {
    ctx(cx, this, |c| c.bitmap.borrow().raster_space)
}

pub fn read_frequently(cx: &Cx<'_>, this: ObjectId) -> Fallible<bool> {
    cx.page
        .with::<ContextObject, _>(this, |c| c.will_read_frequently)
}

pub fn settings(cx: &Cx<'_>, this: ObjectId) -> Fallible<(bool, [f64; 6])> {
    with_canvas(cx, this, |canvas| {
        let t = canvas.transform();
        (
            canvas.state().alpha,
            [t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from),
        )
    })
}

fn path_of(cx: &Cx<'_>, path: ObjectId) -> Fallible<Path2d> {
    cx.page
        .with::<Path2DObject, _>(path, |p| p.path.borrow().clone())
}

fn f(v: f64) -> f32 {
    v as f32
}

fn matrix(init: &web::DOMMatrix2DInit) -> Option<Transform> {
    let pick = |a: Option<f64>, m: Option<f64>, default: f64| -> Option<f64> {
        match (a, m) {
            (Some(a), Some(m)) if a != m && !(a.is_nan() && m.is_nan()) => None,
            (Some(a), _) => Some(a),
            (None, Some(m)) => Some(m),
            (None, None) => Some(default),
        }
    };
    Some(Transform::from_row(
        f(pick(init.a, init.m11, 1.0)?),
        f(pick(init.b, init.m12, 0.0)?),
        f(pick(init.c, init.m21, 0.0)?),
        f(pick(init.d, init.m22, 1.0)?),
        f(pick(init.e, init.m41, 0.0)?),
        f(pick(init.f, init.m42, 0.0)?),
    ))
}

fn resolve_style(
    cx: &Cx<'_>,
    this: ObjectId,
    value: &web::StringOrCanvasGradientOrCanvasPattern,
) -> Option<(Style, StyleObject, Option<[f32; 4]>)> {
    if let web::StringOrCanvasGradientOrCanvasPattern::String(text) = value {
        let base = if text.to_ascii_lowercase().contains("currentcolor") {
            let node = ctx(cx, this, |c| c.canvas).ok()?;
            if cx.dom().is_connected(node) {
                Some(crate::stylesheets::computed_value(
                    cx.page, node, None, "color",
                ))
            } else {
                None
            }
        } else {
            None
        };
        let dark = if text.to_ascii_lowercase().contains("light-dark(") {
            let node = ctx(cx, this, |c| c.canvas).ok()?;
            if cx.dom().is_connected(node) {
                let scheme =
                    crate::stylesheets::computed_value(cx.page, node, None, "color-scheme");
                let mut keywords = scheme
                    .split_ascii_whitespace()
                    .filter(|s| matches!(*s, "light" | "dark"));
                let first = keywords.next();
                first == Some("dark") && !keywords.any(|s| s == "light")
            } else {
                false
            }
        } else {
            false
        };
        let (color, serialized, components) =
            canvas::drawing_color_in(text, base.as_deref(), dark, raster_space(cx, this).ok()?)?;
        return Some((
            Style::Color(color),
            serialized.map(web::StringOrCanvasGradientOrCanvasPattern::String),
            Some(components),
        ));
    }
    style_from(cx, value).map(|style| (style, Some(value.clone()), None))
}

fn style_from(cx: &Cx<'_>, value: &web::StringOrCanvasGradientOrCanvasPattern) -> Option<Style> {
    match value {
        // Static color pixels are already in the saved canvas state.
        web::StringOrCanvasGradientOrCanvasPattern::String(_) => None,
        web::StringOrCanvasGradientOrCanvasPattern::CanvasGradient(id) => {
            cx.page.try_with::<GradientObject, _>(*id, |g| {
                if !g.modern.get() {
                    return g.style.borrow().clone();
                }
                g.interpolated
                    .borrow_mut()
                    .get_or_insert_with(|| g.style.borrow().clone().oklab_gradient())
                    .clone()
            })
        }
        web::StringOrCanvasGradientOrCanvasPattern::CanvasPattern(id) => cx
            .page
            .try_with::<PatternObject, _>(*id, |p| p.style.clone()),
    }
}

// The presentation pixmap of a float16 canvas is already clipped to its
// own gamut. Convert the straight-alpha samples before clipping to the
// destination gamut. Work a row at a time to bound scratch storage.
fn snapshot_pixels(bitmap: &Canvas2d, dest: ColorSpace) -> Pixmap {
    if bitmap.float16
        && bitmap.raster_space != dest
        && let Some(first) = bitmap.half_data(0, 0, bitmap.width(), 1)
    {
        let mut pixels = bitmap.pixmap().clone();
        let rows = std::iter::once(first).chain(
            (1..bitmap.height()).filter_map(|y| bitmap.half_data(0, y as i32, bitmap.width(), 1)),
        );
        for (row, source) in pixels
            .pixels_mut()
            .chunks_exact_mut(bitmap.width() as usize)
            .zip(rows)
        {
            let rgba = convert_image_data(
                source,
                (bitmap.raster_space, Format::RgbaFloat16),
                (dest, Format::RgbaUnorm8),
            );
            for (pixel, p) in row.iter_mut().zip(rgba.chunks_exact(4)) {
                *pixel = catpaw_paint::tiny_skia::ColorU8::from_rgba(p[0], p[1], p[2], p[3])
                    .premultiply();
            }
        }
        pixels
    } else {
        bitmap.snapshot_in(dest).into_owned()
    }
}

fn canvas_source(
    cx: &mut Cx<'_>,
    this: ObjectId,
    image: &web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement,
) -> Fallible<Option<(Pixmap, bool, Option<canvas::FloatImage>)>> {
    use web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement as Source;
    let dest = raster_space(cx, this)?;
    let wide = context_format(cx, this)? == Format::RgbaFloat16;
    let in_dest = |(mut image, clean)| {
        canvas::convert_pixmap(&mut image, ColorSpace::Srgb, dest);
        (image, clean, None)
    };
    match image {
        Source::HTMLCanvasElement(el) => {
            node::check(cx, *el)?;
            if size_attr(cx.page, *el, "width", DEFAULT_WIDTH) == 0
                || size_attr(cx.page, *el, "height", DEFAULT_HEIGHT) == 0
            {
                return Err(Exception::invalid_state("Empty source canvas"));
            }
            let bitmap = bitmap_of(cx.page, *el);
            readable(&bitmap.borrow())?;
            let bitmap = bitmap.borrow();
            Ok(Some((
                snapshot_pixels(&bitmap, dest),
                bitmap.origin_clean,
                if wide {
                    bitmap.float_snapshot(dest)
                } else {
                    None
                },
            )))
        }
        Source::HTMLVideoElement(el) => {
            node::check(cx, *el)?;
            Ok(crate::media_elements::video_frame(cx.page, *el).map(in_dest))
        }
        Source::HTMLImageElement(el) => {
            node::check(cx, *el)?;
            let images = &cx.page.canvases;
            let clean = images
                .requests
                .borrow()
                .get(el)
                .is_some_and(|r| r.origin_clean);
            let source = images.image_for(*el);
            if source.is_none()
                && images
                    .requests
                    .borrow()
                    .get(el)
                    .is_some_and(|r| r.done && !r.url.is_empty() && r.external_size.is_none())
            {
                return Err(Exception::invalid_state(
                    "The source image could not be decoded",
                ));
            }
            Ok(source.map(|p| {
                if dest != ColorSpace::Srgb
                    && let Some(wide) = images
                        .wide_sources
                        .borrow()
                        .get(&(std::sync::Arc::as_ptr(&p) as usize))
                {
                    debug_assert!(std::sync::Arc::ptr_eq(&wide.display, &p));
                    let mut pixels = wide.original.clone();
                    canvas::convert_pixmap(&mut pixels, wide.space, dest);
                    (pixels, clean, None)
                } else {
                    in_dest((p.as_ref().clone(), clean))
                }
            }))
        }
        _ => Ok(None),
    }
}

// ----------------------------------------------------------------- element

impl web::HTMLCanvasElementImpl for Web {
    fn width(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        crate::reflect::get_unsigned_long(cx, this, "width", DEFAULT_WIDTH, "none")
    }

    fn set_width(cx: &mut Cx<'_>, this: NodeId, value: u32) -> Fallible<()> {
        crate::reflect::set_unsigned_long(cx, this, "width", value, DEFAULT_WIDTH, "none")
    }

    fn height(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        crate::reflect::get_unsigned_long(cx, this, "height", DEFAULT_HEIGHT, "none")
    }

    fn set_height(cx: &mut Cx<'_>, this: NodeId, value: u32) -> Fallible<()> {
        crate::reflect::set_unsigned_long(cx, this, "height", value, DEFAULT_HEIGHT, "none")
    }

    fn get_context(
        cx: &mut Cx<'_>,
        this: NodeId,
        context_id: String,
        options: Value,
    ) -> Fallible<Option<ObjectId>> {
        node::check(cx, this)?;
        if context_id != "2d" {
            return Ok(None);
        }
        if let Some(id) = cx.page.canvases.contexts.borrow().get(&this) {
            return Ok(Some(*id));
        }
        let bitmap = bitmap_of(cx.page, this);
        if !matches!(options, Value::Undefined | Value::Null)
            && let Ok(Value::Bool(false)) = cx.script.get_property(&options, "alpha")
        {
            let mut image = bitmap.borrow_mut();
            image.state_mut().alpha = false;
            image.clear_bitmap();
        }
        let will_read_frequently = !matches!(options, Value::Undefined | Value::Null)
            && matches!(
                cx.script.get_property(&options, "willReadFrequently"),
                Ok(Value::Bool(true))
            );
        let mut color_space = Space::Srgb;
        let mut wide = false;
        if !matches!(options, Value::Undefined | Value::Null) {
            if let Value::String(space) = cx.script.get_property(&options, "colorSpace")? {
                color_space = Space::parse(&space)
                    .ok_or_else(|| Exception::type_error("Invalid canvas color space"))?;
            }
            wide = matches!(cx.script.get_property(&options, "colorType")?, Value::String(ty) if ty == "float16");
        }
        bitmap.borrow_mut().raster_space = paint_space(color_space);
        bitmap.borrow_mut().float16 = wide;
        let id = cx.page.alloc(ContextObject {
            canvas: this,
            color_space,
            will_read_frequently,
            bitmap,
            fill_object: RefCell::new(None),
            stroke_object: RefCell::new(None),
            style_stack: RefCell::new(Vec::new()),
            smoothing: Cell::new((true, web::ImageSmoothingQuality::Low)),
            direction: Cell::new(web::CanvasDirection::Inherit),
        });
        cx.pin(id);
        cx.page.canvases.contexts.borrow_mut().insert(this, id);
        Ok(Some(id))
    }

    fn to_data_url(
        cx: &mut Cx<'_>,
        this: NodeId,
        type_: String,
        quality: Value,
    ) -> Fallible<String> {
        use base64::Engine as _;
        let Some((bytes, mime)) = serialize_canvas(cx, this, &type_, &quality)? else {
            return Ok("data:,".into());
        };
        Ok(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }

    fn to_blob(
        cx: &mut Cx<'_>,
        this: NodeId,
        callback: Callback,
        type_: String,
        quality: Value,
    ) -> Fallible<()> {
        let data = serialize_canvas(cx, this, &type_, &quality)?;
        event_loop::queue_task(cx.page, "canvas toBlob", move |cx| {
            let value = data.map_or(Value::Null, |(bytes, mime)| {
                Value::Object(crate::file_api::new_blob(cx, bytes, mime))
            });
            let _ = cx.script.call(&callback, &Value::Undefined, &[value]);
        });
        Ok(())
    }
}

/// Both export APIs take a snapshot now. An empty bitmap has no encoded image.
fn serialize_canvas(
    cx: &Cx<'_>,
    el: NodeId,
    type_: &str,
    quality: &Value,
) -> Fallible<Option<(Vec<u8>, &'static str)>> {
    node::check(cx, el)?;
    let bitmap = bitmap_of(cx.page, el);
    let bitmap = bitmap.borrow();
    allow_readback(&bitmap)?;
    if size_attr(cx.page, el, "width", DEFAULT_WIDTH) == 0
        || size_attr(cx.page, el, "height", DEFAULT_HEIGHT) == 0
    {
        return Ok(None);
    }
    if type_.eq_ignore_ascii_case("image/jpeg") {
        let quality = match quality {
            Value::Number(q) if (0.0..=1.0).contains(q) => (*q * 100.).round().max(1.) as u8,
            _ => 92,
        };
        // JPEG has no alpha. Premultiplied RGB is already composited on black.
        let rgb: Vec<u8> = bitmap
            .snapshot_in(ColorSpace::Srgb)
            .data()
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let mut bytes = Vec::new();
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
            .encode(
                &rgb,
                bitmap.width(),
                bitmap.height(),
                image::ExtendedColorType::Rgb8,
            )
            .is_ok()
        {
            return Ok(Some((bytes, "image/jpeg")));
        }
    }
    Ok(Some((bitmap.to_png(), "image/png")))
}

// ----------------------------------------------------------------- context

impl web::CanvasRenderingContext2DImpl for Web {
    fn canvas(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<NodeId> {
        ctx(cx, this, |c| c.canvas)
    }
}

fn allow_readback(bitmap: &Canvas2d) -> Fallible<()> {
    if !bitmap.origin_clean {
        return Err(Exception::security("Canvas contains cross-origin pixels"));
    }
    readable(bitmap)
}

fn readable(bitmap: &Canvas2d) -> Fallible<()> {
    if bitmap.has_layers() {
        Err(Exception::invalid_state("Canvas has an open layer"))
    } else {
        Ok(())
    }
}

fn save_styles(c: &ContextObject) {
    c.style_stack.borrow_mut().push(SavedStyles {
        fill: c.fill_object.borrow().clone(),
        stroke: c.stroke_object.borrow().clone(),
        direction: c.direction.get(),
        smoothing: c.smoothing.get(),
    });
}
fn restore_styles(c: &ContextObject) {
    if let Some(saved) = c.style_stack.borrow_mut().pop() {
        *c.fill_object.borrow_mut() = saved.fill;
        *c.stroke_object.borrow_mut() = saved.stroke;
        c.direction.set(saved.direction);
        c.smoothing.set(saved.smoothing);
    }
}

pub fn begin_layer(cx: &Cx<'_>, this: ObjectId, filter: String) -> Fallible<()> {
    ctx(cx, this, |c| {
        if !c.bitmap.borrow_mut().begin_layer(filter) {
            return Err(Exception::invalid_state(
                "Insufficient space for a canvas layer",
            ));
        }
        save_styles(c);
        Ok(())
    })?
}
pub fn end_layer(cx: &Cx<'_>, this: ObjectId) -> Fallible<()> {
    ctx(cx, this, |c| {
        if !c.bitmap.borrow_mut().end_layer() {
            return Err(Exception::invalid_state(
                "No matching beginLayer at this save depth",
            ));
        }
        restore_styles(c);
        Ok(())
    })?
}

impl web::CanvasStateImpl for Web {
    fn save(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        ctx(cx, this, |c| {
            save_styles(c);
            c.bitmap.borrow_mut().save();
        })
    }

    fn restore(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        ctx(cx, this, |c| {
            if c.bitmap.borrow().at_layer_boundary() {
                return Err(Exception::invalid_state(
                    "A layer must be ended with endLayer",
                ));
            }
            restore_styles(c);
            c.bitmap.borrow_mut().restore();
            Ok(())
        })?
    }

    fn reset(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        cx.page.with::<ContextObject, _>(this, |c| {
            reset_styles(c);
            let mut bitmap = c.bitmap.borrow_mut();
            let (w, h) = (bitmap.width(), bitmap.height());
            bitmap.reset(w, h);
        })
    }

    fn is_context_lost(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        ctx(cx, this, |_| false)
    }
}

impl web::CanvasTransformImpl for Web {
    fn scale(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| c.scale(f(x), f(y)))
    }

    fn rotate(cx: &mut Cx<'_>, this: ObjectId, angle: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| c.rotate(f(angle)))
    }

    fn translate(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| c.translate(f(x), f(y)))
    }

    #[allow(clippy::many_single_char_names)]
    fn transform(
        cx: &mut Cx<'_>,
        this: ObjectId,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f_: f64,
    ) -> Fallible<()> {
        with_canvas(cx, this, |cv| {
            cv.concat(Transform::from_row(f(a), f(b), f(c), f(d), f(e), f(f_)))
        })
    }

    #[allow(clippy::many_single_char_names)]
    fn set_transform(
        cx: &mut Cx<'_>,
        this: ObjectId,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f_: f64,
    ) -> Fallible<()> {
        with_canvas(cx, this, |cv| {
            cv.set_transform(Transform::from_row(f(a), f(b), f(c), f(d), f(e), f(f_)))
        })
    }

    fn set_transform_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        transform: web::DOMMatrix2DInit,
    ) -> Fallible<()> {
        let t = matrix(&transform).ok_or_else(|| {
            Exception::type_error(
                "Failed to execute 'setTransform': the matrix init is inconsistent",
            )
        })?;
        with_canvas(cx, this, |c| c.set_transform(t))
    }

    fn reset_transform(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_canvas(cx, this, |c| c.set_transform(Transform::identity()))
    }
}

impl web::CanvasCompositingImpl for Web {
    fn global_alpha(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().global_alpha))
    }

    fn set_global_alpha(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if value.is_finite() && (0.0..=1.0).contains(&value) {
                c.state_mut().global_alpha = f(value);
            }
        })
    }

    fn global_composite_operation(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| c.state().composite.clone())
    }

    fn set_global_composite_operation(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: String,
    ) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if let Some(mode) = canvas::blend_mode(&value) {
                c.state_mut().blend = mode;
                c.state_mut().composite = value;
            }
        })
    }
}

impl web::CanvasImageSmoothingImpl for Web {
    fn image_smoothing_enabled(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        with_canvas(cx, this, |c| c.state().smooth_images)
    }

    fn set_image_smoothing_enabled(cx: &mut Cx<'_>, this: ObjectId, value: bool) -> Fallible<()> {
        with_canvas(cx, this, |c| c.state_mut().smooth_images = value)
    }

    fn image_smoothing_quality(
        cx: &mut Cx<'_>,
        this: ObjectId,
    ) -> Fallible<web::ImageSmoothingQuality> {
        ctx(cx, this, |c| c.smoothing.get().1)
    }

    fn set_image_smoothing_quality(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: web::ImageSmoothingQuality,
    ) -> Fallible<()> {
        ctx(cx, this, |c| c.smoothing.set((c.smoothing.get().0, value)))
    }
}

impl web::CanvasFillStrokeStylesImpl for Web {
    fn stroke_style(
        cx: &mut Cx<'_>,
        this: ObjectId,
    ) -> Fallible<web::StringOrCanvasGradientOrCanvasPattern> {
        ctx(cx, this, |c| style_report(c, false))
    }

    fn set_stroke_style(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: web::StringOrCanvasGradientOrCanvasPattern,
    ) -> Fallible<()> {
        let Some((style, object, components)) = resolve_style(cx, this, &value) else {
            return Ok(());
        };
        if let web::StringOrCanvasGradientOrCanvasPattern::CanvasPattern(id) = &value
            && !cx.page.with::<PatternObject, _>(*id, |p| p.origin_clean)?
        {
            ctx(cx, this, |c| c.bitmap.borrow_mut().origin_clean = false)?;
        }
        ctx(cx, this, |c| {
            *c.stroke_object.borrow_mut() = object;
            let mut canvas = c.bitmap.borrow_mut();
            canvas.state_mut().stroke = style;
            canvas.state_mut().float_stroke = components;
        })
    }

    fn fill_style(
        cx: &mut Cx<'_>,
        this: ObjectId,
    ) -> Fallible<web::StringOrCanvasGradientOrCanvasPattern> {
        ctx(cx, this, |c| style_report(c, true))
    }

    fn set_fill_style(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: web::StringOrCanvasGradientOrCanvasPattern,
    ) -> Fallible<()> {
        let Some((style, object, components)) = resolve_style(cx, this, &value) else {
            return Ok(());
        };
        if let web::StringOrCanvasGradientOrCanvasPattern::CanvasPattern(id) = &value
            && !cx.page.with::<PatternObject, _>(*id, |p| p.origin_clean)?
        {
            ctx(cx, this, |c| c.bitmap.borrow_mut().origin_clean = false)?;
        }
        ctx(cx, this, |c| {
            *c.fill_object.borrow_mut() = object;
            let mut canvas = c.bitmap.borrow_mut();
            canvas.state_mut().fill = style;
            canvas.state_mut().float_fill = components;
        })
    }

    fn create_linear_gradient(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    ) -> Fallible<ObjectId> {
        ctx(cx, this, |_| ())?;
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return Err(Exception::type_error(
                "the gradient coordinates must be finite",
            ));
        }
        Ok(cx.page.alloc(GradientObject {
            space: raster_space(cx, this)?,
            modern: Cell::new(false),
            interpolated: RefCell::new(None),
            style: RefCell::new(Style::Linear {
                x0: f(x0),
                y0: f(y0),
                x1: f(x1),
                y1: f(y1),
                stops: Vec::new(),
            }),
        }))
    }

    fn create_radial_gradient(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x0: f64,
        y0: f64,
        r0: f64,
        x1: f64,
        y1: f64,
        r1: f64,
    ) -> Fallible<ObjectId> {
        ctx(cx, this, |_| ())?;
        if ![x0, y0, r0, x1, y1, r1].iter().all(|v| v.is_finite()) {
            return Err(Exception::type_error(
                "the gradient coordinates must be finite",
            ));
        }
        if r0 < 0.0 || r1 < 0.0 {
            return Err(Exception::dom(
                "IndexSizeError",
                "the radii must not be negative",
            ));
        }
        Ok(cx.page.alloc(GradientObject {
            space: raster_space(cx, this)?,
            modern: Cell::new(false),
            interpolated: RefCell::new(None),
            style: RefCell::new(Style::Radial {
                x0: f(x0),
                y0: f(y0),
                r0: f(r0),
                x1: f(x1),
                y1: f(y1),
                r1: f(r1),
                stops: Vec::new(),
            }),
        }))
    }

    fn create_conic_gradient(
        cx: &mut Cx<'_>,
        this: ObjectId,
        start_angle: f64,
        x: f64,
        y: f64,
    ) -> Fallible<ObjectId> {
        ctx(cx, this, |_| ())?;
        Ok(cx.page.alloc(GradientObject {
            space: raster_space(cx, this)?,
            modern: Cell::new(false),
            interpolated: RefCell::new(None),
            style: RefCell::new(Style::Conic {
                angle: f(start_angle),
                x: f(x),
                y: f(y),
                stops: Vec::new(),
            }),
        }))
    }

    fn create_pattern(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image: web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement,
        repetition: String,
    ) -> Fallible<Option<ObjectId>> {
        ctx(cx, this, |_| ())?;
        let Some((pixels, origin_clean, precise)) = canvas_source(cx, this, &image)? else {
            return Ok(None);
        };
        let (repeat_x, repeat_y) = match repetition.as_str() {
            "" | "repeat" => (true, true),
            "repeat-x" => (true, false),
            "repeat-y" => (false, true),
            "no-repeat" => (false, false),
            _ => return Err(Exception::dom("SyntaxError", "Invalid repetition mode")),
        };
        let style = Style::Pattern {
            image: std::sync::Arc::new(pixels),
            precise: precise.map(std::sync::Arc::new),
            matrix: Rc::new(Cell::new(Transform::identity())),
            repeat_x,
            repeat_y,
        };
        Ok(Some(cx.page.alloc(PatternObject {
            style,
            origin_clean,
        })))
    }
}

impl web::CanvasGradientImpl for Web {
    fn add_color_stop(cx: &mut Cx<'_>, this: ObjectId, offset: f64, color: String) -> Fallible<()> {
        if !(0.0..=1.0).contains(&offset) || !offset.is_finite() {
            return Err(Exception::dom(
                "IndexSizeError",
                "the offset must be between 0 and 1",
            ));
        }
        let space = cx.page.with::<GradientObject, _>(this, |g| g.space)?;
        let (color, serialized, _) = canvas::drawing_color_in(&color, None, false, space)
            .ok_or_else(|| Exception::dom("SyntaxError", format!("'{color}' is not a color")))?;
        cx.page.with::<GradientObject, _>(this, |g| {
            g.modern
                .set(g.modern.get() || (serialized.is_some() && space == ColorSpace::Srgb));
            g.interpolated.borrow_mut().take();
            let mut style = g.style.borrow_mut();
            let stops = match &mut *style {
                Style::Linear { stops, .. }
                | Style::Radial { stops, .. }
                | Style::Conic { stops, .. } => stops,
                Style::Color(_) | Style::Pattern { .. } => return,
            };
            let at = stops.partition_point(|(o, _)| *o <= f(offset));
            stops.insert(at, (f(offset), color));
        })
    }
}

impl web::CanvasPatternImpl for Web {
    fn set_transform(
        cx: &mut Cx<'_>,
        this: ObjectId,
        transform: web::DOMMatrix2DInit,
    ) -> Fallible<()> {
        let t = matrix(&transform)
            .ok_or_else(|| Exception::type_error("Inconsistent matrix members"))?;
        cx.page.with::<PatternObject, _>(this, |pat| {
            if let Style::Pattern { matrix, .. } = &pat.style
                && [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty]
                    .iter()
                    .all(|value| value.is_finite())
            {
                matrix.set(t);
            }
        })
    }
}

impl web::CanvasShadowStylesImpl for Web {
    fn shadow_offset_x(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().shadow.0))
    }
    fn set_shadow_offset_x(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if f(value).is_finite() {
                c.state_mut().shadow.0 = f(value)
            }
        })
    }
    fn shadow_offset_y(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().shadow.1))
    }
    fn set_shadow_offset_y(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if f(value).is_finite() {
                c.state_mut().shadow.1 = f(value)
            }
        })
    }
    fn shadow_blur(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().shadow.2))
    }
    fn set_shadow_blur(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if value >= 0. && f(value).is_finite() {
                c.state_mut().shadow.2 = f(value)
            }
        })
    }
    fn shadow_color(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| canvas::serialize_color(c.state().shadow.3))
    }
    fn set_shadow_color(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        let style = web::StringOrCanvasGradientOrCanvasPattern::String(value);
        if let Some((Style::Color(color), _, _)) = resolve_style(cx, this, &style) {
            with_canvas(cx, this, |c| c.state_mut().shadow.3 = color)?;
        }
        Ok(())
    }
}

impl web::CanvasFiltersImpl for Web {
    fn filter(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| c.state().filter.clone())
    }
    fn set_filter(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        if matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        ) {
            return Ok(());
        }
        if value == "none" || catpaw_style::supports::supports_declaration("filter", &value) {
            with_canvas(cx, this, |c| c.state_mut().filter = value)?;
        }
        Ok(())
    }
}

impl web::CanvasRectImpl for Web {
    fn clear_rect(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64, w: f64, h: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| c.clear_rect(f(x), f(y), f(w), f(h)))
    }
    fn fill_rect(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64, w: f64, h: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| c.fill_rect(f(x), f(y), f(w), f(h)))
    }
    fn stroke_rect(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) -> Fallible<()> {
        with_canvas(cx, this, |c| c.stroke_rect(f(x), f(y), f(w), f(h)))
    }
}

fn even_odd(rule: web::CanvasFillRule) -> bool {
    matches!(rule, web::CanvasFillRule::Evenodd)
}

/// Draw a high-contrast keyboard focus indicator only for a currently
/// focused fallback descendant. Do not modify the path or saved style stack.
pub fn draw_focus(
    cx: &Cx<'_>,
    this: ObjectId,
    path: Option<ObjectId>,
    element: NodeId,
) -> Fallible<()> {
    node::check(cx, element)?;
    let canvas = ctx(cx, this, |c| c.canvas)?;
    if cx.page.document_state.borrow().focused != Some(element)
        || !cx.dom().is_connected(element)
        || element == canvas
        || !cx.dom().ancestors(element).any(|n| n == canvas)
    {
        return Ok(());
    }
    let path = path.map(|p| path_of(cx, p)).transpose()?;
    with_canvas(cx, this, |bitmap| {
        let saved = bitmap.state().clone();
        for (width, rgb) in [(4., [255, 255, 255]), (2., [24, 86, 211])] {
            let state = bitmap.state_mut();
            state.line_width = width;
            state.line_join = LineJoin::Round;
            state.dash.clear();
            state.global_alpha = 1.;
            state.blend = catpaw_paint::tiny_skia::BlendMode::SourceOver;
            state.shadow.3 = catpaw_paint::tiny_skia::Color::TRANSPARENT;
            state.filter = "none".into();
            let color = catpaw_paint::tiny_skia::Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255);
            state.stroke = Style::Color(color);
            state.float_stroke = Some([color.red(), color.green(), color.blue(), 1.]);
            match &path {
                Some(path) => bitmap.stroke_path(path),
                None => bitmap.stroke_current(),
            }
        }
        *bitmap.state_mut() = saved;
    })
}

impl web::CanvasDrawPathImpl for Web {
    fn begin_path(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_canvas(cx, this, |c| c.begin_path())
    }
    fn fill(cx: &mut Cx<'_>, this: ObjectId, fill_rule: web::CanvasFillRule) -> Fallible<()> {
        with_canvas(cx, this, |c| c.fill(even_odd(fill_rule)))
    }
    fn fill_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        path: ObjectId,
        fill_rule: web::CanvasFillRule,
    ) -> Fallible<()> {
        let path = path_of(cx, path)?;
        with_canvas(cx, this, |c| c.fill_path(&path, even_odd(fill_rule)))
    }
    fn stroke(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_canvas(cx, this, |c| c.stroke_current())
    }
    fn stroke_overload2(cx: &mut Cx<'_>, this: ObjectId, path: ObjectId) -> Fallible<()> {
        let path = path_of(cx, path)?;
        with_canvas(cx, this, |c| c.stroke_path(&path))
    }
    fn clip(cx: &mut Cx<'_>, this: ObjectId, fill_rule: web::CanvasFillRule) -> Fallible<()> {
        with_canvas(cx, this, |c| c.clip(None, even_odd(fill_rule)))
    }
    fn clip_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        path: ObjectId,
        fill_rule: web::CanvasFillRule,
    ) -> Fallible<()> {
        let path = path_of(cx, path)?;
        with_canvas(cx, this, |c| c.clip(Some(&path), even_odd(fill_rule)))
    }
    fn is_point_in_path(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x: f64,
        y: f64,
        fill_rule: web::CanvasFillRule,
    ) -> Fallible<bool> {
        with_canvas(cx, this, |c| {
            c.is_point_in_path(None, f(x), f(y), even_odd(fill_rule))
        })
    }
    fn is_point_in_path_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        path: ObjectId,
        x: f64,
        y: f64,
        fill_rule: web::CanvasFillRule,
    ) -> Fallible<bool> {
        let path = path_of(cx, path)?;
        with_canvas(cx, this, |c| {
            c.is_point_in_path(Some(&path), f(x), f(y), even_odd(fill_rule))
        })
    }
    fn is_point_in_stroke(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64) -> Fallible<bool> {
        with_canvas(cx, this, |c| c.is_point_in_stroke(None, f(x), f(y)))
    }
    fn is_point_in_stroke_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        path: ObjectId,
        x: f64,
        y: f64,
    ) -> Fallible<bool> {
        let path = path_of(cx, path)?;
        with_canvas(cx, this, |c| c.is_point_in_stroke(Some(&path), f(x), f(y)))
    }
}

fn with_text<R>(cx: &Cx<'_>, this: ObjectId, draw: impl FnOnce(&mut Canvas2d) -> R) -> Fallible<R> {
    let (el, direction) = ctx(cx, this, |c| (c.canvas, c.direction.get()))?;
    let rtl = match direction {
        web::CanvasDirection::Inherit => {
            cx.dom().is_connected(el)
                && crate::stylesheets::computed_value(cx.page, el, None, "direction") == "rtl"
        }
        web::CanvasDirection::Rtl => true,
        web::CanvasDirection::Ltr => false,
    };
    with_canvas(cx, this, |canvas| {
        canvas.state_mut().direction_rtl = rtl;
        draw(canvas)
    })
}

impl web::CanvasTextImpl for Web {
    fn fill_text(
        cx: &mut Cx<'_>,
        this: ObjectId,
        text: String,
        x: f64,
        y: f64,
        max_width: Option<f64>,
    ) -> Fallible<()> {
        with_text(cx, this, |c| {
            c.draw_text(&text, f(x), f(y), max_width.map(f), false)
        })
    }
    fn stroke_text(
        cx: &mut Cx<'_>,
        this: ObjectId,
        text: String,
        x: f64,
        y: f64,
        max_width: Option<f64>,
    ) -> Fallible<()> {
        with_text(cx, this, |c| {
            c.draw_text(&text, f(x), f(y), max_width.map(f), true)
        })
    }
    fn measure_text(cx: &mut Cx<'_>, this: ObjectId, text: String) -> Fallible<ObjectId> {
        let metrics = with_text(cx, this, |c| c.measure_text(&text))?;
        Ok(cx.page.alloc(TextMetricsObject { metrics }))
    }
}

impl web::CanvasDrawImageImpl for Web {
    fn draw_image(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image: web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement,
        dx: f64,
        dy: f64,
    ) -> Fallible<()> {
        let Some((source, origin_clean, precise)) = canvas_source(cx, this, &image)? else {
            return Ok(());
        };
        let (w, h) = (source.width() as f32, source.height() as f32);
        with_canvas(cx, this, |c| {
            c.origin_clean &= origin_clean;
            c.draw_image(
                &source,
                precise.as_ref(),
                0.0,
                0.0,
                w,
                h,
                f(dx),
                f(dy),
                w,
                h,
            )
        })
    }
    fn draw_image_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image: web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
    ) -> Fallible<()> {
        let Some((source, origin_clean, precise)) = canvas_source(cx, this, &image)? else {
            return Ok(());
        };
        let (w, h) = (source.width() as f32, source.height() as f32);
        with_canvas(cx, this, |c| {
            c.origin_clean &= origin_clean;
            c.draw_image(
                &source,
                precise.as_ref(),
                0.0,
                0.0,
                w,
                h,
                f(dx),
                f(dy),
                f(dw),
                f(dh),
            )
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_image_overload3(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image: web::HTMLImageElementOrSVGImageElementOrHTMLVideoElementOrHTMLCanvasElement,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
    ) -> Fallible<()> {
        let Some((source, origin_clean, precise)) = canvas_source(cx, this, &image)? else {
            return Ok(());
        };
        with_canvas(cx, this, |c| {
            c.origin_clean &= origin_clean;
            c.draw_image(
                &source,
                precise.as_ref(),
                f(sx),
                f(sy),
                f(sw),
                f(sh),
                f(dx),
                f(dy),
                f(dw),
                f(dh),
            )
        })
    }
}

fn pixel_count(w: u32, h: u32) -> Fallible<usize> {
    let count = u64::from(w) * u64::from(h);
    if count > 16_777_216 {
        return Err(Exception::range_error("Image exceeds the allocation limit"));
    }
    Ok(count as usize)
}
fn stride(format: Format) -> usize {
    match format {
        Format::RgbaUnorm8 => 4,
        Format::RgbaFloat16 => 8,
    }
}

// ImageData contains straight RGBA with native-endian Float16Array elements.
// Quantize only at a unorm8 boundary. Neither transfer function affects alpha.
fn convert_image_data(
    bytes: Vec<u8>,
    from: (ColorSpace, Format),
    to: (ColorSpace, Format),
) -> Vec<u8> {
    use float16::f16;
    if from == to {
        return bytes;
    }
    let mut out = Vec::with_capacity(bytes.len() / stride(from.1) * stride(to.1));
    for pixel in bytes.chunks_exact(stride(from.1)) {
        let component = |i: usize| match from.1 {
            Format::RgbaUnorm8 => f32::from(pixel[i]) / 255.,
            Format::RgbaFloat16 => f16::from_ne_bytes([pixel[i * 2], pixel[i * 2 + 1]]).to_f32(),
        };
        let [r, g, b] = canvas::convert_rgb(std::array::from_fn(component), from.0, to.0);
        for channel in [r, g, b, component(3)] {
            match to.1 {
                Format::RgbaUnorm8 => out.push((channel.clamp(0., 1.) * 255.).round() as u8),
                Format::RgbaFloat16 => out.extend_from_slice(&f16::from_f32(channel).to_ne_bytes()),
            }
        }
    }
    out
}

fn new_image_data(
    cx: &Cx<'_>,
    width: u32,
    height: u32,
    data: Vec<u8>,
    color_space: Space,
    format: Format,
) -> Fallible<ObjectId> {
    if width == 0 || height == 0 {
        return Err(Exception::dom(
            "IndexSizeError",
            "the ImageData size must not be zero",
        ));
    }
    Ok(cx.page.alloc(ImageDataObject {
        color_space,
        format,
        width,
        height,
        data,
    }))
}

/// Read the live view so edits and detachment are visible. Never substitute
/// a stale copy of pixels after a buffer was transferred to another realm.
fn image_data_bytes(
    cx: &mut Cx<'_>,
    this: ObjectId,
    image_data: ObjectId,
) -> Fallible<(u32, u32, Vec<u8>)> {
    let (width, height, len, space, format) =
        cx.page.with::<ImageDataObject, _>(image_data, |d| {
            (d.width, d.height, d.data.len(), d.color_space, d.format)
        })?;
    let data = cx.script.get_property(&Value::Object(image_data), "data")?;
    let bytes = cx
        .script
        .buffer_bytes(&data)
        .filter(|b| b.len() == len)
        .ok_or_else(|| Exception::invalid_state("Detached ImageData"))?;
    let data = convert_image_data(
        bytes,
        (paint_space(space), format),
        (raster_space(cx, this)?, context_format(cx, this)?),
    );
    Ok((width, height, data))
}

impl web::CanvasImageDataImpl for Web {
    fn create_image_data(
        cx: &mut Cx<'_>,
        this: ObjectId,
        sw: i32,
        sh: i32,
        settings: web::ImageDataSettings,
    ) -> Fallible<ObjectId> {
        let space = settings.color_space.unwrap_or(context_color(cx, this)?);
        let (w, h) = (sw.unsigned_abs(), sh.unsigned_abs());
        new_image_data(
            cx,
            w,
            h,
            vec![0; pixel_count(w, h)? * stride(settings.pixel_format)],
            space,
            settings.pixel_format,
        )
    }
    fn create_image_data_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image_data: ObjectId,
    ) -> Fallible<ObjectId> {
        ctx(cx, this, |_| ())?;
        let (w, h, space, format) = cx.page.with::<ImageDataObject, _>(image_data, |d| {
            (d.width, d.height, d.color_space, d.format)
        })?;
        new_image_data(
            cx,
            w,
            h,
            vec![0; pixel_count(w, h)? * stride(format)],
            space,
            format,
        )
    }
    fn get_image_data(
        cx: &mut Cx<'_>,
        this: ObjectId,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        settings: web::ImageDataSettings,
    ) -> Fallible<ObjectId> {
        let (x, w) = if sw < 0 {
            (sx.saturating_add(sw), sw.unsigned_abs())
        } else {
            (sx, sw as u32)
        };
        let (y, h) = if sh < 0 {
            (sy.saturating_add(sh), sh.unsigned_abs())
        } else {
            (sy, sh as u32)
        };
        if w == 0 || h == 0 {
            return Err(Exception::dom(
                "IndexSizeError",
                "the source rectangle is empty",
            ));
        }
        pixel_count(w, h)?;
        let (data, format) = with_canvas(cx, this, |c| {
            allow_readback(c).map(|_| match c.half_data(x, y, w, h) {
                Some(raw) => (raw, Format::RgbaFloat16),
                None => (c.image_data(x, y, w, h), Format::RgbaUnorm8),
            })
        })??;
        let space = settings.color_space.unwrap_or(context_color(cx, this)?);
        let data = convert_image_data(
            data,
            (raster_space(cx, this)?, format),
            (paint_space(space), settings.pixel_format),
        );
        new_image_data(cx, w, h, data, space, settings.pixel_format)
    }
    fn put_image_data(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image_data: ObjectId,
        dx: i32,
        dy: i32,
    ) -> Fallible<()> {
        ctx(cx, this, |c| readable(&c.bitmap.borrow()))??;
        let (w, h, data) = image_data_bytes(cx, this, image_data)?;
        with_canvas(cx, this, |c| c.write_pixels(&data, w, h, dx, dy))
    }
    #[allow(clippy::too_many_arguments)]
    fn put_image_data_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        image_data: ObjectId,
        dx: i32,
        dy: i32,
        dirty_x: i32,
        dirty_y: i32,
        dirty_width: i32,
        dirty_height: i32,
    ) -> Fallible<()> {
        ctx(cx, this, |c| readable(&c.bitmap.borrow()))??;
        let (w, h, data) = image_data_bytes(cx, this, image_data)?;
        // Intersect endpoints, not the clamped origin plus the original
        // extent. Widen first so even i32::MIN is a valid negative extent.
        let axis = |origin: i32, extent: i32, limit: u32| {
            let a = i64::from(origin);
            let b = a + i64::from(extent);
            let bound = |n: i64| n.clamp(0, i64::from(limit)) as i32;
            (bound(a.min(b)), bound(a.max(b)))
        };
        let (x0, x1) = axis(dirty_x, dirty_width, w);
        let (y0, y1) = axis(dirty_y, dirty_height, h);
        if x1 <= x0 || y1 <= y0 {
            return Ok(());
        }
        let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let size = stride(context_format(cx, this)?) as u32;
        let mut part = Vec::with_capacity((cw * ch * size) as usize);
        for row in y0..y1 {
            let start = ((row as u32 * w + x0 as u32) * size) as usize;
            part.extend_from_slice(&data[start..start + (cw * size) as usize]);
        }
        with_canvas(cx, this, |c| {
            c.write_pixels(&part, cw, ch, dx.saturating_add(x0), dy.saturating_add(y0))
        })
    }
}

impl web::CanvasPathDrawingStylesImpl for Web {
    fn line_width(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().line_width))
    }
    fn set_line_width(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if value.is_finite() && value > 0.0 {
                c.state_mut().line_width = f(value)
            }
        })
    }
    fn line_cap(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::CanvasLineCap> {
        with_canvas(cx, this, |c| match c.state().line_cap {
            LineCap::Butt => web::CanvasLineCap::Butt,
            LineCap::Round => web::CanvasLineCap::Round,
            LineCap::Square => web::CanvasLineCap::Square,
        })
    }
    fn set_line_cap(cx: &mut Cx<'_>, this: ObjectId, value: web::CanvasLineCap) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            c.state_mut().line_cap = match value {
                web::CanvasLineCap::Butt => LineCap::Butt,
                web::CanvasLineCap::Round => LineCap::Round,
                web::CanvasLineCap::Square => LineCap::Square,
            }
        })
    }
    fn line_join(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::CanvasLineJoin> {
        with_canvas(cx, this, |c| match c.state().line_join {
            LineJoin::Round => web::CanvasLineJoin::Round,
            LineJoin::Bevel => web::CanvasLineJoin::Bevel,
            LineJoin::Miter | LineJoin::MiterClip => web::CanvasLineJoin::Miter,
        })
    }
    fn set_line_join(cx: &mut Cx<'_>, this: ObjectId, value: web::CanvasLineJoin) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            c.state_mut().line_join = match value {
                web::CanvasLineJoin::Round => LineJoin::Round,
                web::CanvasLineJoin::Bevel => LineJoin::Bevel,
                web::CanvasLineJoin::Miter => LineJoin::Miter,
            }
        })
    }
    fn miter_limit(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().miter_limit))
    }
    fn set_miter_limit(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if value.is_finite() && value > 0.0 {
                c.state_mut().miter_limit = f(value)
            }
        })
    }
    fn set_line_dash(cx: &mut Cx<'_>, this: ObjectId, segments: Vec<f64>) -> Fallible<()> {
        if segments.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Ok(());
        }
        with_canvas(cx, this, |c| {
            c.state_mut().dash = segments.iter().map(|v| f(*v)).collect()
        })
    }
    fn get_line_dash(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<f64>> {
        with_canvas(cx, this, |c| {
            let dash = &c.state().dash;
            let mut out: Vec<f64> = dash.iter().map(|v| f64::from(*v)).collect();
            if out.len() % 2 == 1 {
                let copy = out.clone();
                out.extend(copy);
            }
            out
        })
    }
    fn line_dash_offset(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        with_canvas(cx, this, |c| f64::from(c.state().dash_offset))
    }
    fn set_line_dash_offset(cx: &mut Cx<'_>, this: ObjectId, value: f64) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if value.is_finite() {
                c.state_mut().dash_offset = f(value)
            }
        })
    }
}

pub fn typography(
    cx: &Cx<'_>,
    this: ObjectId,
    property: &str,
    value: Option<&str>,
) -> Fallible<String> {
    with_canvas(cx, this, |canvas| {
        let state = canvas.state_mut();
        let (slot, values): (&mut &'static str, &[&'static str]) = match property {
            "fontKerning" => (&mut state.font_kerning, &["auto", "normal", "none"]),
            "fontStretch" => (
                &mut state.font_stretch,
                &[
                    "ultra-condensed",
                    "extra-condensed",
                    "condensed",
                    "semi-condensed",
                    "normal",
                    "semi-expanded",
                    "expanded",
                    "extra-expanded",
                    "ultra-expanded",
                ],
            ),
            "fontVariantCaps" => (
                &mut state.font_caps,
                &[
                    "normal",
                    "small-caps",
                    "all-small-caps",
                    "petite-caps",
                    "all-petite-caps",
                    "unicase",
                    "titling-caps",
                ],
            ),
            "textRendering" => (
                &mut state.text_rendering,
                &[
                    "auto",
                    "optimizeSpeed",
                    "optimizeLegibility",
                    "geometricPrecision",
                ],
            ),
            _ => unreachable!(),
        };
        if let Some(word) = value
            && let Some(&valid) = values.iter().find(|&&v| v == word)
        {
            *slot = valid;
        }
        (*slot).to_owned()
    })
}

impl web::CanvasTextDrawingStylesImpl for Web {
    fn font(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| c.state().font.css.clone())
    }
    fn set_font(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        if cx.page.config.load_fonts {
            crate::stylesheets::with_engine(cx.page, |_, _| ());
        }
        let mut declaration = catpaw_style::InlineStyle::parse("");
        if !declaration.set("font", &value, false) {
            return Ok(());
        }
        let base = if value.contains('%') || value.to_ascii_lowercase().contains("em") {
            let element = ctx(cx, this, |c| c.canvas)?;
            crate::stylesheets::computed_value(cx.page, element, None, "font-size")
                .strip_suffix("px")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(10.)
        } else {
            10.
        };
        let fonts = crate::fonts::collection(cx.page);
        with_canvas(cx, this, |c| {
            c.set_fonts(fonts);
            if let Some(font) = canvas::Font::parse(&value, base) {
                let state = c.state_mut();
                state.font_caps = if font.small_caps {
                    "small-caps"
                } else {
                    "normal"
                };
                state.font_stretch = "normal";
                state.font = font;
            }
        })
    }
    fn text_align(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::CanvasTextAlign> {
        with_canvas(cx, this, |c| match c.state().text_align {
            TextAlign::Start => web::CanvasTextAlign::Start,
            TextAlign::End => web::CanvasTextAlign::End,
            TextAlign::Left => web::CanvasTextAlign::Left,
            TextAlign::Right => web::CanvasTextAlign::Right,
            TextAlign::Center => web::CanvasTextAlign::Center,
        })
    }
    fn set_text_align(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: web::CanvasTextAlign,
    ) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            c.state_mut().text_align = match value {
                web::CanvasTextAlign::Start => TextAlign::Start,
                web::CanvasTextAlign::End => TextAlign::End,
                web::CanvasTextAlign::Left => TextAlign::Left,
                web::CanvasTextAlign::Right => TextAlign::Right,
                web::CanvasTextAlign::Center => TextAlign::Center,
            }
        })
    }
    fn text_baseline(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::CanvasTextBaseline> {
        with_canvas(cx, this, |c| match c.state().text_baseline {
            TextBaseline::Top => web::CanvasTextBaseline::Top,
            TextBaseline::Hanging => web::CanvasTextBaseline::Hanging,
            TextBaseline::Middle => web::CanvasTextBaseline::Middle,
            TextBaseline::Alphabetic => web::CanvasTextBaseline::Alphabetic,
            TextBaseline::Ideographic => web::CanvasTextBaseline::Ideographic,
            TextBaseline::Bottom => web::CanvasTextBaseline::Bottom,
        })
    }
    fn set_text_baseline(
        cx: &mut Cx<'_>,
        this: ObjectId,
        value: web::CanvasTextBaseline,
    ) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            c.state_mut().text_baseline = match value {
                web::CanvasTextBaseline::Top => TextBaseline::Top,
                web::CanvasTextBaseline::Hanging => TextBaseline::Hanging,
                web::CanvasTextBaseline::Middle => TextBaseline::Middle,
                web::CanvasTextBaseline::Alphabetic => TextBaseline::Alphabetic,
                web::CanvasTextBaseline::Ideographic => TextBaseline::Ideographic,
                web::CanvasTextBaseline::Bottom => TextBaseline::Bottom,
            }
        })
    }
    fn direction(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::CanvasDirection> {
        ctx(cx, this, |c| c.direction.get())
    }
    fn set_direction(cx: &mut Cx<'_>, this: ObjectId, value: web::CanvasDirection) -> Fallible<()> {
        ctx(cx, this, |c| {
            c.direction.set(value);
            c.bitmap.borrow_mut().state_mut().direction_rtl =
                matches!(value, web::CanvasDirection::Rtl);
        })
    }
    fn letter_spacing(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| c.state().letter_spacing.css())
    }
    fn set_letter_spacing(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if let Some(length) = canvas::Spacing::parse(&value) {
                c.state_mut().letter_spacing = length;
            }
        })
    }
    fn word_spacing(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_canvas(cx, this, |c| c.state().word_spacing.css())
    }
    fn set_word_spacing(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        with_canvas(cx, this, |c| {
            if let Some(length) = canvas::Spacing::parse(&value) {
                c.state_mut().word_spacing = length;
            }
        })
    }
}

/// The path a `CanvasPath` member works on: the context's current path,
/// or a `Path2D`'s own.
fn with_path<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut Path2d) -> R) -> Fallible<R> {
    if let Some(bitmap) = cx
        .page
        .try_with::<ContextObject, _>(this, |c| c.bitmap.clone())
    {
        let mut canvas = bitmap.borrow_mut();
        return Ok(f(canvas.path_mut()));
    }
    cx.page
        .with::<Path2DObject, _>(this, |p| f(&mut p.path.borrow_mut()))
}

fn radii_of(
    radii: web::DoubleOrDOMPointInitOrDoubleOrDOMPointInitSequence,
) -> Fallible<Option<[(f32, f32); 4]>> {
    use web::DoubleOrDOMPointInit as Radius;
    use web::DoubleOrDOMPointInitOrDoubleOrDOMPointInitSequence as List;
    let values = match radii {
        List::Double(r) => vec![Radius::Double(r)],
        List::DOMPointInit(p) => vec![Radius::DOMPointInit(p)],
        List::DoubleOrDOMPointInitSequence(list) => list,
    };
    if values.is_empty() || values.len() > 4 {
        return Err(Exception::range_error(
            "Expected from one to four corner radii",
        ));
    }
    let mut sizes = [(0., 0.); 4];
    for (i, value) in values.iter().enumerate() {
        let (x, y) = match value {
            Radius::Double(d) => (*d, *d),
            Radius::DOMPointInit(p) => (p.x, p.y),
        };
        if !x.is_finite() || !y.is_finite() {
            return Ok(None);
        }
        if x < 0. || y < 0. {
            return Err(Exception::range_error("Corner radii must not be negative"));
        }
        sizes[i] = (f(x), f(y));
    }
    let [a, b, c, d] = sizes;
    Ok(Some(match values.len() {
        1 => [a; 4],
        2 => [a, b, a, b],
        3 => [a, b, c, b],
        _ => [a, b, c, d],
    }))
}

impl web::CanvasPathImpl for Web {
    fn close_path(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_path(cx, this, |p| p.close())
    }
    fn move_to(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64) -> Fallible<()> {
        with_path(cx, this, |p| p.move_to(f(x), f(y)))
    }
    fn line_to(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64) -> Fallible<()> {
        with_path(cx, this, |p| p.line_to(f(x), f(y)))
    }
    fn quadratic_curve_to(
        cx: &mut Cx<'_>,
        this: ObjectId,
        cpx: f64,
        cpy: f64,
        x: f64,
        y: f64,
    ) -> Fallible<()> {
        with_path(cx, this, |p| p.quad_to(f(cpx), f(cpy), f(x), f(y)))
    }
    #[allow(clippy::too_many_arguments)]
    fn bezier_curve_to(
        cx: &mut Cx<'_>,
        this: ObjectId,
        cp1x: f64,
        cp1y: f64,
        cp2x: f64,
        cp2y: f64,
        x: f64,
        y: f64,
    ) -> Fallible<()> {
        with_path(cx, this, |p| {
            p.cubic_to(f(cp1x), f(cp1y), f(cp2x), f(cp2y), f(x), f(y))
        })
    }
    fn arc_to(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        radius: f64,
    ) -> Fallible<()> {
        if ![x1, y1, x2, y2, radius].iter().all(|v| v.is_finite()) {
            return Ok(());
        }
        if radius < 0.0 {
            return Err(Exception::dom(
                "IndexSizeError",
                "the radius must not be negative",
            ));
        }
        with_path(cx, this, |p| {
            p.arc_to(f(x1), f(y1), f(x2), f(y2), f(radius))
        })
    }
    fn rect(cx: &mut Cx<'_>, this: ObjectId, x: f64, y: f64, w: f64, h: f64) -> Fallible<()> {
        with_path(cx, this, |p| p.rect(f(x), f(y), f(w), f(h)))
    }
    #[allow(clippy::too_many_arguments)]
    fn round_rect(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radii: web::DoubleOrDOMPointInitOrDoubleOrDOMPointInitSequence,
    ) -> Fallible<()> {
        if ![x, y, w, h].into_iter().all(f64::is_finite) {
            return Ok(());
        }
        let Some(radii) = radii_of(radii)? else {
            return Ok(());
        };
        with_path(cx, this, |p| p.round_rect(f(x), f(y), f(w), f(h), radii))
    }
    #[allow(clippy::too_many_arguments)]
    fn arc(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x: f64,
        y: f64,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        counterclockwise: bool,
    ) -> Fallible<()> {
        if ![x, y, radius, start_angle, end_angle]
            .iter()
            .all(|v| v.is_finite())
        {
            return Ok(());
        }
        if radius < 0.0 {
            return Err(Exception::dom(
                "IndexSizeError",
                "the radius must not be negative",
            ));
        }
        with_path(cx, this, |p| {
            p.arc(
                f(x),
                f(y),
                f(radius),
                f(start_angle),
                f(end_angle),
                counterclockwise,
            )
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn ellipse(
        cx: &mut Cx<'_>,
        this: ObjectId,
        x: f64,
        y: f64,
        radius_x: f64,
        radius_y: f64,
        rotation: f64,
        start_angle: f64,
        end_angle: f64,
        counterclockwise: bool,
    ) -> Fallible<()> {
        if ![x, y, radius_x, radius_y, rotation, start_angle, end_angle]
            .iter()
            .all(|v| v.is_finite())
        {
            return Ok(());
        }
        if radius_x < 0.0 || radius_y < 0.0 {
            return Err(Exception::dom(
                "IndexSizeError",
                "the radii must not be negative",
            ));
        }
        with_path(cx, this, |p| {
            p.ellipse(
                f(x),
                f(y),
                f(radius_x),
                f(radius_y),
                f(rotation),
                f(start_angle),
                f(end_angle),
                counterclockwise,
            )
        })
    }
}

impl web::Path2DImpl for Web {
    fn constructor(cx: &mut Cx<'_>, path: Option<web::Path2DOrString>) -> Fallible<ObjectId> {
        let initial = match path {
            Some(web::Path2DOrString::Path2D(other)) => path_of(cx, other)?,
            Some(web::Path2DOrString::String(input)) => Path2d::from_svg(&input),
            None => Path2d::default(),
        };
        Ok(cx.page.alloc(Path2DObject {
            path: RefCell::new(initial),
        }))
    }

    fn add_path(
        cx: &mut Cx<'_>,
        this: ObjectId,
        path: ObjectId,
        transform: web::DOMMatrix2DInit,
    ) -> Fallible<()> {
        let t = matrix(&transform)
            .ok_or_else(|| Exception::type_error("the matrix init is inconsistent"))?;
        let other = path_of(cx, path)?;
        cx.page
            .with::<Path2DObject, _>(this, |p| p.path.borrow_mut().add_path(&other, t))
    }
}

fn metric<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&canvas::TextMetrics) -> R,
) -> Fallible<R> {
    cx.page
        .with::<TextMetricsObject, _>(this, |m| f(&m.metrics))
}

impl web::TextMetricsImpl for Web {
    fn width(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.width))
    }
    fn actual_bounding_box_left(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.left))
    }
    fn actual_bounding_box_right(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.right))
    }
    fn font_bounding_box_ascent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.font_ascent))
    }
    fn font_bounding_box_descent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.font_descent))
    }
    fn actual_bounding_box_ascent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.ascent))
    }
    fn actual_bounding_box_descent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.descent))
    }
    fn em_height_ascent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.em_ascent))
    }
    fn em_height_descent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.em_descent))
    }
    fn hanging_baseline(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.hanging))
    }
    fn alphabetic_baseline(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(m.alphabetic))
    }
    fn ideographic_baseline(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        metric(cx, this, |m| f64::from(-m.font_descent))
    }
}

impl web::ImageDataImpl for Web {
    fn width(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        cx.page.with::<ImageDataObject, _>(this, |d| d.width)
    }
    fn height(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        cx.page.with::<ImageDataObject, _>(this, |d| d.height)
    }
    fn data(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Uint8ArrayData> {
        cx.page
            .with::<ImageDataObject, _>(this, |d| Uint8ArrayData(d.data.clone()))
    }
    fn color_space(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<web::PredefinedColorSpace> {
        cx.page.with::<ImageDataObject, _>(this, |d| d.color_space)
    }
    fn constructor(
        cx: &mut Cx<'_>,
        sw: u32,
        sh: u32,
        settings: web::ImageDataSettings,
    ) -> Fallible<ObjectId> {
        new_image_data(
            cx,
            sw,
            sh,
            vec![0; pixel_count(sw, sh)? * stride(settings.pixel_format)],
            settings.color_space.unwrap_or(Space::Srgb),
            settings.pixel_format,
        )
    }
    fn constructor_overload2(
        cx: &mut Cx<'_>,
        data: Vec<u8>,
        sw: u32,
        sh: Option<u32>,
        settings: web::ImageDataSettings,
    ) -> Fallible<ObjectId> {
        let size = stride(settings.pixel_format);
        if !data.len().is_multiple_of(size) || data.is_empty() {
            return Err(Exception::dom(
                "InvalidStateError",
                "the data length must be a non-zero multiple of 4",
            ));
        }
        let pixels = (data.len() / size) as u32;
        if sw == 0 || !pixels.is_multiple_of(sw) {
            return Err(Exception::dom(
                "IndexSizeError",
                "the data length is not a multiple of the width",
            ));
        }
        let height = pixels / sw;
        if let Some(sh) = sh
            && sh != height
        {
            return Err(Exception::dom(
                "IndexSizeError",
                "the height does not match the data",
            ));
        }
        pixel_count(sw, height)?;
        new_image_data(
            cx,
            sw,
            height,
            data,
            settings.color_space.unwrap_or(Space::Srgb),
            settings.pixel_format,
        )
    }
}
