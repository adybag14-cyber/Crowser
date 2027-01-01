//! Font metrics for the style engine: `ex`, `ch`, `cap` and `ic` units,
//! `line-height: normal` and the like are resolved against the fonts
//! `catpaw-text` bundles.

use std::sync::{Arc, Mutex};

use catpaw_text::Fonts;
use catpaw_text::fontique::{
    Attributes, FontStyle, FontWeight, FontWidth, GenericFamily, QueryFamily,
};
use style::device::servo::FontMetricsProvider;
use style::font_metrics::FontMetrics;
use style::properties::style_structs::Font;
use style::values::computed::font::{GenericFontFamily, QueryFontMetricsFlags, SingleFontFamily};
use style::values::computed::{CSSPixelLength, Length};

/// Answers Stylo's font metrics queries from the shared font context.
#[derive(Clone)]
pub(crate) struct CatFontMetricsProvider {
    fonts: Arc<Mutex<Arc<Mutex<Fonts>>>>,
}

impl CatFontMetricsProvider {
    pub fn use_collection(&self, next: &Arc<Mutex<Fonts>>) -> bool {
        let mut current = self.fonts.lock().unwrap_or_else(|e| e.into_inner());
        if Arc::ptr_eq(&current, next) {
            return false;
        }
        *current = next.clone();
        true
    }
    pub(crate) fn new() -> Self {
        Self {
            fonts: Arc::new(Mutex::new(catpaw_text::shared_fonts())),
        }
    }
}

impl std::fmt::Debug for CatFontMetricsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CatFontMetricsProvider")
    }
}

/// The Parley generic family a CSS generic stands for.
pub fn generic_family(generic: GenericFontFamily) -> GenericFamily {
    match generic {
        GenericFontFamily::Serif => GenericFamily::Serif,
        GenericFontFamily::Monospace => GenericFamily::Monospace,
        GenericFontFamily::Cursive => GenericFamily::Cursive,
        GenericFontFamily::Fantasy => GenericFamily::Fantasy,
        GenericFontFamily::SystemUi => GenericFamily::SystemUi,
        GenericFontFamily::SansSerif | GenericFontFamily::None => GenericFamily::SansSerif,
    }
}

/// CSS permits an explicitly empty quoted family name. Fontique
/// reserves an empty key for a missing name. U+0000 cannot occur in
/// parsed CSS names, so this internal spelling cannot shadow an author.
pub fn family_key(name: &str) -> &str {
    if name.is_empty() { "\0" } else { name }
}

/// The families of a `font-family` list as Parley queries them.
pub fn query_families(font: &Font) -> Vec<QueryFamily<'_>> {
    font.font_family
        .families
        .list
        .iter()
        .map(|family| match family {
            SingleFontFamily::FamilyName(name) => {
                // Legacy names for the platform's UI font.
                let name: &str = &name.name;
                if matches!(name, "-apple-system" | "BlinkMacSystemFont") {
                    QueryFamily::Generic(GenericFamily::SystemUi)
                } else {
                    QueryFamily::Named(family_key(name))
                }
            }
            SingleFontFamily::Generic(generic) => QueryFamily::Generic(generic_family(*generic)),
        })
        .collect()
}

/// The weight, width and style of a `font` as Parley matches them.
pub fn query_attributes(font: &Font) -> Attributes {
    Attributes {
        width: FontWidth::from_percentage(font.font_width.0.to_float()),
        weight: FontWeight::new(font.font_weight.value()),
        style: match font.font_style {
            style::values::computed::font::FontStyle::NORMAL => FontStyle::Normal,
            style::values::computed::font::FontStyle::ITALIC => FontStyle::Italic,
            oblique => FontStyle::Oblique(Some(oblique.oblique_degrees())),
        },
    }
}

/// CSS Fonts selects the first available face for a strut and font
/// metrics by considering the declared coverage of U+0020. That face
/// can differ from the one that supplies a particular rendered glyph.
pub fn first_metrics(
    fonts: &mut Fonts,
    font: &Font,
    size: f32,
) -> Option<catpaw_text::FontMetrics> {
    let families = query_families(font);
    let attributes = query_attributes(font);
    if !fonts.layout_cx.has_coverage_limits() {
        return fonts
            .metrics(families.into_iter(), attributes, size)
            .or_else(|| {
                fonts.metrics(
                    std::iter::once(QueryFamily::Generic(GenericFamily::Serif)),
                    attributes,
                    size,
                )
            });
    }
    let first = {
        use catpaw_text::fontique::QueryStatus;
        let mut query = fonts
            .font_cx
            .collection
            .query(&mut fonts.font_cx.source_cache);
        query.set_families(families);
        query.set_attributes(attributes);
        let mut result = None;
        query.matches_with(|item| {
            if !fonts.layout_cx.covers(item.blob.id(), ' ') {
                return QueryStatus::Continue;
            }
            result = Some(item.family.0);
            QueryStatus::Stop
        });
        result
    };
    let key = first
        .map(QueryFamily::Id)
        .unwrap_or(QueryFamily::Generic(GenericFamily::Serif));
    fonts.metrics(std::iter::once(key), attributes, size)
}

// Read the unscaled advance, then scale once like the text shaper.
// The font reader's 16.16 scale can lose precision even for a one-em
// advance. Snapping each advance to 1/64px compounds that error in runs.
fn zero_advance(fonts: &mut Fonts, font: &Font, size: f32) -> Option<f32> {
    use catpaw_text::fontique::QueryStatus;
    use catpaw_text::skrifa::{
        FontRef, MetadataProvider,
        instance::{LocationRef, Size},
    };

    let mut query = fonts
        .font_cx
        .collection
        .query(&mut fonts.font_cx.source_cache);
    let mut families = query_families(font);
    families.push(QueryFamily::Generic(GenericFamily::Serif));
    query.set_families(families);
    query.set_attributes(query_attributes(font));
    let mut result = None;
    query.matches_with(|face| {
        if !fonts.layout_cx.covers(face.blob.id(), '0') {
            return QueryStatus::Continue;
        }
        let Ok(data) = FontRef::from_index(face.blob.as_ref(), face.index) else {
            return QueryStatus::Continue;
        };
        let Some(glyph) = data.charmap().map('0') else {
            return QueryStatus::Continue;
        };
        let location = LocationRef::default();
        let units = data.metrics(Size::unscaled(), location).units_per_em;
        if units != 0 {
            result = data
                .glyph_metrics(Size::unscaled(), location)
                .advance_width(glyph)
                .map(|width| width * size / f32::from(units));
        }
        QueryStatus::Stop
    });
    result
}

impl FontMetricsProvider for CatFontMetricsProvider {
    fn query_font_metrics(
        &self,
        _vertical: bool,
        font: &Font,
        base_size: CSSPixelLength,
        flags: QueryFontMetricsFlags,
    ) -> FontMetrics {
        let size = base_size.px();
        let metrics = {
            let collection = self.fonts.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut fonts = collection.lock().unwrap_or_else(|e| e.into_inner());
            let mut metrics = first_metrics(&mut fonts, font, size);
            if flags.contains(QueryFontMetricsFlags::NEEDS_CH)
                && let Some(m) = &mut metrics
            {
                m.zero_advance = zero_advance(&mut fonts, font, size).or(m.zero_advance);
            }
            metrics
        };
        let Some(metrics) = metrics else {
            return FontMetrics::default();
        };
        let length = |px: f32| Length::new((px * 64.).round() / 64.);
        FontMetrics {
            x_height: metrics.x_height.map(length),
            zero_advance_measure: metrics.zero_advance.map(Length::new),
            cap_height: metrics.cap_height.map(length),
            ic_width: metrics.ic_advance.map(length),
            ascent: length(metrics.ascent),
            script_percent_scale_down: None,
            script_script_percent_scale_down: None,
        }
    }

    fn base_size_for_generic(&self, generic: GenericFontFamily) -> Length {
        // Browsers size monospace text at 13px by default, everything else at 16px.
        Length::new(if generic == GenericFontFamily::Monospace {
            13.0
        } else {
            16.0
        })
    }
}
