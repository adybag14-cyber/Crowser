//! HTML presentational hints enter Stylo's author cascade at specificity zero.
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

pub(crate) fn declarations(dom: &Dom, id: NodeId) -> String {
    let mut out = String::new();
    if let Some(el) = dom.element(id).filter(|el| el.name.ns == ns!(svg)) {
        return svg_hints(el);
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
