//! Static SVG image documents. Resolve no filesystem or network paths from
//! SVG markup. The enclosing document owns all resource loading.
use catpaw_paint::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

fn fonts() -> usvg::fontdb::Database {
    use catpaw_text::fontique::{GenericFamily, QueryFamily, QueryStatus};
    let mut database = usvg::fontdb::Database::new();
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
            database.load_font_data(f.blob.as_ref().to_vec());
            QueryStatus::Stop
        });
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
    let font = usvg::FontdbResolver::new(fonts);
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
