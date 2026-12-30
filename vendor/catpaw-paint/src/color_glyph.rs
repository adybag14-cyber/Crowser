//! Solid OpenType color layers. A color glyph has the advance of the
//! base glyph and the outlines of its layers, in their original order.
use super::{LayoutTree, Rgba, parley, skrifa};
use skrifa::raw::{
    TableProvider,
    tables::{
        colr::{BaseGlyph, Layer},
        cpal::{ColorRecord, PaletteType},
    },
};
use style::properties::ComputedValues;
use style::stylesheets::font_palette_values_rule::FontPaletteBase;
use style::values::specified::FontPalette;

pub(super) struct ColorLayers<'a> {
    bases: &'a [BaseGlyph],
    layers: &'a [Layer],
    colors: &'a [ColorRecord],
    overrides: Vec<(u16, Rgba)>,
}

impl<'a> ColorLayers<'a> {
    pub(super) fn new(
        font: &'a parley::FontData,
        style: Option<(&ComputedValues, &LayoutTree)>,
    ) -> Option<Self> {
        let face = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
        let colr = face.colr().ok()?;
        let bases = colr.base_glyph_records()?.ok()?;
        let layers = colr.layer_records()?.ok()?;
        if bases.is_empty() || layers.is_empty() {
            return None;
        }
        let cpal = face.cpal().ok()?;
        let colors = cpal.color_records_array()?.ok()?;
        let rows = cpal.color_record_indices();
        let count = usize::from(cpal.num_palette_entries());
        let by_kind = |kind: PaletteType| {
            cpal.palette_types_array()
                .and_then(Result::ok)
                .and_then(|values| values.iter().position(|v| v.get().contains(kind)))
                .unwrap_or(0)
        };
        let light = PaletteType::USABLE_WITH_LIGHT_BACKGROUND;
        let dark = PaletteType::USABLE_WITH_DARK_BACKGROUND;
        let mut overrides = Vec::new();
        let mut index = 0;
        if let Some((style, tree)) = style {
            let choice = &style.get_font().font_palette;
            if *choice == FontPalette::light() {
                index = by_kind(light);
            } else if *choice == FontPalette::dark() {
                index = by_kind(dark);
            } else if *choice != FontPalette::normal() {
                if let Some(rule) = tree.font_palette_rule(font, choice) {
                    index = match &rule.base_palette {
                        Some(FontPaletteBase::Light) => by_kind(light),
                        Some(FontPaletteBase::Dark) => by_kind(dark),
                        Some(FontPaletteBase::Index(n)) => {
                            n.0.resolve()
                                .and_then(|v| usize::try_from(v).ok())
                                .unwrap_or(0)
                        }
                        None => 0,
                    };
                    for item in &rule.override_colors {
                        if let Some((i, color)) = item.resolved_entry() {
                            if usize::from(i) < count {
                                overrides.push((i, Rgba::from_style(&color)));
                            }
                        }
                    }
                    overrides.reverse();
                    overrides.sort_by_key(|v| v.0);
                    overrides.dedup_by_key(|v| v.0);
                }
            }
        }
        let first = usize::from(rows.get(index).or_else(|| rows.first())?.get());
        let colors = colors.get(first..first + count)?;
        Some(Self {
            bases,
            layers,
            colors,
            overrides,
        })
    }

    fn parts(&self, glyph: u32) -> Option<&[Layer]> {
        let idx = self
            .bases
            .binary_search_by_key(&glyph, |record| record.glyph_id().to_u32())
            .ok()?;
        let record = &self.bases[idx];
        let start = usize::from(record.first_layer_index());
        let len = usize::from(record.num_layers());
        // Keep one pathological glyph from monopolizing a paint pass.
        if len == 0 || len > 1024 {
            return None;
        }
        self.layers.get(start..start + len)
    }

    fn paint(&self, slot: u16) -> Option<Rgba> {
        // FFFF is the current text paint. It also preserves gradients
        // used as the foreground by CanvasRenderingContext2D.
        if slot == u16::MAX {
            return None;
        }
        if let Ok(i) = self.overrides.binary_search_by_key(&slot, |v| v.0) {
            return Some(self.overrides[i].1);
        }
        let c = self.colors.get(usize::from(slot))?;
        Some(Rgba(
            [c.red(), c.green(), c.blue(), c.alpha()].map(|n| f32::from(n) / 255.),
        ))
    }
}

pub(super) fn outlines<'a>(
    colors: Option<&'a ColorLayers<'a>>,
    glyph: u32,
) -> impl Iterator<Item = (u32, Option<Rgba>)> + 'a {
    let layers = colors
        .and_then(|table| table.parts(glyph))
        .unwrap_or_default();
    let plain = layers.is_empty().then_some((glyph, None));
    plain.into_iter().chain(layers.iter().map(move |entry| {
        let slot = entry.palette_index();
        (
            entry.glyph_id().to_u32(),
            colors.and_then(|c| c.paint(slot)),
        )
    }))
}

// The same glyph and size can have several outlines on a page. Keep
// the common static case free of coordinate allocations. Each distinct
// variation tuple owns its key once across an entire run of glyphs.
type Outlines<T> = std::collections::HashMap<(u64, u32, u32, u32), Option<T>>;

#[derive(Clone, Debug)]
pub(super) struct OutlineCache<T, C> {
    plain: Outlines<T>,
    varied: std::collections::HashMap<Box<[C]>, Outlines<T>>,
}

impl<T, C: Clone + Eq + std::hash::Hash> OutlineCache<T, C> {
    pub(super) fn new() -> Self {
        Self {
            plain: Default::default(),
            varied: Default::default(),
        }
    }
    pub(super) fn at(&mut self, coords: &[C]) -> &mut Outlines<T> {
        if coords.is_empty() {
            return &mut self.plain;
        }
        if !self.varied.contains_key(coords) {
            self.varied.insert(Box::from(coords), Default::default());
        }
        self.varied.get_mut(coords).expect("registered variation")
    }
    pub(super) fn clear(&mut self) {
        self.plain.clear();
        self.varied.clear();
    }
}
