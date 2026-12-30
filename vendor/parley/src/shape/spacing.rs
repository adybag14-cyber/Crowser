// CSS Text 4, §8.6. Use only glyphs the selected font supplies.
// Keep each half-width run together so shaping plans do not depend on
// the number and positions of punctuation pairs in each paragraph.
use crate::{
    Brush, PunctuationPlacement as Placement, TextSpacingTrim as Trim, resolve::ResolvedStyle,
};
use icu_properties::{
    CodePointMapData,
    props::{EastAsianWidth, GeneralCategory as Category},
};

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Open,
    Close,
    Middle,
    IdeographicSpace,
    NarrowOpen,
    NarrowClose,
    Other,
}

fn classify(c: char, place: Placement) -> Kind {
    use Kind::*;
    match c {
        '\u{2018}' | '\u{201c}' => Open,
        '\u{2019}' | '\u{201d}' => Close,
        '\u{00b7}' | '\u{2027}' | '\u{30fb}' => Middle,
        '\u{3000}' => IdeographicSpace,
        '\u{ff1a}' | '\u{ff1b}' => {
            if place == Placement::Edge {
                Close
            } else {
                Middle
            }
        }
        '\u{3001}' | '\u{3002}' | '\u{ff0c}' | '\u{ff0e}' => {
            if place == Placement::Centered {
                Middle
            } else {
                Close
            }
        }
        _ => {
            let opening = match CodePointMapData::<Category>::new().get(c) {
                Category::OpenPunctuation => true,
                Category::ClosePunctuation => false,
                _ => return Other,
            };
            let wide = ('\u{3000}'..='\u{303f}').contains(&c)
                || CodePointMapData::<EastAsianWidth>::new().get(c) == EastAsianWidth::Fullwidth;
            match (wide, opening) {
                (true, true) => Open,
                (true, false) => Close,
                (false, true) => NarrowOpen,
                (false, false) => NarrowClose,
            }
        }
    }
}

/// Take immediate neighbors across changes of style or fallback face.
/// Inline boxes interrupt a pair. A second shaping pass can also
/// provide the start positions of the wrapped lines.
#[inline]
pub(super) fn half_width<B: Brush>(
    text: &str,
    byte: usize,
    index: usize,
    ch: char,
    infos: &[(super::CharInfo, u16)],
    styles: &[ResolvedStyle<B>],
    boxes: &[crate::inline_box::InlineBox],
    breaks: &[usize],
) -> bool {
    use Kind::*;
    // Avoid reading language or Unicode properties for Latin text.
    if !matches!(ch,'\u{2018}'|'\u{2019}'|'\u{201c}'|'\u{201d}'|'\u{2027}'|'\u{00b7}'|'\u{3000}'..='\u{303f}'|'\u{30fb}'|'\u{ff01}'..='\u{ff60}'|'\u{ffe0}'..='\u{ffe6}')
    {
        return false;
    }
    let style_at = |i: usize| &styles[infos[i].1 as usize];
    let style = style_at(index);
    let trim = style.text_spacing_trim;
    if trim == Trim::SpaceAll {
        return false;
    }
    let kind = classify(ch, style.punctuation_placement);
    if trim == Trim::TrimAll {
        return matches!(kind, Open | Close | Middle);
    }
    let boundary =
        |pos: usize| !boxes.is_empty() && boxes.binary_search_by_key(&pos, |b| b.index).is_ok();
    match kind {
        Open => {
            let before = text[..byte].chars().next_back();
            if before.is_none() || matches!(before, Some('\n' | '\r' | '\u{2028}' | '\u{2029}')) {
                return matches!(trim, Trim::TrimStart | Trim::TrimBoth);
            }
            if breaks.binary_search(&byte).is_ok() {
                return matches!(trim, Trim::SpaceFirst | Trim::TrimStart | Trim::TrimBoth);
            }
            if boundary(byte) {
                return false;
            }
            let prev = style_at(index - 1);
            match classify(before.unwrap(), prev.punctuation_placement) {
                Open | NarrowOpen | Middle | IdeographicSpace => true,
                Close => prev.font_size >= style.font_size,
                _ => false,
            }
        }
        Close => {
            let end = byte + ch.len_utf8();
            let after = text[end..].chars().next();
            if after.is_none() || matches!(after, Some('\n' | '\r' | '\u{2028}' | '\u{2029}')) {
                return trim == Trim::TrimBoth;
            }
            if breaks.binary_search(&end).is_ok() {
                return trim == Trim::TrimBoth;
            }
            if index + 1 >= infos.len() || boundary(end) {
                return false;
            }
            let next = style_at(index + 1);
            match classify(after.unwrap(), next.punctuation_placement) {
                Close | NarrowClose | Middle | IdeographicSpace => true,
                Open => next.font_size > style.font_size,
                _ => false,
            }
        }
        _ => false,
    }
}
