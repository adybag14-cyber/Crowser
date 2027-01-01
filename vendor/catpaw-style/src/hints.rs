//! HTML, SVG and MathML presentational hints enter Stylo's author cascade at specificity zero.
//! Generate only supported property values. In particular, attribute strings
//! must never be spliced unparsed into a CSS declaration list.
use catpaw_dom::{Dom, NodeId, ns};
use std::fmt::Write;

// Pixel lengths parse a non-negative integer, including a leading plus
// or negative zero. Dimensions instead accept fractions and percentages.
fn pixel_length(s: &str) -> Option<String> {
    catpaw_dom::parse_integer(s)
        .filter(|&n| n >= 0)
        .map(|n| format!("{n}px"))
}

fn dimension(s: &str) -> Option<String> {
    let s = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0c']);
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = n;
    if s[n..].starts_with('.') {
        end += 1 + s[n + 1..].bytes().take_while(u8::is_ascii_digit).count();
    }
    let number = s[..end].parse::<f32>().ok()?;
    if !number.is_finite() {
        return None;
    }
    let unit = if s[end..].starts_with('%') { "%" } else { "px" };
    Some(format!("{number}{unit}"))
}

fn color(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{value}"));
    }
    let color = crate::supports::canvas_color(value)?;
    let srgb = color.to_color_space(style::color::ColorSpace::Srgb);
    let c = srgb.raw_components();
    let byte = |f: f32| (f.clamp(0., 1.) * 255.).round() as u8;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        byte(c[0]),
        byte(c[1]),
        byte(c[2])
    ))
}

fn svg_length(n: svgtypes::Length) -> String {
    use svgtypes::LengthUnit;
    let unit = match n.unit {
        LengthUnit::None | LengthUnit::Px => "px",
        LengthUnit::Percent => "%",
        LengthUnit::Em => "em",
        LengthUnit::Ex => "ex",
        LengthUnit::In => "in",
        LengthUnit::Cm => "cm",
        LengthUnit::Mm => "mm",
        LengthUnit::Pt => "pt",
        LengthUnit::Pc => "pc",
    };
    format!("{}{unit}", n.number)
}

// SVG transform attributes use bare degrees and user units, and allow
// rotations about an explicit point. Parse their grammar before passing
// the equivalent matrix through the normal CSS cascade.
fn svg_hints(el: &catpaw_dom::ElementData) -> String {
    use svgtypes::{LengthUnit, Transform, TransformOrigin};
    let mut css = String::new();
    // On an SVG viewport, geometry attributes participate in the CSS
    // cascade. Keep percentages unresolved until layout has a containing box.
    if &*el.name.local == "svg" {
        for property in ["width", "height"] {
            if let Some(size) = el
                .attr(property)
                .and_then(|v| v.trim().parse::<svgtypes::Length>().ok())
                && size.number.is_finite()
                && size.number >= 0.
            {
                let _ = write!(css, "{property}:{};", svg_length(size));
            }
        }
    }
    // These presentation attributes are inherited. Let Stylo handle the
    // keywords and cascade (including overrides of pointer-events="none").
    for key in ["pointer-events", "visibility", "display", "fill-rule"] {
        if let Some(value) = el
            .attr(key)
            .map(str::trim)
            .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-'))
        {
            let _ = write!(css, "{key}:{value};");
        }
    }
    // A bare SVG font size is a user-unit length. Do not splice an
    // unchecked family list or a length expression into the hint block.
    if let Some(size) = el
        .attr("font-size")
        .and_then(|v| v.trim().parse::<svgtypes::Length>().ok())
        && size.number.is_finite()
        && size.number >= 0.
    {
        let unit = match size.unit {
            LengthUnit::None | LengthUnit::Px => Some("px"),
            LengthUnit::Em => Some("em"),
            LengthUnit::Ex => Some("ex"),
            LengthUnit::Percent => Some("%"),
            _ => None,
        };
        if let Some(unit) = unit {
            let _ = write!(css, "font-size:{}{unit};", size.number);
        }
    }
    if let Some(family) = el.attr("font-family").map(str::trim).filter(|v| {
        !v.is_empty()
            && v.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | ','))
    }) {
        let _ = write!(css, "font-family:{family};");
    }
    // Only a parsed local fragment is allowed to enter the declaration.
    if let Some(name) = el
        .attr("clip-path")
        .map(str::trim)
        .and_then(|s| s.strip_prefix("url("))
        .and_then(|s| s.strip_suffix(')'))
        .map(str::trim)
        .map(|v| v.trim_matches(['\'', '"']))
        .and_then(|s| s.strip_prefix('#'))
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        })
    {
        let _ = write!(css, "clip-path:url(#{name});");
    }
    for key in ["fill", "stroke", "color"] {
        let Some(v) = el.attr(key).map(str::trim) else {
            continue;
        };
        // Normalize simple colors and local paint servers. Never treat
        // arbitrary attribute text as a declaration list.
        if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("currentcolor") {
            let _ = write!(css, "{key}:{v};");
        } else if let Some(local) = v
            .strip_prefix("url(#")
            .and_then(|s| s.strip_suffix(')'))
            .filter(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        {
            let _ = write!(css, "{key}:url(#{local});");
        } else if let Some(color) = crate::supports::canvas_color(v) {
            let srgb = color.to_color_space(style::color::ColorSpace::Srgb);
            let c = srgb.raw_components();
            let byte = |f: f32| (f.clamp(0., 1.) * 255.).round() as u8;
            let _ = write!(
                css,
                "{key}:rgba({},{},{},{});",
                byte(c[0]),
                byte(c[1]),
                byte(c[2]),
                c[3]
            );
        }
    }
    if let Some(raw) = el.attr("stroke-width").map(str::trim)
        && let Ok(w) = raw.parse::<svgtypes::Length>()
        && w.number.is_finite()
        && w.number >= 0.
    {
        if w.unit == LengthUnit::None {
            let _ = write!(css, "stroke-width:{}px;", w.number);
        } else {
            let _ = write!(css, "stroke-width:{raw};");
        }
    }
    if let Some(t) = el
        .attr("transform")
        .and_then(|v| v.trim().parse::<Transform>().ok())
    {
        let [a, b, c, d, e, f] = [t.a, t.b, t.c, t.d, t.e, t.f];
        if [a, b, c, d, e, f].iter().all(|x| x.is_finite()) {
            let _ = write!(css, "transform:matrix({a},{b},{c},{d},{e},{f});");
        }
    }
    if let Some(o) = el
        .attr("transform-origin")
        .and_then(|v| v.trim().parse::<TransformOrigin>().ok())
    {
        let _ = write!(
            css,
            "transform-origin:{} {} {};",
            svg_length(o.x_offset),
            svg_length(o.y_offset),
            svg_length(o.z_offset)
        );
    }
    css
}

#[derive(Clone, Copy)]
enum OperatorForm {
    Infix,
    Prefix,
    Postfix,
}

// MathML Core, Appendix B.1 (w3c/mathml-core@8f8d9fe0bb), tables/
// operator-dictionary-compact.html. Spacing is measured in
// eighteenth-em units. Categories with the same spacing share a branch.
fn operator_spacing(content: &str, form: OperatorForm) -> Option<(u8, u8)> {
    use OperatorForm::*;
    let mut chars = content.chars();
    let first = chars.next()? as u32;
    let code = match (first, chars.next(), chars.next()) {
        (0x1eef0 | 0x1eef1, None, _) if matches!(form, Postfix) => return Some((0, 0)),
        (0x0320..=0x03ff, None, _) => return None,
        (c, None | Some('\u{0338}' | '\u{20d2}'), None) => c,
        (_, Some(_), None) => {
            const PAIRS: [&str; 18] = [
                "!!", "!=", "&&", "**", "*=", "++", "+=", "--", "-=", "->", "//", "/=", ":=", "<=",
                "<>", "==", ">=", "||",
            ];
            0x0320 + PAIRS.iter().position(|&s| s == content)? as u32
        }
        _ => return None,
    };
    // Sorted, inclusive ranges and their left/right spacing. Keep
    // them as data so the compiler doesn't emit a large decision tree.
    type Range = (u16, u16, u8, u8);
    #[rustfmt::skip]
    const INFIX: &[Range] = &[
        (0x0025, 0x0025, 3, 3), (0x002a, 0x002a, 3, 3), (0x002b, 0x002b, 4, 4),
        (0x002c, 0x002c, 0, 3), (0x002d, 0x002d, 4, 4), (0x002e, 0x002e, 3, 3),
        (0x002f, 0x002f, 4, 4), (0x003a, 0x003b, 0, 3), (0x003f, 0x0040, 3, 3),
        (0x005c, 0x005c, 0, 0), (0x005e, 0x005e, 3, 3), (0x005f, 0x005f, 0, 0),
        (0x007c, 0x007c, 5, 5), (0x00b1, 0x00b1, 4, 4), (0x00b7, 0x00b7, 3, 3),
        (0x00d7, 0x00d7, 3, 3), (0x00f7, 0x00f7, 4, 4), (0x0322, 0x0322, 4, 4),
        (0x0323, 0x0323, 3, 3), (0x032e, 0x032e, 3, 3), (0x2022, 0x2022, 3, 3),
        (0x2043, 0x2043, 3, 3), (0x2044, 0x2044, 4, 4), (0x2061, 0x2064, 0, 0),
        (0x2190, 0x2195, 5, 5), (0x219a, 0x21ae, 5, 5), (0x21b0, 0x21b5, 5, 5),
        (0x21b9, 0x21b9, 5, 5), (0x21bc, 0x21d5, 5, 5), (0x21da, 0x21f0, 5, 5),
        (0x21f3, 0x21ff, 5, 5), (0x2206, 0x2206, 0, 0), (0x2212, 0x2216, 4, 4),
        (0x2217, 0x2219, 3, 3), (0x2227, 0x222a, 4, 4), (0x2236, 0x2236, 4, 4),
        (0x2238, 0x2238, 4, 4), (0x223c, 0x223c, 5, 5), (0x2240, 0x2240, 3, 3),
        (0x228c, 0x228e, 4, 4), (0x2293, 0x2296, 4, 4), (0x2297, 0x2297, 3, 3),
        (0x2298, 0x2298, 4, 4), (0x2299, 0x229b, 3, 3), (0x229d, 0x229f, 4, 4),
        (0x22a0, 0x22a1, 3, 3), (0x22ba, 0x22ba, 3, 3), (0x22bb, 0x22bd, 4, 4),
        (0x22c4, 0x22c7, 3, 3), (0x22c9, 0x22cc, 3, 3), (0x22ce, 0x22cf, 4, 4),
        (0x22d2, 0x22d3, 4, 4), (0x2305, 0x2306, 3, 3), (0x2794, 0x2794, 5, 5),
        (0x2795, 0x2797, 4, 4), (0x2799, 0x2799, 5, 5), (0x279b, 0x27a1, 5, 5),
        (0x27a5, 0x27a6, 5, 5), (0x27a8, 0x27af, 5, 5), (0x27b1, 0x27b1, 5, 5),
        (0x27b3, 0x27b3, 5, 5), (0x27b5, 0x27b5, 5, 5), (0x27b8, 0x27b8, 5, 5),
        (0x27ba, 0x27be, 5, 5), (0x27cb, 0x27cb, 3, 3), (0x27cd, 0x27cd, 3, 3),
        (0x27f0, 0x27f1, 5, 5), (0x27f4, 0x27ff, 5, 5), (0x2900, 0x2920, 5, 5),
        (0x2934, 0x2937, 5, 5), (0x2942, 0x2975, 5, 5), (0x297c, 0x297f, 5, 5),
        (0x29b8, 0x29b8, 4, 4), (0x29bc, 0x29bc, 4, 4), (0x29c4, 0x29c5, 4, 4),
        (0x29c6, 0x29c8, 3, 3), (0x29d4, 0x29d7, 3, 3), (0x29e2, 0x29e2, 3, 3),
        (0x29f5, 0x29fb, 4, 4), (0x2a1d, 0x2a1e, 3, 3), (0x2a1f, 0x2a2e, 4, 4),
        (0x2a2f, 0x2a37, 3, 3), (0x2a38, 0x2a3a, 4, 4), (0x2a3b, 0x2a3d, 3, 3),
        (0x2a3e, 0x2a3e, 4, 4), (0x2a3f, 0x2a3f, 3, 3), (0x2a40, 0x2a4f, 4, 4),
        (0x2a50, 0x2a50, 3, 3), (0x2a51, 0x2a63, 4, 4), (0x2a64, 0x2a65, 3, 3),
        (0x2adb, 0x2adb, 4, 4), (0x2adc, 0x2add, 3, 3), (0x2af6, 0x2af6, 4, 4),
        (0x2afb, 0x2afb, 4, 4), (0x2afd, 0x2afd, 4, 4), (0x2afe, 0x2afe, 3, 3),
        (0x2b04, 0x2b07, 5, 5), (0x2b0c, 0x2b11, 5, 5), (0x2b30, 0x2b3e, 5, 5),
        (0x2b40, 0x2b4c, 5, 5), (0x2b60, 0x2b65, 5, 5), (0x2b6a, 0x2b6d, 5, 5),
        (0x2b70, 0x2b73, 5, 5), (0x2b7a, 0x2b7d, 5, 5), (0x2b80, 0x2b87, 5, 5),
        (0x2b95, 0x2b95, 5, 5), (0x2ba0, 0x2baf, 5, 5), (0x2bb8, 0x2bb8, 5, 5),
    ];
    #[rustfmt::skip]
    const PREFIX: &[Range] = &[
        (0x0021, 0x0021, 0, 0), (0x0028, 0x0028, 0, 0), (0x002b, 0x002b, 0, 0),
        (0x002d, 0x002d, 0, 0), (0x005b, 0x005b, 0, 0), (0x007b, 0x007c, 0, 0),
        (0x00ac, 0x00ac, 0, 0), (0x00b1, 0x00b1, 0, 0), (0x0331, 0x0331, 0, 0),
        (0x2016, 0x2016, 0, 0), (0x2018, 0x2018, 0, 0), (0x201c, 0x201c, 0, 0),
        (0x2145, 0x2146, 3, 0), (0x2200, 0x2201, 0, 0), (0x2202, 0x2202, 3, 0),
        (0x2203, 0x2204, 0, 0), (0x2207, 0x2207, 0, 0), (0x220f, 0x2211, 3, 3),
        (0x2212, 0x2213, 0, 0), (0x221a, 0x221c, 3, 0), (0x221f, 0x2222, 0, 0),
        (0x222b, 0x2233, 3, 3), (0x2234, 0x2235, 0, 0), (0x223c, 0x223c, 0, 0),
        (0x22be, 0x22bf, 0, 0), (0x22c0, 0x22c3, 3, 3), (0x2308, 0x2308, 0, 0),
        (0x230a, 0x230a, 0, 0), (0x2310, 0x2310, 0, 0), (0x2319, 0x2319, 0, 0),
        (0x2329, 0x2329, 0, 0), (0x2772, 0x2772, 0, 0), (0x2795, 0x2796, 0, 0),
        (0x27c0, 0x27c0, 0, 0), (0x27e6, 0x27e6, 0, 0), (0x27e8, 0x27e8, 0, 0),
        (0x27ea, 0x27ea, 0, 0), (0x27ec, 0x27ec, 0, 0), (0x27ee, 0x27ee, 0, 0),
        (0x2980, 0x2980, 0, 0), (0x2983, 0x2983, 0, 0), (0x2985, 0x2985, 0, 0),
        (0x2987, 0x2987, 0, 0), (0x2989, 0x2989, 0, 0), (0x298b, 0x298b, 0, 0),
        (0x298d, 0x298d, 0, 0), (0x298f, 0x298f, 0, 0), (0x2991, 0x2991, 0, 0),
        (0x2993, 0x2993, 0, 0), (0x2995, 0x2995, 0, 0), (0x2997, 0x2997, 0, 0),
        (0x2999, 0x2999, 0, 0), (0x299b, 0x29af, 0, 0), (0x29d8, 0x29d8, 0, 0),
        (0x29da, 0x29da, 0, 0), (0x29fc, 0x29fc, 0, 0), (0x2a00, 0x2a1e, 3, 3),
        (0x2aec, 0x2aed, 0, 0), (0x2afc, 0x2afc, 3, 3), (0x2aff, 0x2aff, 3, 3),
    ];
    #[rustfmt::skip]
    const POSTFIX: &[Range] = &[
        (0x0021, 0x0022, 0, 0), (0x0025, 0x0027, 0, 0), (0x0029, 0x0029, 0, 0),
        (0x005d, 0x0060, 0, 0), (0x007c, 0x007e, 0, 0), (0x00a8, 0x00a8, 0, 0),
        (0x00af, 0x00b0, 0, 0), (0x00b2, 0x00b4, 0, 0), (0x00b8, 0x00b9, 0, 0),
        (0x02c6, 0x02c7, 0, 0), (0x02c9, 0x02cb, 0, 0), (0x02cd, 0x02cd, 0, 0),
        (0x02d8, 0x02da, 0, 0), (0x02dc, 0x02dd, 0, 0), (0x02f7, 0x02f7, 0, 0),
        (0x0302, 0x0302, 0, 0), (0x0311, 0x0311, 0, 0), (0x0320, 0x0320, 0, 0),
        (0x0325, 0x0325, 0, 0), (0x0327, 0x0327, 0, 0), (0x0331, 0x0331, 0, 0),
        (0x2016, 0x2016, 0, 0), (0x2019, 0x201b, 0, 0), (0x201d, 0x201f, 0, 0),
        (0x2032, 0x2037, 0, 0), (0x203e, 0x203e, 0, 0), (0x2057, 0x2057, 0, 0),
        (0x20db, 0x20dc, 0, 0), (0x2309, 0x2309, 0, 0), (0x230b, 0x230b, 0, 0),
        (0x2322, 0x2323, 0, 0), (0x232a, 0x232a, 0, 0), (0x23b4, 0x23b5, 0, 0),
        (0x23cd, 0x23cd, 0, 0), (0x23dc, 0x23e1, 0, 0), (0x2773, 0x2773, 0, 0),
        (0x27e7, 0x27e7, 0, 0), (0x27e9, 0x27e9, 0, 0), (0x27eb, 0x27eb, 0, 0),
        (0x27ed, 0x27ed, 0, 0), (0x27ef, 0x27ef, 0, 0), (0x2980, 0x2980, 0, 0),
        (0x2984, 0x2984, 0, 0), (0x2986, 0x2986, 0, 0), (0x2988, 0x2988, 0, 0),
        (0x298a, 0x298a, 0, 0), (0x298c, 0x298c, 0, 0), (0x298e, 0x298e, 0, 0),
        (0x2990, 0x2990, 0, 0), (0x2992, 0x2992, 0, 0), (0x2994, 0x2994, 0, 0),
        (0x2996, 0x2996, 0, 0), (0x2998, 0x2999, 0, 0), (0x29d9, 0x29d9, 0, 0),
        (0x29db, 0x29db, 0, 0), (0x29fd, 0x29fd, 0, 0),
    ];
    let table = match form {
        Infix => INFIX,
        Prefix => PREFIX,
        Postfix => POSTFIX,
    };
    let code = u16::try_from(code).ok()?;
    let index = table.partition_point(|&(_, end, _, _)| end < code);
    let &(start, _, left, right) = table.get(index)?;
    (code >= start).then_some((left, right))
}

// A script or a fraction is an embellished operator when its base is
// an operator. Apply spacing to the outer box, never between the base
// and its script. Walk iteratively so nested scripts need no recursion.
fn operator_base(dom: &Dom, mut id: NodeId) -> Option<NodeId> {
    loop {
        let el = dom.element(id).filter(|e| e.name.ns == ns!(mathml))?;
        match &*el.name.local {
            "mo" => return Some(id),
            "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover" | "mmultiscripts"
            | "mfrac" => id = dom.child_elements(id).next()?,
            _ => return None,
        }
    }
}

fn operator_hints(dom: &Dom, id: NodeId, core: NodeId, css: &mut String) {
    use OperatorForm::*;
    let Some(parent) = dom.parent_element(id) else {
        return;
    };
    let Some(container) = dom.element(parent).filter(|p| p.name.ns == ns!(mathml)) else {
        return;
    };
    if !matches!(
        &*container.name.local,
        "math" | "mrow" | "mstyle" | "merror" | "mphantom" | "mpadded" | "msqrt" | "mtd"
    ) {
        return;
    }
    let Some(el) = dom.element(core) else { return };
    let form = match el.attr("form") {
        Some(s) if s.eq_ignore_ascii_case("infix") => Some(Infix),
        Some(s) if s.eq_ignore_ascii_case("prefix") => Some(Prefix),
        Some(s) if s.eq_ignore_ascii_case("postfix") => Some(Postfix),
        _ => None,
    };
    let content = dom.text_content(core);
    let lookup = |f| operator_spacing(content.trim(), f);
    let spaces = if let Some(form) = form {
        lookup(form)
    } else {
        let significant = |n| {
            dom.element(n)
                .is_some_and(|e| !matches!(&*e.name.local, "mspace" | "mtext"))
        };
        let before =
            std::iter::successors(dom.prev_sibling(id), |&n| dom.prev_sibling(n)).any(significant);
        let after =
            std::iter::successors(dom.next_sibling(id), |&n| dom.next_sibling(n)).any(significant);
        let inferred = match (before, after) {
            (false, true) => Prefix,
            (true, false) => Postfix,
            _ => Infix,
        };
        lookup(inferred)
            .or_else(|| lookup(Infix))
            .or_else(|| lookup(Postfix))
            .or_else(|| lookup(Prefix))
    }
    .unwrap_or((5, 5));
    for (key, side, units) in [("lspace", "start", spaces.0), ("rspace", "end", spaces.1)] {
        let value = el.attr(key);
        let width = value
            .and_then(crate::supports::specified_value::<style::values::specified::Length>)
            .unwrap_or_else(|| {
                // Percentages are relative to dictionary spacing, not to
                // the containing block.
                let scale = value
                    .and_then(|s| {
                        let mut input = cssparser::Parser::new(s);
                        let fraction = input.expect_percentage().ok()?;
                        input.expect_exhausted().ok()?;
                        fraction.is_finite().then_some(fraction)
                    })
                    .unwrap_or(1.0);
                format!("{}em", scale * (f32::from(units) / 18.))
            });
        let _ = write!(css, "margin-inline-{side}:{width};");
    }
}

// MathML Core sections 2.1.3–2.1.6 and 3.2.5. Keep CSS values specified
// here: em units, currentColor and color-scheme depend on the cascade.
fn math_hints(dom: &Dom, id: NodeId, el: &catpaw_dom::ElementData) -> String {
    use crate::supports::specified_value;
    use style::values::specified::{Color, Length, LengthPercentage};

    let mut css = String::new();
    let tag = &*el.name.local;
    let attr = |key: &str| el.attr(key);
    if let Some(dir) = attr("dir") {
        if dir.eq_ignore_ascii_case("rtl") {
            css.push_str("direction:rtl;");
        } else if dir.eq_ignore_ascii_case("ltr") {
            css.push_str("direction:ltr;");
        }
    }
    for (name, property) in [
        ("mathcolor", "color"),
        ("mathbackground", "background-color"),
    ] {
        if let Some(value) = attr(name).and_then(specified_value::<Color>) {
            let _ = write!(css, "{property}:{value};");
        }
    }
    if let Some(size) = attr("mathsize").and_then(specified_value::<LengthPercentage>) {
        let _ = write!(css, "font-size:{size};");
    }
    if let Some(value) = attr("displaystyle") {
        if value.eq_ignore_ascii_case("true") {
            css.push_str("math-style:normal;");
        } else if value.eq_ignore_ascii_case("false") {
            css.push_str("math-style:compact;");
        }
    }
    if let Some(level) = attr("scriptlevel") {
        let digits = level.strip_prefix(['+', '-']).unwrap_or(level);
        if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
            if digits.len() == level.len() {
                let _ = write!(css, "math-depth:{level};");
            } else {
                let _ = write!(css, "math-depth:add({level});");
            }
        }
    }
    if tag == "mi" && attr("mathvariant").is_some_and(|s| s.eq_ignore_ascii_case("normal")) {
        css.push_str("text-transform:none;");
    }

    // Percentage space dimensions have no reference length. Parse the
    // two vertical metrics separately before combining unlike units.
    let length = |key| attr(key).and_then(specified_value::<Length>);
    if let Some(core) = operator_base(dom, id) {
        operator_hints(dom, id, core, &mut css);
    }
    if tag == "mspace" {
        if let Some(width) = length("width") {
            let _ = write!(css, "width:{width};");
        }
        let height = length("height");
        let depth = length("depth");
        match (&height, &depth) {
            (Some(h), Some(d)) => {
                let _ = write!(css, "height:calc({h} + {d});");
            }
            (Some(h), None) | (None, Some(h)) => {
                let _ = write!(css, "height:{h};");
            }
            _ => {}
        }
        if let Some(depth) = depth {
            let _ = write!(css, "vertical-align:calc(0px - {depth});");
        }
    }
    css
}

pub(crate) fn declarations(dom: &Dom, id: NodeId) -> String {
    let mut out = String::new();
    if let Some(el) = dom.element(id).filter(|el| el.name.ns == ns!(svg)) {
        return svg_hints(el);
    }
    if let Some(el) = dom.element(id).filter(|el| el.name.ns == ns!(mathml)) {
        return math_hints(dom, id, el);
    }
    let Some(el) = dom.element(id).filter(|el| el.is_html()) else {
        return out;
    };
    let tag = &*el.name.local;
    let attr = |name: &str| el.attr(name);
    let table_part = matches!(
        tag,
        "table" | "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "col" | "colgroup"
    );
    let replaced = matches!(
        tag,
        "img" | "video" | "iframe" | "object" | "embed" | "input"
    );
    // A canvas's attributes size its bitmap, not its CSS box. Both
    // dimensions together supply an overridable preferred ratio. Images
    // also map the lengths, but percentages cannot specify a ratio.
    if tag == "canvas" {
        if let (Some(w), Some(h)) = (
            attr("width").and_then(catpaw_dom::canvas_dimension),
            attr("height").and_then(catpaw_dom::canvas_dimension),
        ) {
            let _ = write!(out, "aspect-ratio:auto {w} / {h};");
        }
    } else if (matches!(tag, "img" | "video")
        || (tag == "input" && attr("type").is_some_and(|s| s.eq_ignore_ascii_case("image"))))
        && let Some(w) = attr("width").and_then(dimension)
        && let Some(h) = attr("height").and_then(dimension)
        && let (Some(w), Some(h)) = (w.strip_suffix("px"), h.strip_suffix("px"))
    {
        let _ = write!(out, "aspect-ratio:auto {w} / {h};");
    }
    let image_input =
        tag == "input" && attr("type").is_some_and(|t| t.eq_ignore_ascii_case("image"));
    let dimensions: &[&str] = match tag {
        "hr" | "col" | "colgroup" => &["width"],
        "tr" | "thead" | "tbody" | "tfoot" => &["height"],
        "img" | "video" | "iframe" | "object" | "embed" | "marquee" | "td" | "th" | "table" => {
            &["width", "height"]
        }
        _ if image_input => &["width", "height"],
        _ => &[],
    };
    for &property in dimensions {
        if let Some(value) = attr(property).and_then(dimension) {
            let ignore_zero = matches!(tag, "td" | "th") || (tag == "table" && property == "width");
            if ignore_zero && matches!(value.as_str(), "0px" | "0%") {
                continue;
            }
            let _ = write!(out, "{property}:{value};");
        }
    }
    if (matches!(tag, "img" | "object") || image_input)
        && let Some(border) = attr("border")
            .and_then(catpaw_dom::parse_integer)
            .filter(|&n| n > 0)
    {
        let _ = write!(out, "border-width:{border}px;border-style:solid;");
    }
    if tag == "iframe"
        && attr("frameborder").is_some_and(|s| catpaw_dom::parse_integer(s).unwrap_or(0) == 0)
    {
        out.push_str("border-width:0;");
    }
    if matches!(tag, "ol" | "li" | "ul")
        && let Some(kind) = attr("type")
    {
        let marker = match kind {
            "1" if tag != "ul" => Some("decimal"),
            "A" if tag != "ul" => Some("upper-alpha"),
            "a" if tag != "ul" => Some("lower-alpha"),
            "I" if tag != "ul" => Some("upper-roman"),
            "i" if tag != "ul" => Some("lower-roman"),
            _ if tag != "ol" => ["disc", "circle", "square", "none"]
                .into_iter()
                .find(|v| v.eq_ignore_ascii_case(kind)),
            _ => None,
        };
        if let Some(marker) = marker {
            let _ = write!(out, "list-style-type:{marker};");
        }
    }
    if tag == "li"
        && dom.quirks_mode() == catpaw_dom::QuirksMode::Quirks
        && !dom.ancestors(id).any(|n| {
            dom.element(n).is_some_and(|e| {
                e.is_html() && matches!(&*e.name.local, "ol" | "ul" | "menu" | "dir")
            })
        })
    {
        out.push_str("list-style-position:inside;");
    }
    if tag == "li"
        && let Some(n) = attr("value").and_then(catpaw_dom::parse_integer)
    {
        let _ = write!(out, "counter-set:list-item {n};");
    }
    if tag == "ol" {
        let start = attr("start").and_then(catpaw_dom::parse_integer);
        match (attr("reversed").is_some(), start) {
            (true, Some(n)) => {
                let _ = write!(
                    out,
                    "counter-reset:reversed(list-item) {};",
                    n.saturating_add(1)
                );
            }
            (true, None) => out.push_str("counter-reset:reversed(list-item);"),
            (false, Some(n)) => {
                let _ = write!(out, "counter-reset:list-item {};", n.saturating_sub(1));
            }
            (false, None) => {}
        }
    }
    if (table_part || tag == "body")
        && let Some(value) = attr("bgcolor").and_then(color)
    {
        let _ = write!(out, "background-color:{value};");
    }
    if matches!(tag, "font" | "hr" | "body")
        && let Some(value) = attr(if tag == "body" { "text" } else { "color" }).and_then(color)
    {
        let _ = write!(out, "color:{value};");
        if tag == "hr" {
            let _ = write!(out, "border-color:{value};background-color:{value};");
        }
    }
    if tag == "font" {
        if let Some(face) = attr("face") {
            // Accept plain family lists and exclude functions and CSS delimiters.
            if !face.trim().is_empty()
                && face
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, ' ' | ',' | '-' | '_'))
            {
                let _ = write!(out, "font-family:{face};");
            }
        }
        if let Some(size) = attr("size").map(str::trim)
            && let Ok(mut n) = size.parse::<i32>()
        {
            if size.starts_with(['+', '-']) {
                n = n.saturating_add(3);
            }
            let s = [
                "x-small",
                "small",
                "medium",
                "large",
                "x-large",
                "xx-large",
                "xxx-large",
            ][n.clamp(1, 7) as usize - 1];
            let _ = write!(out, "font-size:{s};");
        }
    }
    if let Some(value) = attr("align") {
        let value = value.to_ascii_lowercase();
        if tag == "legend" && matches!(value.as_str(), "left" | "center" | "right") {
            let _ = write!(out, "justify-self:{value};");
        }
        let value = if value == "middle" { "center" } else { &value };
        if tag == "table" || tag == "hr" || replaced {
            match value {
                "left" | "right" if tag != "hr" => {
                    let _ = write!(out, "float:{value};");
                }
                "center" if matches!(tag, "table" | "hr") => out.push_str("margin-inline:auto;"),
                "right" if tag == "hr" => {
                    out.push_str("margin-inline-start:auto;margin-inline-end:0;")
                }
                "left" if tag == "hr" => {
                    out.push_str("margin-inline-end:auto;margin-inline-start:0;")
                }
                "top" | "bottom" | "baseline" if replaced => {
                    let _ = write!(out, "vertical-align:{value};");
                }
                "center" if replaced => out.push_str("vertical-align:middle;"),
                _ => {}
            }
        } else if (table_part
            || matches!(
                tag,
                "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "caption"
            ))
            && matches!(value, "left" | "right" | "center" | "justify")
        {
            let _ = write!(out, "text-align:{value};");
        }
    }
    if table_part {
        if let Some(align) = attr("valign").map(str::to_ascii_lowercase)
            && matches!(align.as_str(), "top" | "bottom" | "middle" | "baseline")
        {
            let _ = write!(out, "vertical-align:{align};");
        }
        if tag == "table" {
            if let Some(spacing) = attr("cellspacing").and_then(pixel_length) {
                let _ = write!(out, "border-spacing:{spacing};");
            }
            if let Some(value) = attr("border") {
                let width = pixel_length(value).unwrap_or_else(|| "1px".into());
                let _ = write!(out, "border-width:{width};border-style:outset;");
            }
        }
        if matches!(tag, "td" | "th") {
            if attr("nowrap").is_some() {
                out.push_str("white-space:nowrap;");
            }
            if let Some(table) = dom
                .ancestors(id)
                .find(|&el| dom.is_html_element(el, "table"))
            {
                if let Some(padding) = dom.attr(table, "cellpadding").and_then(pixel_length) {
                    let _ = write!(out, "padding:{padding};");
                }
                if let Some(border) = dom.attr(table, "border")
                    && pixel_length(border).as_deref() != Some("0px")
                {
                    out.push_str("border:1px inset;");
                }
            }
        }
    }
    if tag == "body" || matches!(tag, "img" | "object" | "embed" | "marquee") || image_input {
        // These are physical margins, even in a vertical writing mode.
        let (horizontal, vertical) = if tag == "body" {
            (
                attr("marginwidth")
                    .or_else(|| attr("leftmargin"))
                    .and_then(pixel_length),
                attr("marginheight")
                    .or_else(|| attr("topmargin"))
                    .and_then(pixel_length),
            )
        } else {
            (
                attr("hspace").and_then(dimension),
                attr("vspace").and_then(dimension),
            )
        };
        if let Some(value) = horizontal {
            let _ = write!(out, "margin-left:{value};margin-right:{value};");
        }
        if let Some(value) = vertical {
            let _ = write!(out, "margin-top:{value};margin-bottom:{value};");
        }
    }
    if tag == "br"
        && let Some(dir) = attr("clear").map(str::to_ascii_lowercase)
    {
        match dir.as_str() {
            "left" | "right" => {
                let _ = write!(out, "clear:{dir};");
            }
            "all" | "both" | "" => out.push_str("clear:both;"),
            _ => {}
        }
    }
    if tag == "pre" && attr("wrap").is_some() {
        out.push_str("white-space:pre-wrap;");
        if matches!(
            dom.document_data().content_type.as_deref(),
            Some("text/plain" | "text/markdown" | "application/json" | "text/csv")
        ) {
            out.push_str("overflow-wrap:anywhere;");
        }
    }
    out
}
