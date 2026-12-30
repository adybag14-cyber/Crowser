//! Static SVG image documents. Resolve no filesystem or network paths from
//! SVG markup. The enclosing document owns all resource loading.
use catpaw_paint::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

fn missing_svg_chars(bytes: &[u8]) -> Vec<char> {
    if !bytes.iter().any(|&b| b >= 0x80) {
        return Vec::new();
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ch in text.chars() {
        if !ch.is_ascii() && !out.contains(&ch) {
            out.push(ch);
            if out.len() >= 64 {
                break;
            }
        }
    }
    out
}

fn fonts_for(extra_chars: &[char]) -> usvg::fontdb::Database {
    use catpaw_text::fontique::{GenericFamily, QueryFamily, QueryStatus};
    use catpaw_text::skrifa::MetadataProvider as _;
    let mut database = usvg::fontdb::Database::new();
    let mut missing = extra_chars.to_vec();
    {
        let fonts = catpaw_text::shared_fonts();
        let mut fonts = fonts.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = &mut fonts.font_cx;
        let mut query = ctx.collection.query(&mut ctx.source_cache);
        for family in [
            GenericFamily::SansSerif,
            GenericFamily::Serif,
            GenericFamily::Monospace,
        ] {
            query.set_families(std::iter::once(QueryFamily::Generic(family)));
            query.matches_with(|f| {
                let raw = f.blob.as_ref();
                if !missing.is_empty()
                    && let Ok(face) = catpaw_text::skrifa::FontRef::from_index(raw, f.index)
                {
                    let cmap = face.charmap();
                    missing.retain(|&ch| cmap.map(ch).is_none());
                }
                database.load_font_data(raw.to_vec());
                QueryStatus::Stop
            });
        }
    }
    if !missing.is_empty() {
        for blob in catpaw_text::parley::installed_fallback_blobs(missing) {
            database.load_font_source(usvg::fontdb::Source::Binary(blob));
        }
    }
    database.set_sans_serif_family("DejaVu Sans");
    database.set_serif_family("DejaVu Serif");
    database.set_monospace_family("DejaVu Sans Mono");
    database
}

pub fn render(bytes: &[u8], size: Option<(u32, u32)>) -> Option<Pixmap> {
    if bytes.len() > 8 * 1024 * 1024
        || !bytes
            .get(..bytes.len().min(2048))?
            .windows(4)
            .any(|w| w == b"<svg" || w == b":svg")
    {
        return None;
    }
    let mut opt = usvg::Options {
        max_depth: 128,
        font_family: "DejaVu Sans".into(),
        ..Default::default()
    };
    if let Some((w, h)) = size {
        opt.default_size = usvg::Size::from_wh(w as f32, h as f32)?;
    }
    let extra = missing_svg_chars(bytes);
    let font = usvg::FontdbResolver::new(move || fonts_for(&extra));
    let resources = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            resolve_data: Box::new(|_, _, _, _| None),
        },
        font: &font,
    };
    let tree = usvg::Tree::from_data(bytes, &opt, &resources).ok()?;
    let intrinsic = tree.size();
    let (w, h) = size.unwrap_or_else(|| {
        (
            intrinsic.width().ceil() as u32,
            intrinsic.height().ceil() as u32,
        )
    });
    if w == 0 || h == 0 || w > 16384 || h > 16384 || u64::from(w) * u64::from(h) > 16_777_216 {
        return None;
    }
    let mut out = Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        Transform::from_scale(w as f32 / intrinsic.width(), h as f32 / intrinsic.height()),
        &mut out.as_mut(),
    );
    Some(out)
}

/// Apply a same-document SVG effect. Resource references use the
/// parsed local definitions only. Neither a filesystem nor a network
/// resolver is installed on the SVG parser.
pub fn fragment_effect(
    markup: &[u8],
    dest: &mut Pixmap,
    ts: Transform,
    filter: Option<&str>,
) -> bool {
    if markup.len() > 2 * 1024 * 1024
        || u64::from(dest.width()) * u64::from(dest.height()) > 16_777_216
    {
        return false;
    }
    let opt = usvg::Options {
        max_depth: 96,
        font_family: "DejaVu Sans".into(),
        ..Default::default()
    };
    let extra = missing_svg_chars(markup);
    let font = usvg::FontdbResolver::new(move || fonts_for(&extra));
    let resources = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            resolve_data: Box::new(|_, _, _, _| None),
        },
        font: &font,
    };
    let Ok(tree) = usvg::Tree::from_data(markup, &opt, &resources) else {
        return false;
    };
    if let Some(name) = filter {
        let Some(effect) = tree.filters().iter().find(|f| f.id() == name) else {
            return false;
        };
        let region = effect.rect();
        let (sx, sy) = ts.get_scale();
        let extent = (region.width() * sx, region.height() * sy);
        if !(extent.0 > 0. && extent.1 > 0. && extent.0 * extent.1 <= 16_777_216.) {
            return false;
        }
        let transform = filtra::Transform::new(sx, sy, ts.tx, ts.ty);
        let (width, height) = (dest.width(), dest.height());
        let map = filtra::cpu::PixmapMut::from_data(dest.data_mut(), width, height);
        filtra::apply(
            effect,
            map,
            &mut filtra::cpu::BufferPool::new(0),
            transform,
            |root, area, bounds, data| {
                let Some(mut out) = catpaw_paint::tiny_skia::PixmapMut::from_bytes(
                    data,
                    bounds.width(),
                    bounds.height(),
                ) else {
                    return;
                };
                let offset = Transform::from_row(
                    sx,
                    0.,
                    0.,
                    sy,
                    ts.tx + area.x * sx - bounds.x0 as f32,
                    ts.ty + area.y * sy - bounds.y0 as f32,
                );
                for node in root.children() {
                    if let Some(bbox) = node.abs_layer_bounding_box() {
                        let _ = resvg::render_node(
                            node,
                            offset.pre_translate(bbox.x(), bbox.y()),
                            &mut out,
                        );
                    }
                }
            },
        );
    } else {
        resvg::render(&tree, ts, &mut dest.as_mut());
    }
    true
}

/// Parse intrinsic dimensions separately from the viewport that the CSS
/// background sizing algorithm will select. A percentage is not an
/// intrinsic length. With no viewBox the content uses viewport coordinates.
pub fn background(bytes: &[u8]) -> Option<catpaw_paint::BackgroundImage> {
    background_resource(bytes, None)
}

pub fn background_resource(
    bytes: &[u8],
    fragment: Option<&str>,
) -> Option<catpaw_paint::BackgroundImage> {
    use std::rc::Rc;
    use svgtypes::{Length, LengthUnit, ViewBox};
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let document = usvg::roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    if !root.has_tag_name("svg") {
        return None;
    }
    let fragment = fragment.and_then(|id| {
        if bytes.len() > 2 * 1024 * 1024
            || id.is_empty()
            || document.descendants().take(4097).count() > 4096
        {
            return None;
        }
        let node = root.descendants().find(|n| n.attribute("id") == Some(id))?;
        let tag = node.tag_name();
        if !matches!(tag.name(), "mask" | "filter" | "clipPath")
            || tag
                .namespace()
                .is_some_and(|v| v != "http://www.w3.org/2000/svg")
        {
            return None;
        }
        let markup = text.get(root.first_child()?.range().start..root.last_child()?.range().end)?;
        Some((
            tag.name().to_owned(),
            Rc::<str>::from(markup),
            !node.children().any(|n| n.is_element()),
        ))
    });
    let length = |key| {
        let v: Length = root.attribute(key)?.trim().parse().ok()?;
        let unit = match v.unit {
            LengthUnit::None | LengthUnit::Px => 1.,
            LengthUnit::In => 96.,
            LengthUnit::Cm => 96. / 2.54,
            LengthUnit::Mm => 96. / 25.4,
            LengthUnit::Pt => 96. / 72.,
            LengthUnit::Pc => 16.,
            LengthUnit::Em | LengthUnit::Ex | LengthUnit::Percent => return None,
        };
        let px = (v.number * unit) as f32;
        (px.is_finite() && px >= 0.).then_some(px)
    };
    let (width, height) = (length("width"), length("height"));
    let ratio = width
        .zip(height)
        .map(|(w, h)| w / h)
        .or_else(|| {
            let view: ViewBox = root.attribute("viewBox")?.parse().ok()?;
            Some((view.w / view.h) as f32)
        })
        .filter(|r| *r > 0. && r.is_finite());

    // Change only the outer svg's two presentation attributes. Keep
    // viewBox, preserveAspectRatio, nested SVGs and all units intact.
    let start = root.range().start;
    let tag = text.get(start + 1..)?;
    let pos = start + 1 + tag.find(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
    let mut stripped = text.to_owned();
    let mut ranges: Vec<_> = root
        .attributes()
        .filter(|a| a.namespace().is_none() && matches!(a.name(), "width" | "height"))
        .map(|a| a.range())
        .collect();
    ranges.sort_by_key(|range| std::cmp::Reverse(range.start));
    for range in ranges {
        stripped.replace_range(range, "");
    }
    Some(catpaw_paint::BackgroundImage::Vector {
        width,
        height,
        ratio,
        fragment,
        render: Rc::new(move |w, h, px, py| {
            if !w.is_finite() || !h.is_finite() || px == 0 || py == 0 {
                return None;
            }
            // A cover constraint on a very wide or tall viewBox can give a
            // tile billions of CSS pixels. Retain its coordinate space and
            // sample at bounded resolution instead of allocating the tile.
            let (px, py) = if px > 16384 || py > 16384 || u64::from(px) * u64::from(py) > 16_777_216
            {
                (px.min(4096), py.min(4096))
            } else {
                (px, py)
            };
            let mut xml = stripped.clone();
            xml.insert_str(pos, &format!(r#" width="{w}" height="{h}""#));
            render(xml.as_bytes(), Some((px, py)))
        }),
    })
}
