//! Per-document CSS fonts and scripted FontFace resources. Downloaded fonts
//! never enter the shared bundled collection.
use crate::font_source::{FACE_LIMIT, Face, PAGE_LIMIT, WebFonts, decode};
use crate::net::{NetRequest, RequestKind, fetch_blocking};
use catpaw_js::Exception;
use catpaw_text::{
    Fonts,
    fontique::{Blob, FontInfoOverride},
};
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use catpaw_dom::NodeId;
use catpaw_js::{Fallible, ObjectId, PromiseRef, Value};

use crate::generated::{
    self as web, FontFaceDescriptors, FontFaceLoadStatus, FontFaceSetLoadStatus,
    StringOrBufferSource,
};
use crate::page::{Cx, PageState};
use crate::{Web, platform_object};

pub struct FontFaceObject {
    family: String,
    source: StringOrBufferSource,
    data: Option<Arc<Vec<u8>>>,
    descriptors: FontFaceDescriptors,
    status: FontFaceLoadStatus,
    /// `[[FontStatusPromise]]`, made when first needed.
    loaded: Option<PromiseRef>,
}
platform_object!(FontFaceObject, FontFace);

#[derive(Default)]
pub struct FontFaceSetObject {
    /// The faces added by script, pinned while they are in the set.
    faces: Vec<ObjectId>,
    ready: Option<PromiseRef>,
}
platform_object!(FontFaceSetObject, FontFaceSet);

/// Each document's `fonts`, pinned for the page's lifetime.
#[derive(Default)]
pub struct FontSets {
    by_document: RefCell<HashMap<NodeId, ObjectId>>,
    private: RefCell<Option<Arc<Mutex<Fonts>>>>,
    pub(crate) generation: Cell<u64>,
    bytes: Cell<usize>,
    requests: Cell<usize>,
    seen: RefCell<HashSet<u64>>,
    registered: RefCell<HashSet<ObjectId>>,
}

pub(crate) fn collection(page: &PageState) -> Arc<Mutex<Fonts>> {
    page.fonts
        .private
        .borrow()
        .clone()
        .unwrap_or_else(catpaw_text::shared_fonts)
}

fn checked_bytes(page: &PageState, raw: Vec<u8>) -> Option<Arc<Vec<u8>>> {
    let used = page.fonts.bytes.get();
    let data = decode(raw, PAGE_LIMIT.saturating_sub(used).min(FACE_LIMIT))?;
    page.fonts.bytes.set(used + data.len());
    Some(Arc::new(data))
}

fn download(page: &PageState, face: &Face) -> Option<Arc<Vec<u8>>> {
    if !page.config.load_fonts {
        return None;
    }
    for source in &face.sources {
        if page.fonts.requests.get() >= 32 || page.fonts.bytes.get() >= PAGE_LIMIT {
            return None;
        }
        let local = matches!(source.scheme(), "data" | "blob");
        let same_origin = matches!(source.scheme(), "http" | "https")
            && source.origin() == page.url.borrow().origin();
        if !local && !same_origin {
            continue;
        }
        page.fonts.requests.set(page.fonts.requests.get() + 1);
        let mut request = NetRequest::get(source.clone(), RequestKind::Other);
        request.follow_redirects = false;
        let Ok(resp) = fetch_blocking(page, request) else {
            continue;
        };
        if (200..300).contains(&resp.status)
            && (resp.url == *source || (same_origin && resp.url.origin() == source.origin()))
            && let Some(data) = checked_bytes(page, resp.body)
        {
            return Some(data);
        }
    }
    None
}

fn register(page: &PageState, face: &Face, bytes: Arc<Vec<u8>>) -> bool {
    let mut target = page.fonts.private.borrow_mut();
    let fonts = target.get_or_insert_with(|| Arc::new(Mutex::new(Fonts::new())));
    let mut f = fonts.lock().unwrap_or_else(|e| e.into_inner());
    let family = face.family.trim().trim_matches(['\'', '"']);
    let info = FontInfoOverride {
        family_name: Some(catpaw_style::fonts::family_key(family)),
        weight: face.weight,
        style: face.style,
        ..Default::default()
    };
    let blob = Blob::new(bytes);
    let id = blob.id();
    let added = !f
        .font_cx
        .collection
        .register_fonts(blob, Some(info))
        .is_empty();
    if added {
        f.layout_cx
            .set_face_settings(id, &face.features, &face.variations);
        f.layout_cx.set_coverage(id, &face.ranges);
        page.fonts
            .generation
            .set(page.fonts.generation.get().wrapping_add(1));
    }
    added
}

pub(crate) fn style_source(page: &PageState, key: u64, base: &url::Url, text: &str) {
    if !page.config.load_fonts || !text.contains('@') || !page.fonts.seen.borrow_mut().insert(key) {
        return;
    }
    let mut parser = WebFonts::default();
    parser.stylesheet(text, base, &crate::media::device(page));
    for src in parser.faces {
        if let Some(bytes) = download(page, &src) {
            register(page, &src, bytes);
        }
    }
}

fn activate(cx: &Cx<'_>, id: ObjectId) {
    if !cx.page.config.load_fonts || cx.page.fonts.registered.borrow().contains(&id) {
        return;
    }
    if let Ok((spec, Some(bytes))) = face(cx, id, |f| {
        let mut spec = Face {
            family: f.family.clone(),
            ..Default::default()
        };
        spec.apply_descriptors(
            &f.descriptors.feature_settings,
            &f.descriptors.variation_settings,
            &f.descriptors.unicode_range,
        );
        (spec, f.data.clone())
    }) {
        if register(cx.page, &spec, bytes) {
            cx.page.fonts.registered.borrow_mut().insert(id);
            cx.page
                .styles
                .edits
                .set(cx.page.styles.edits.get().wrapping_add(1));
            crate::layout::invalidate_resources(cx.page);
        }
    }
}

fn face<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut FontFaceObject) -> R) -> Fallible<R> {
    cx.page.with::<FontFaceObject, _>(this, f)
}

fn set<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut FontFaceSetObject) -> R) -> Fallible<R> {
    cx.page.with::<FontFaceSetObject, _>(this, f)
}

/// Marks a face loaded and settles its promise with the face itself.
fn finish_loading(cx: &mut Cx<'_>, face_id: ObjectId) -> Fallible<PromiseRef> {
    let (status, loaded) = face(cx, face_id, |f| (f.status, f.loaded.clone()))?;
    let promise = match loaded {
        Some(p) => p,
        None => {
            let p = cx.script.new_promise();
            face(cx, face_id, |f| f.loaded = Some(p.clone()))?;
            p
        }
    };
    if !matches!(
        status,
        FontFaceLoadStatus::Loaded | FontFaceLoadStatus::Error
    ) {
        let (family, src) = face(cx, face_id, |f| (f.family.clone(), f.source.clone()))?;
        let data = match src {
            StringOrBufferSource::BufferSource(bytes) => checked_bytes(cx.page, bytes),
            StringOrBufferSource::String(spec) => {
                WebFonts::script_source(family, &spec, &cx.page.base_url())
                    .and_then(|face| download(cx.page, &face))
            }
        };
        if let Some(data) = data {
            face(cx, face_id, |f| {
                f.data = Some(data);
                f.status = FontFaceLoadStatus::Loaded;
            })?;
            let sets = cx
                .page
                .fonts
                .by_document
                .borrow()
                .values()
                .copied()
                .collect::<Vec<_>>();
            if sets
                .into_iter()
                .any(|s| set(cx, s, |f| f.faces.contains(&face_id)).unwrap_or(false))
            {
                activate(cx, face_id);
            }
            cx.script.resolve_promise(&promise, Value::Object(face_id));
        } else {
            face(cx, face_id, |f| f.status = FontFaceLoadStatus::Error)?;
            cx.script.reject_promise(
                &promise,
                Exception::dom("NetworkError", "The font could not be loaded"),
            );
        }
    }
    Ok(promise)
}

/// Whether `font` (a CSS font shorthand) names the face's family.
fn names_family(font: &str, family: &str) -> bool {
    let family = family.trim().trim_matches(|c| c == '"' || c == '\'');
    !family.is_empty()
        && font
            .to_ascii_lowercase()
            .contains(&family.to_ascii_lowercase())
}

macro_rules! descriptor_accessors {
    ($($get:ident, $set:ident => $field:ident;)*) => {
        $(
            fn $get(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
                face(cx, this, |f| f.descriptors.$field.clone())
            }

            fn $set(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
                face(cx, this, |f| f.descriptors.$field = value)
            }
        )*
    };
}

impl web::FontFaceImpl for Web {
    fn family(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        face(cx, this, |f| f.family.clone())
    }

    fn set_family(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        face(cx, this, |f| f.family = value)
    }

    descriptor_accessors! {
        style, set_style => style;
        weight, set_weight => weight;
        stretch, set_stretch => stretch;
        unicode_range, set_unicode_range => unicode_range;
        feature_settings, set_feature_settings => feature_settings;
        variation_settings, set_variation_settings => variation_settings;
        display, set_display => display;
        ascent_override, set_ascent_override => ascent_override;
        descent_override, set_descent_override => descent_override;
        line_gap_override, set_line_gap_override => line_gap_override;
    }

    fn status(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<FontFaceLoadStatus> {
        face(cx, this, |f| f.status)
    }

    fn load(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<PromiseRef> {
        finish_loading(cx, this)
    }

    fn loaded(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<PromiseRef> {
        let (status, loaded) = face(cx, this, |f| (f.status, f.loaded.clone()))?;
        if let Some(p) = loaded {
            return Ok(p);
        }
        if status == FontFaceLoadStatus::Loaded {
            return finish_loading(cx, this);
        }
        let p = cx.script.new_promise();
        face(cx, this, |f| f.loaded = Some(p.clone()))?;
        Ok(p)
    }

    fn constructor(
        cx: &mut Cx<'_>,
        family: String,
        source: StringOrBufferSource,
        descriptors: FontFaceDescriptors,
    ) -> Fallible<ObjectId> {
        let binary = matches!(&source, StringOrBufferSource::BufferSource(_));
        let id = cx.page.alloc(FontFaceObject {
            family,
            source,
            data: None,
            descriptors,
            status: FontFaceLoadStatus::Unloaded,
            loaded: None,
        });
        // Binary data needs no fetch: the face loads as soon as it exists,
        // once the constructor has handed it over.
        if binary {
            face(cx, id, |f| f.status = FontFaceLoadStatus::Loading)?;
            cx.page.queue_microtask(move |cx| {
                let _ = finish_loading(cx, id);
            });
        }
        Ok(id)
    }
}

impl web::FontFaceSetImpl for Web {
    fn add(cx: &mut Cx<'_>, this: ObjectId, font: ObjectId) -> Fallible<ObjectId> {
        let added = set(cx, this, |s| {
            if s.faces.contains(&font) {
                false
            } else {
                s.faces.push(font);
                true
            }
        })?;
        if added {
            cx.pin(font);
            activate(cx, font);
        }
        Ok(this)
    }

    fn delete(cx: &mut Cx<'_>, this: ObjectId, font: ObjectId) -> Fallible<bool> {
        let removed = set(cx, this, |s| {
            let before = s.faces.len();
            s.faces.retain(|&f| f != font);
            s.faces.len() != before
        })?;
        if removed {
            cx.unpin(font);
        }
        Ok(removed)
    }

    fn clear(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let faces = set(cx, this, std::mem::take)?.faces;
        for face in faces {
            cx.unpin(face);
        }
        Ok(())
    }

    fn load(cx: &mut Cx<'_>, this: ObjectId, font: String, _text: String) -> Fallible<PromiseRef> {
        let faces = set(cx, this, |s| s.faces.clone())?;
        let mut matching = Vec::new();
        for id in faces {
            if face(cx, id, |f| names_family(&font, &f.family))? {
                finish_loading(cx, id)?;
                matching.push(Value::Object(id));
            }
        }
        let promise = cx.script.new_promise();
        cx.script.resolve_promise(&promise, Value::Array(matching));
        Ok(promise)
    }

    fn check(cx: &mut Cx<'_>, this: ObjectId, font: String, _text: String) -> Fallible<bool> {
        for id in set(cx, this, |s| s.faces.clone())? {
            if face(cx, id, |f| {
                names_family(&font, &f.family) && f.status != FontFaceLoadStatus::Loaded
            })? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn ready(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<PromiseRef> {
        crate::stylesheets::with_engine(cx.page, |_, _| ());
        if let Some(p) = set(cx, this, |s| s.ready.clone())? {
            return Ok(p);
        }
        let p = cx.script.new_promise();
        cx.script.resolve_promise(&p, Value::Object(this));
        set(cx, this, |s| s.ready = Some(p.clone()))?;
        Ok(p)
    }

    fn status(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<FontFaceSetLoadStatus> {
        Ok(FontFaceSetLoadStatus::Loaded)
    }

    fn set_values(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        set(cx, this, |s| s.faces.clone())
    }
}

pub(crate) fn fonts_of(cx: &mut Cx<'_>, document: NodeId) -> ObjectId {
    let page: &PageState = cx.page;
    let known = page.fonts.by_document.borrow().get(&document).copied();
    if let Some(id) = known {
        return id;
    }
    let id = page.alloc(FontFaceSetObject::default());
    cx.pin(id);
    cx.page.fonts.by_document.borrow_mut().insert(document, id);
    id
}

impl web::FontFaceSourceForNodeImpl for Web {
    fn fonts(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        Ok(fonts_of(cx, this))
    }
}

/// `self.fonts` in a worker: the font set of the scope's own document.
impl web::FontFaceSourceForWindowImpl for Web {
    fn fonts(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        let document = cx.document();
        Ok(fonts_of(cx, document))
    }
}
