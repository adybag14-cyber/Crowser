// Copyright 2021 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Text shaping implementation using `harfrust`for shaping
//! and `icu` for text analysis.

use alloc::vec::Vec;
use core::mem;
use core::ops::RangeInclusive;
use harfrust::ShapeOptions;

use super::layout::Layout;
use super::resolve::{ResolveContext, Resolved, ResolvedStyle};
use super::style::{Brush, FontFeature, FontVariation};
use crate::analysis::cluster::{Char, CharCluster, Status};
use crate::analysis::{AnalysisDataSources, CharInfo};
use crate::convert::script_to_harfrust;
use crate::inline_box::InlineBox;
use crate::lru_cache::LruCache;
use crate::util::nearly_eq;
use crate::{FontData, convert};
use fontique::Language;
use icu_properties::props::Script;

use fontique::{self, Query, QueryFamily, QueryFont};

mod cache;
#[cfg(feature = "std")]
mod installed;
#[cfg(feature = "std")]
pub use installed::fallback_blobs as installed_fallback_blobs;
mod spacing;

// Empty means the font's own cmap is authoritative. Custom ranges
// arrive in sorted, disjoint order and never affect another blob.
#[derive(Default)]
pub(crate) struct Coverage {
    ranges: Vec<(u64, Vec<(u32, u32)>)>,
}
impl Coverage {
    pub(crate) fn has_limits(&self) -> bool {
        !self.ranges.is_empty()
    }
    pub(crate) fn register(&mut self, blob: u64, ranges: &[(u32, u32)]) {
        if ranges.is_empty() && self.ranges.is_empty() {
            return;
        }
        self.ranges.retain(|entry| entry.0 != blob);
        if !ranges.is_empty() {
            self.ranges.push((blob, ranges.to_vec()));
        }
    }
    fn lookup(&self, blob: u64) -> Option<&[(u32, u32)]> {
        self.ranges
            .iter()
            .find(|entry| entry.0 == blob)
            .map(|entry| entry.1.as_slice())
    }
    pub(crate) fn allows(&self, blob: u64, ch: char) -> bool {
        self.lookup(blob).is_none_or(|ranges| permitted(ranges, ch))
    }
}
fn permitted(ranges: &[(u32, u32)], ch: char) -> bool {
    let n = u32::from(ch);
    let i = ranges.partition_point(|r| r.1 < n);
    ranges.get(i).is_some_and(|r| r.0 <= n)
}

pub(crate) struct ShapeContext {
    pub(crate) coverage: Coverage,
    pub(crate) spacing_boundaries: Vec<usize>,
    face_settings: Vec<FaceSettings>,
    shape_data_cache: LruCache<cache::ShapeDataKey, FaceData>,
    shape_instance_cache: LruCache<cache::ShapeInstanceId, harfrust::ShaperInstance>,
    shape_plan_cache: LruCache<cache::ShapePlanId, harfrust::ShapePlan>,
    unicode_buffer: Option<harfrust::UnicodeBuffer>,
    features: Vec<harfrust::Feature>,
    char_cluster: CharCluster,
}

impl Default for ShapeContext {
    fn default() -> Self {
        const MAX_ENTRIES: usize = 16;
        Self {
            shape_data_cache: LruCache::new(MAX_ENTRIES),
            shape_instance_cache: LruCache::new(MAX_ENTRIES),
            shape_plan_cache: LruCache::new(MAX_ENTRIES),
            unicode_buffer: Some(harfrust::UnicodeBuffer::new()),
            features: Vec::new(),
            char_cluster: CharCluster::default(),
            face_settings: Vec::new(),
            coverage: Coverage::default(),
            spacing_boundaries: Vec::new(),
        }
    }
}

struct FaceSettings {
    blob: u64,
    slant: Option<(f32, f32)>,
    features: Vec<FontFeature>,
    variations: Vec<FontVariation>,
}

impl ShapeContext {
    pub(crate) fn set_face_settings(
        &mut self,
        blob: u64,
        features: &[([u8; 4], u16)],
        variations: &[([u8; 4], f32)],
        slant: Option<(f32, f32)>,
    ) {
        use crate::setting::Tag;
        let empty = features.is_empty() && variations.is_empty() && slant.is_none();
        if empty && self.face_settings.is_empty() {
            return;
        }
        self.face_settings.retain(|entry| entry.blob != blob);
        if empty {
            return;
        }
        self.face_settings.push(FaceSettings {
            blob,
            slant,
            features: features
                .iter()
                .map(|(tag, n)| FontFeature::new(Tag::new(tag), *n))
                .collect(),
            variations: variations
                .iter()
                .map(|(tag, v)| FontVariation::new(Tag::new(tag), *v))
                .collect(),
        });
    }
}

// The set of registered axes is fixed for a face. Check it once on a
// shaper cache miss. Static fonts never need an extra variation list.
struct FaceData {
    shaper: harfrust::ShaperData,
    optical: bool,
    slant: bool,
    italic: bool,
}

impl FaceData {
    fn new(font: &QueryFont, shaper: harfrust::ShaperData) -> Self {
        use skrifa::MetadataProvider;
        let mut result = Self {
            shaper,
            optical: false,
            slant: false,
            italic: false,
        };
        if let Ok(face) = skrifa::FontRef::from_index(font.blob.as_ref(), font.index) {
            for axis in face.axes().iter() {
                match &axis.tag().to_be_bytes() {
                    b"opsz" => result.optical = true,
                    b"slnt" => result.slant = true,
                    b"ital" => result.italic = true,
                    _ => {}
                }
            }
        }
        result
    }

    fn defaults(
        &self,
        item: &Item,
        attrs: &fontique::Attributes,
        slant: Option<(f32, f32)>,
        explicit: Option<&[FontVariation]>,
        out: &mut Vec<FontVariation>,
    ) {
        use crate::setting::Tag;
        use fontique::FontStyle;
        let mut push = |name: &[u8; 4], value| {
            let tag = Tag::new(name);
            if !explicit.unwrap_or_default().iter().any(|s| s.tag == tag) {
                out.push(FontVariation::new(tag, value));
            }
        };
        if self.optical && item.auto_optical_size {
            push(b"opsz", item.size);
        }
        if let Some((lo, hi)) = slant {
            // Restrict only the high-level style. Descriptor variations
            // and explicit CSS coordinates are applied later in the cascade.
            if self.italic {
                push(b"ital", 0.);
            }
            if self.slant {
                let requested = match attrs.style {
                    FontStyle::Normal => 0.,
                    FontStyle::Italic => 14.,
                    FontStyle::Oblique(angle) => angle.unwrap_or(14.),
                };
                push(b"slnt", -requested.clamp(lo, hi));
            }
            return;
        }
        match attrs.style {
            FontStyle::Italic if self.italic => push(b"ital", 1.0),
            FontStyle::Italic if self.slant => push(b"slnt", -14.0),
            FontStyle::Oblique(degrees) if self.slant => push(b"slnt", -degrees.unwrap_or(14.0)),
            _ => {}
        }
    }
}

fn language_tag(override_tag: u32) -> Option<harfrust::Language> {
    if override_tag == 0 {
        return None;
    }
    let tag = override_tag.to_be_bytes();
    let mut bytes = *b"x-hbot    ";
    let mut n = 6;
    for b in tag {
        if b == b' ' {
            break;
        }
        // HarfRust normalizes private-use tags to uppercase. Do not
        // resolve a different, case-sensitive language system in its place.
        if !(b.is_ascii_uppercase() || b.is_ascii_digit()) {
            return None;
        }
        bytes[n] = b;
        n += 1;
    }
    if n == 6 {
        return None;
    }
    harfrust::Language::new(&bytes[..n])
}

struct Item {
    style_index: u16,
    size: f32,
    script: Script,
    level: u8,
    locale: Option<Language>,
    language_override: u32,
    auto_optical_size: bool,
    half_width: bool,
    variations: Resolved<FontVariation>,
    features: Resolved<FontFeature>,
    word_spacing: f32,
    letter_spacing: f32,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn shape_text<'a, B: Brush>(
    rcx: &'a ResolveContext,
    mut fq: Query<'a>,
    styles: &'a [ResolvedStyle<B>],
    inline_boxes: &[InlineBox],
    infos: &[(CharInfo, u16)],
    levels: &[u8],
    scx: &mut ShapeContext,
    mut text: &str,
    layout: &mut Layout<B>,
    analysis_data_sources: &AnalysisDataSources,
) {
    // If we have both empty text and no inline boxes, shape with a fake space
    // to generate metrics that can be used to size a cursor.
    if text.is_empty() && inline_boxes.is_empty() {
        text = " ";
    }
    // Do nothing if there is no text or styles (there should always be a default style)
    if text.is_empty() || styles.is_empty() {
        // Process any remaining inline boxes whose index is greater than the length of the text
        for box_idx in 0..inline_boxes.len() {
            // Push the box to the list of items
            layout.data.push_inline_box(box_idx);
        }
        return;
    }

    layout.data.spacing_from_breaks = !scx.spacing_boundaries.is_empty();
    // Setup mutable state for iteration
    let initial_style_index = infos.first().map_or(0, |(_, style_index)| *style_index);
    let mut style = &styles[initial_style_index as usize];
    let mut item = Item {
        style_index: initial_style_index,
        size: style.font_size,
        level: levels.first().copied().unwrap_or(0),
        script: infos
            .iter()
            .map(|x| x.0.script)
            .find(|&script| real_script(script))
            .unwrap_or(Script::Latin),
        locale: style.locale,
        language_override: style.language_override,
        auto_optical_size: style.auto_optical_size,
        half_width: false,
        variations: style.font_variations,
        features: style.font_features,
        word_spacing: style.word_spacing,
        letter_spacing: style.letter_spacing,
    };

    let mut char_range = 0..0;
    let mut text_range = 0..0;

    let mut inline_box_iter = inline_boxes.iter().enumerate();
    let mut current_box = inline_box_iter.next();

    // Iterate over characters in the text
    for ((char_index, (byte_index, ch)), (info, style_index)) in
        text.char_indices().enumerate().zip(infos)
    {
        let mut break_run = false;
        let mut script = info.script;
        if !real_script(script) {
            script = item.script;
        }
        let level = levels.get(char_index).copied().unwrap_or(0);
        if item.style_index != *style_index {
            item.style_index = *style_index;
            style = &styles[*style_index as usize];
            if !nearly_eq(style.font_size, item.size)
                || style.locale != item.locale
                || style.language_override != item.language_override
                || style.auto_optical_size != item.auto_optical_size
                || style.font_variations != item.variations
                || style.font_features != item.features
                || !nearly_eq(style.letter_spacing, item.letter_spacing)
                || !nearly_eq(style.word_spacing, item.word_spacing)
            {
                break_run = true;
            }
        }

        let half_width = !ch.is_ascii()
            && spacing::half_width(
                text,
                byte_index,
                char_index,
                ch,
                infos,
                styles,
                inline_boxes,
                &scx.spacing_boundaries,
            );
        if level != item.level || script != item.script || half_width != item.half_width {
            break_run = true;
        }

        // Check if there is an inline box at this index
        // Note:
        //   - We loop because there may be multiple boxes at this index
        //   - We do this *before* processing the text run because we need to know whether we should
        //     break the run due to the presence of an inline box.
        let mut deferred_boxes: Option<RangeInclusive<usize>> = None;
        while let Some((box_idx, inline_box)) = current_box {
            if inline_box.index == byte_index {
                break_run = true;
                if let Some(boxes) = &mut deferred_boxes {
                    deferred_boxes = Some((*boxes.start())..=box_idx);
                } else {
                    deferred_boxes = Some(box_idx..=box_idx);
                };
                // Update the current box to the next box
                current_box = inline_box_iter.next();
            } else {
                break;
            }
        }

        if break_run && !text_range.is_empty() {
            shape_item(
                &mut fq,
                rcx,
                styles,
                &item,
                scx,
                text,
                &text_range,
                &char_range,
                infos,
                layout,
                analysis_data_sources,
            );
            item.size = style.font_size;
            item.level = level;
            item.script = script;
            item.locale = style.locale;
            item.language_override = style.language_override;
            item.auto_optical_size = style.auto_optical_size;
            item.variations = style.font_variations;
            item.features = style.font_features;
            item.word_spacing = style.word_spacing;
            item.letter_spacing = style.letter_spacing;
            text_range.start = text_range.end;
            char_range.start = char_range.end;
        }

        item.half_width = half_width;

        if let Some(deferred_boxes) = deferred_boxes {
            for box_idx in deferred_boxes {
                layout.data.push_inline_box(box_idx);
            }
        }

        text_range.end += ch.len_utf8();
        char_range.end += 1;
    }

    if !text_range.is_empty() {
        shape_item(
            &mut fq,
            rcx,
            styles,
            &item,
            scx,
            text,
            &text_range,
            &char_range,
            infos,
            layout,
            analysis_data_sources,
        );
    }

    // Process any remaining inline boxes whose index is greater than the length of the text
    if let Some((box_idx, _inline_box)) = current_box {
        layout.data.push_inline_box(box_idx);
    }
    for (box_idx, _inline_box) in inline_box_iter {
        layout.data.push_inline_box(box_idx);
    }
}

// Rebuilds the provided `char_cluster` in-place using the existing allocation
// for the given grapheme `segment_text`, consuming items from `item_infos_iter`.
fn fill_cluster_in_place(
    segment_text: &str,
    item_infos_iter: &mut core::slice::Iter<'_, (CharInfo, u16)>,
    code_unit_offset_in_string: &mut usize,
    char_cluster: &mut CharCluster,
) {
    // Reset cluster but keep allocation
    char_cluster.clear();

    let mut force_normalize = false;
    let mut is_emoji_or_pictograph = false;
    let mut map_len: u8 = 0;
    let start = *code_unit_offset_in_string as u32;

    for ((_, ch), (info, style_index)) in segment_text.char_indices().zip(item_infos_iter.by_ref())
    {
        force_normalize |= info.force_normalize();
        // TODO - make emoji detection more complete, as per (except using composite Trie tables as
        //  much as possible:
        //  https://github.com/conor-93/parley/blob/4637d826732a1a82bbb3c904c7f47a16a21cceec/parley/src/shape/mod.rs#L221-L269
        is_emoji_or_pictograph |= info.is_emoji_or_pictograph();
        *code_unit_offset_in_string += ch.len_utf8();

        // TODO: Explore ignoring other modifiers in determining `contributes_to_shaping`:
        //  regional indicators, subdivision flag tag sequences, skin tone modifiers
        //  See also: https://github.com/google/emoji-segmenter

        // If the color emoji has a non-printing variation selector, ignore the variation selector.
        // Its presentation depends on the platform and font.
        //
        // e.g.
        //  - `U+270C + U+FE0F`: `✌`, force basic presentation
        //  - `U+270C + U+FE0F`: `✌️`, force emoji presentation
        //
        // <https://www.unicode.org/reports/tr37/>
        let is_emoji_with_non_printing_variation_selector =
            is_emoji_or_pictograph && info.is_variation_selector();

        let contributes_to_shaping =
            info.contributes_to_shaping() && !is_emoji_with_non_printing_variation_selector;
        if contributes_to_shaping {
            map_len += 1;
        }

        char_cluster.chars.push(Char {
            ch,
            contributes_to_shaping,
            glyph_id: 0,
            style_index: *style_index,
            is_control_character: info.is_control(),
        });
    }

    // Finalize cluster metadata
    let end = *code_unit_offset_in_string as u32;
    char_cluster.is_emoji = is_emoji_or_pictograph;
    char_cluster.map_len = map_len;
    char_cluster.start = start;
    char_cluster.end = end;
    char_cluster.force_normalize = force_normalize;
}

fn shape_item<'a, B: Brush>(
    fq: &mut Query<'a>,
    rcx: &'a ResolveContext,
    styles: &'a [ResolvedStyle<B>],
    item: &Item,
    scx: &mut ShapeContext,
    text: &str,
    text_range: &core::ops::Range<usize>,
    char_range: &core::ops::Range<usize>,
    infos: &[(CharInfo, u16)],
    layout: &mut Layout<B>,
    analysis_data_sources: &AnalysisDataSources,
) {
    let item_text = &text[text_range.clone()];
    let item_infos = &infos[char_range.start..char_range.end]; // Only process current item
    let first_style_index = item_infos[0].1;
    let fb_script = convert::script_to_fontique(item.script, analysis_data_sources);
    let mut font_selector = FontSelector::new(
        fq,
        rcx,
        styles,
        first_style_index,
        fb_script,
        item.locale,
        &scx.coverage,
    );

    let primary = font_selector.primary_for_ascii(item_text, item_infos);
    let mut boundaries_iter = primary
        .is_none()
        .then(|| {
            analysis_data_sources
                .grapheme_segmenter()
                .segment_str(item_text)
        })
        .into_iter()
        .flatten()
        .skip(1);
    let mut item_infos_iter = item_infos.iter();
    let mut code_unit_offset_in_string = text_range.start;
    let char_cluster = &mut scx.char_cluster;
    let mut current_boundary;
    let mut current_font = if let Some(font) = primary {
        // Only the range is consumed before shaping when a single font
        // has been selected. No synthetic character or cluster is added.
        char_cluster.clear();
        char_cluster.start = text_range.start as u32;
        char_cluster.end = text_range.end as u32;
        current_boundary = item_text.len();
        Some(font)
    } else {
        let Some(end) = boundaries_iter.next() else {
            return;
        };
        current_boundary = end;
        fill_cluster_in_place(
            &item_text[..end],
            &mut item_infos_iter,
            &mut code_unit_offset_in_string,
            char_cluster,
        );
        font_selector.select_font(char_cluster, analysis_data_sources)
    };

    // Main segmentation loop (based on swash shape_clusters) - only within current item
    while let Some(font) = current_font.take() {
        // Collect all clusters for this font segment
        let cluster_range = char_cluster.range();
        let segment_start_offset = cluster_range.start as usize - text_range.start;
        let mut segment_end_offset = cluster_range.end as usize - text_range.start;

        for next_boundary in boundaries_iter.by_ref() {
            // Build next cluster in-place
            let last_boundary = current_boundary;
            current_boundary = next_boundary;
            fill_cluster_in_place(
                &item_text[last_boundary..current_boundary],
                &mut item_infos_iter,
                &mut code_unit_offset_in_string,
                char_cluster,
            );

            if let Some(next_font) = font_selector.select_font(char_cluster, analysis_data_sources)
            {
                if next_font != font {
                    current_font = Some(next_font);
                    break;
                } else {
                    // Same font - add to current segment
                    segment_end_offset = char_cluster.range().end as usize - text_range.start;
                }
            } else {
                // No font determined, continue to next cluster
                continue;
            }
        }

        // Shape this font segment with harfrust
        let segment_text = &item_text[segment_start_offset..segment_end_offset];
        // Shape the entire segment text including newlines
        // The line breaking algorithm will handle newlines automatically

        // TODO: How do we want to handle errors like this?
        let font_ref =
            harfrust::FontRef::from_index(font.font.blob.as_ref(), font.font.index).unwrap();

        // Create harfrust shaper
        let shaper_data = scx.shape_data_cache.entry(
            cache::ShapeDataKey::new(font.font.blob.id(), font.font.index),
            || FaceData::new(&font.font, harfrust::ShaperData::new(&font_ref)),
        );
        let supplied = rcx.variations(item.variations);
        let mut variations = Vec::new();
        let defaults = scx
            .face_settings
            .iter()
            .find(|f| f.blob == font.font.blob.id());
        shaper_data.defaults(
            item,
            &font.attrs,
            defaults.and_then(|f| f.slant),
            supplied,
            &mut variations,
        );
        if let Some(face) = defaults {
            for setting in &face.variations {
                if !supplied
                    .unwrap_or_default()
                    .iter()
                    .any(|v| v.tag == setting.tag)
                {
                    if let Some(current) = variations.iter_mut().find(|v| v.tag == setting.tag) {
                        if setting.tag.to_bytes() != *b"opsz" {
                            *current = *setting;
                        }
                    } else {
                        variations.push(*setting);
                    }
                }
            }
        }
        let effective = if variations.is_empty() {
            supplied
        } else {
            variations.extend_from_slice(supplied.unwrap_or_default());
            Some(variations.as_slice())
        };
        let instance = scx.shape_instance_cache.entry(
            cache::ShapeInstanceKey::new(
                font.font.blob.id(),
                font.font.index,
                &font.font.synthesis,
                effective,
            ),
            || {
                harfrust::ShaperInstance::from_variations(
                    &font_ref,
                    variations_iter(&font.font.synthesis, effective),
                )
            },
        );

        let direction = if item.level & 1 != 0 {
            harfrust::Direction::RightToLeft
        } else {
            harfrust::Direction::LeftToRight
        };
        let hb_script = script_to_harfrust(fb_script);
        let language = language_tag(item.language_override).or_else(|| {
            item.locale
                .as_ref()
                .and_then(|lang| lang.language().parse::<harfrust::Language>().ok())
        });
        scx.features.clear();
        let requested = rcx.features(item.features).unwrap_or_default();
        let face_features = defaults.map(|f| f.features.as_slice()).unwrap_or_default();
        let inherited = face_features
            .iter()
            .filter(|f| !requested.iter().any(|r| r.tag == f.tag));
        for feature in inherited.chain(requested.iter()) {
            scx.features.push(harfrust::Feature::new(
                harfrust::Tag::new(&feature.tag.to_bytes()),
                feature.value as u32,
                ..,
            ));
        }
        // Explicit width alternatives take precedence. The glyph stream
        // currently uses horizontal advances even for rotated line boxes.
        if item.half_width
            && !scx.features.iter().any(|setting| {
                matches!(
                    &setting.tag.into_bytes(),
                    b"halt" | b"vhal" | b"chws" | b"vchw"
                ) || setting.value != 0
                    && matches!(
                        &setting.tag.into_bytes(),
                        b"palt" | b"vpal" | b"pwid" | b"hwid" | b"fwid" | b"qwid" | b"twid"
                    )
            })
        {
            scx.features
                .push(harfrust::Feature::new(harfrust::Tag::new(b"halt"), 1, ..));
        }
        let harf_shaper = shaper_data
            .shaper
            .shaper(&font_ref)
            .instance(Some(instance))
            .build();
        let shaper_plan = scx.shape_plan_cache.entry(
            cache::ShapePlanKey::new(
                font.font.blob.id(),
                font.font.index,
                &font.font.synthesis,
                direction,
                hb_script,
                language.clone(),
                &scx.features,
                effective,
            ),
            || {
                harfrust::ShapePlan::new(
                    &harf_shaper,
                    direction,
                    Some(hb_script),
                    language.as_ref(),
                    &scx.features,
                )
            },
        );

        // Prepare harfrust buffer
        let mut buffer = mem::take(&mut scx.unicode_buffer).unwrap();
        buffer.clear();

        // Use the entire segment text including newlines
        buffer.reserve(segment_text.len());
        for (i, ch) in segment_text.chars().enumerate() {
            // Ensure that each cluster's index matches the index into `infos`. This is required
            // for efficient cluster lookup within `data.rs`.
            //
            // In other words, instead of using `buffer.push_str`, which iterates `segment_text`
            // with `char_indices`, push each char individually via `.chars` with a cluster index
            // that matches its `infos` counterpart. This allows us to lookup `infos` via cluster
            // index in `data.rs`.
            // Shape a preserved horizontal tab as a blank glyph. Keep
            // its original source character and byte index for layout.
            buffer.add(if ch == '\t' { ' ' } else { ch }, i as u32);
        }

        buffer.set_direction(direction);

        buffer.set_script(hb_script);

        if let Some(lang) = language {
            buffer.set_language(lang);
        }

        let glyph_buffer = harf_shaper.shape(
            buffer,
            ShapeOptions::new()
                .plan(Some(shaper_plan))
                .features(&scx.features)
                .point_size(Some(item.size)),
        );

        // Extract relevant CharInfo slice for this segment
        let char_start = char_range.start + item_text[..segment_start_offset].chars().count();
        let segment_char_start = char_start - char_range.start;
        let segment_char_count = segment_text.chars().count();
        let segment_infos =
            &item_infos[segment_char_start..(segment_char_start + segment_char_count)];

        // Push harfrust-shaped run for the entire segment
        layout.data.push_run(
            FontData::new(font.font.blob.clone(), font.font.index),
            item.size,
            font.attrs,
            font.font.synthesis,
            &glyph_buffer,
            item.level,
            item.style_index,
            item.word_spacing,
            item.letter_spacing,
            segment_text,
            segment_infos,
            (text_range.start + segment_start_offset)..(text_range.start + segment_end_offset),
            harf_shaper.coords(),
        );

        // Replace buffer to reuse allocation in next iteration.
        scx.unicode_buffer = Some(glyph_buffer.clear());
    }
}

fn real_script(script: Script) -> bool {
    script != Script::Common && script != Script::Unknown && script != Script::Inherited
}

fn variations_iter<'a>(
    synthesis: &'a fontique::Synthesis,
    item: Option<&'a [FontVariation]>,
) -> impl Iterator<Item = harfrust::Variation> + 'a {
    synthesis
        .variation_settings()
        .iter()
        .filter(move |(tag, _)| {
            !item
                .unwrap_or_default()
                .iter()
                .any(|v| v.tag.to_bytes() == tag.to_be_bytes())
        })
        .map(|(tag, value)| harfrust::Variation {
            tag: *tag,
            value: *value,
        })
        .chain(
            item.unwrap_or(&[])
                .iter()
                .map(|variation| harfrust::Variation {
                    tag: harfrust::Tag::new(&variation.tag.to_bytes()),
                    value: variation.value,
                }),
        )
}

struct FontSelector<'a, 'b, B: Brush> {
    query: &'b mut Query<'a>,
    coverage: &'b Coverage,
    fonts_id: Option<usize>,
    #[cfg(feature = "std")]
    region: installed::Locale,
    #[cfg(feature = "std")]
    system: Option<alloc::boxed::Box<SelectedFont>>,
    rcx: &'a ResolveContext,
    styles: &'a [ResolvedStyle<B>],
    style_index: u16,
    attrs: fontique::Attributes,
    variations: &'a [FontVariation],
    features: &'a [FontFeature],
}

impl<'a, 'b, B: Brush> FontSelector<'a, 'b, B> {
    fn new(
        query: &'b mut Query<'a>,
        rcx: &'a ResolveContext,
        styles: &'a [ResolvedStyle<B>],
        style_index: u16,
        fb_script: fontique::Script,
        locale: Option<Language>,
        coverage: &'b Coverage,
    ) -> Self {
        let style = &styles[style_index as usize];
        let fonts_id = style.font_family.id();
        let fonts = rcx.stack(style.font_family).unwrap_or(&[]);
        let attrs = fontique::Attributes {
            width: style.font_width,
            weight: style.font_weight,
            style: style.font_style,
        };
        let variations = rcx.variations(style.font_variations).unwrap_or(&[]);
        let features = rcx.features(style.font_features).unwrap_or(&[]);
        query.set_families(fonts.iter().copied());

        query.set_fallbacks(fontique::FallbackKey::new(fb_script, locale.as_ref()));
        query.set_attributes(attrs);

        Self {
            query,
            fonts_id: Some(fonts_id),
            #[cfg(feature = "std")]
            region: installed::region(fb_script, locale),
            #[cfg(feature = "std")]
            system: None,
            coverage,
            rcx,
            styles,
            style_index,
            attrs,
            variations,
            features,
        }
    }

    // A run of printable, unstyled ASCII clusters with full primary
    // coverage cannot switch fonts midway. Retain the complete text for
    // HarfRust, including spaces, kerning pairs and possible ligatures.
    // Fall back at the first missing glyph rather than choosing a later
    // face for text whose first few glyphs belong to the primary face.
    fn primary_for_ascii(&mut self, text: &str, infos: &[(CharInfo, u16)]) -> Option<SelectedFont> {
        if text.len() < 2
            || text.len() != infos.len()
            || !text.bytes().all(|b| (32..=126).contains(&b))
            || infos.iter().any(|(info, style)| {
                *style != self.style_index
                    || info.is_emoji_or_pictograph()
                    || info.force_normalize()
                    || !info.contributes_to_shaping()
            })
        {
            return None;
        }
        let mut selected = None;
        let attrs = self.attrs;
        self.query.matches_with(|font| {
            let Some(map) = font.charmap() else {
                return fontique::QueryStatus::Continue;
            };
            let declared = self.coverage.lookup(font.blob.id());
            let mut known = 0_u128;
            for b in text.bytes() {
                let mask = 1_u128 << b;
                if known & mask == 0 {
                    if declared.is_some_and(|r| !permitted(r, char::from(b)))
                        || map.map(char::from(b)).unwrap_or_default() == 0
                    {
                        return fontique::QueryStatus::Stop;
                    }
                    known |= mask;
                }
            }
            selected = Some(SelectedFont {
                font: font.clone(),
                attrs,
            });
            fontique::QueryStatus::Stop
        });
        selected
    }

    fn select_font(
        &mut self,
        cluster: &mut CharCluster,
        analysis_data_sources: &AnalysisDataSources,
    ) -> Option<SelectedFont> {
        let style_index = cluster.style_index();
        let is_emoji = cluster.is_emoji;
        if style_index != self.style_index || is_emoji || self.fonts_id.is_none() {
            self.style_index = style_index;
            let style = &self.styles[style_index as usize];

            let fonts_id = style.font_family.id();
            let fonts = self.rcx.stack(style.font_family).unwrap_or(&[]);
            let fonts = fonts.iter().copied().map(QueryFamily::Id);
            if is_emoji {
                use core::iter::once;
                let emoji_family = QueryFamily::Generic(fontique::GenericFamily::Emoji);
                self.query.set_families(fonts.chain(once(emoji_family)));
                self.fonts_id = None;
            } else if self.fonts_id != Some(fonts_id) {
                self.query.set_families(fonts);
                self.fonts_id = Some(fonts_id);
            }

            let attrs = fontique::Attributes {
                width: style.font_width,
                weight: style.font_weight,
                style: style.font_style,
            };
            if self.attrs != attrs {
                self.query.set_attributes(attrs);
                self.attrs = attrs;
            }
            self.variations = self.rcx.variations(style.font_variations).unwrap_or(&[]);
            self.features = self.rcx.features(style.font_features).unwrap_or(&[]);
        }
        #[cfg(feature = "std")]
        let mut complete = false;
        let mut selected_font = None;
        self.query.matches_with(|font| {
            let Some(charmap) = font.charmap() else {
                return fontique::QueryStatus::Continue;
            };

            let declared = self.coverage.lookup(font.blob.id());
            if declared.is_some_and(|r| cluster.chars.first().is_some_and(|c| !permitted(r, c.ch)))
            {
                return fontique::QueryStatus::Continue;
            }
            let map_status = cluster.map(
                |ch| {
                    if declared.is_some_and(|r| !permitted(r, ch)) {
                        return 0;
                    }
                    charmap
                        .map(ch)
                        .map(|g| {
                            // HACK: in reality, we're only computing coverage, so
                            // we only care about whether the font  has a mapping
                            // for a particular glyph. Any non-zero value indicates
                            // the existence of a glyph so we can simplify this
                            // without a fallible conversion from u32 to u16.
                            (g != 0) as u16
                        })
                        .unwrap_or_default()
                },
                analysis_data_sources,
            );

            match map_status {
                Status::Complete => {
                    #[cfg(feature = "std")]
                    {
                        complete = true;
                    }
                    selected_font = Some(SelectedFont {
                        font: font.clone(),
                        attrs: self.attrs,
                    });
                    fontique::QueryStatus::Stop
                }
                Status::Keep => {
                    selected_font = Some(SelectedFont {
                        font: font.clone(),
                        attrs: self.attrs,
                    });
                    fontique::QueryStatus::Continue
                }
                Status::Discard => {
                    if selected_font.is_none() {
                        selected_font = Some(SelectedFont {
                            font: font.clone(),
                            attrs: self.attrs,
                        });
                    }
                    fontique::QueryStatus::Continue
                }
            }
        });
        // The author stack, including coverage restrictions, has first
        // choice. Ask the host only if no face covers this cluster.
        #[cfg(feature = "std")]
        if !complete {
            let Some(seed) = cluster.chars.first().map(|c| c.ch) else {
                return selected_font;
            };
            let mut partial = None;
            let mut accept = |font: &QueryFont| {
                let Some(cmap) = font.charmap() else {
                    return false;
                };
                match cluster.map(
                    |ch| cmap.map(ch).map_or(0, |g| u16::from(g != 0)),
                    analysis_data_sources,
                ) {
                    Status::Complete => true,
                    Status::Keep => {
                        partial = Some(font.clone());
                        false
                    }
                    Status::Discard => false,
                }
            };
            if let Some(previous) = self
                .system
                .as_ref()
                .filter(|p| p.attrs == self.attrs && accept(&p.font))
            {
                return Some(SelectedFont {
                    font: previous.font.clone(),
                    attrs: self.attrs,
                });
            }
            if let Some(font) = installed::lookup(seed, self.region, self.attrs, accept) {
                self.system = Some(alloc::boxed::Box::new(SelectedFont {
                    font: font.clone(),
                    attrs: self.attrs,
                }));
                return Some(SelectedFont {
                    font,
                    attrs: self.attrs,
                });
            }
            if let Some(font) = partial {
                return Some(SelectedFont {
                    font,
                    attrs: self.attrs,
                });
            }
        }
        selected_font
    }
}

struct SelectedFont {
    font: QueryFont,
    attrs: fontique::Attributes,
}

impl PartialEq for SelectedFont {
    fn eq(&self, other: &Self) -> bool {
        self.font.family == other.font.family
            && self.font.index == other.font.index
            && self.font.blob.id() == other.font.blob.id()
            && self.font.synthesis == other.font.synthesis
            // Adjacent spans can produce different slnt values even if
            // Fontique picked the same resource and synthesis hints.
            && self.attrs.style == other.attrs.style
    }
}
