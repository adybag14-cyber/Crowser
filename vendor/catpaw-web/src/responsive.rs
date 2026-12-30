//! HTML responsive image candidate selection. Resolve a source once per
//! element and use the same URL and density in DOM layout and capture.
use catpaw_dom::{Dom, NodeId};
use catpaw_style::{MediaQueryList, StyleOptions};

#[derive(Clone, Copy)]
struct Candidate<'a> {
    url: &'a str,
    width: Option<u32>,
    density: f32,
}

fn candidate<'a>(url: &'a str, descriptors: &str) -> Option<Candidate<'a>> {
    let mut width = None;
    let mut height = None;
    let mut density = None;
    for part in descriptors.split_ascii_whitespace() {
        let (number, kind) = part.split_at(part.len() - part.chars().next_back()?.len_utf8());
        let integer = || {
            if number.as_bytes().iter().all(u8::is_ascii_digit) {
                number.parse::<u32>().ok().filter(|x| *x > 0)
            } else {
                None
            }
        };
        match kind {
            "w" if width.is_none() && density.is_none() => width = Some(integer()?),
            "h" if height.is_none() && density.is_none() => height = Some(integer()?),
            "x" if width.is_none() && height.is_none() && density.is_none() => {
                if number.starts_with('+')
                    || number.ends_with('.')
                    || number.contains(".e")
                    || number.contains(".E")
                {
                    return None;
                }
                density = Some(
                    number
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v >= 0.)?,
                );
            }
            _ => return None,
        }
    }
    if url.is_empty() || (height.is_some() && width.is_none()) {
        return None;
    }
    Some(Candidate {
        url,
        width,
        density: density.unwrap_or(1.),
    })
}

/// Commas in a data URL are part of the URL token. A comma at its end
/// or outside parentheses in the descriptor list separates candidates.
fn parse(mut input: &str) -> Vec<Candidate<'_>> {
    let space = |c: char| c.is_ascii_whitespace();
    let mut result = Vec::new();
    loop {
        input = input.trim_start_matches(|c: char| c == ',' || space(c));
        if input.is_empty() {
            break;
        }
        let token = input.find(space).unwrap_or(input.len());
        let url = &input[..token];
        input = &input[token..];
        let (url, descriptors) = if url.ends_with(',') {
            (url.trim_end_matches(','), "")
        } else {
            let mut paren = false;
            let end = input
                .find(|c| {
                    if c == '(' {
                        paren = true
                    }
                    if c == ')' {
                        paren = false
                    }
                    c == ',' && !paren
                })
                .unwrap_or(input.len());
            let d = &input[..end];
            input = &input[end..];
            (url, d)
        };
        if let Some(c) = candidate(url, descriptors) {
            result.push(c);
        }
    }
    result
}

fn can_decode(mime: &str) -> bool {
    let kind = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    matches!(
        kind.as_str(),
        "" | "image/png"
            | "image/jpeg"
            | "image/jxl"
            | "image/apng"
            | "image/gif"
            | "image/webp"
            | "image/svg+xml"
            | "image/bmp"
            | "image/x-icon"
            | "image/vnd.microsoft.icon"
    )
}

fn select<'a>(
    dom: &'a Dom,
    node: NodeId,
    default: Option<&'a str>,
    options: &StyleOptions,
) -> Option<(&'a str, f32)> {
    let mut candidates = parse(dom.attr(node, "srcset").unwrap_or_default());
    let has_width = candidates.iter().any(|c| c.width.is_some());
    if !has_width && !candidates.iter().any(|c| c.density == 1.) {
        if let Some(src) = default.map(str::trim).filter(|s| !s.is_empty()) {
            candidates.push(Candidate {
                url: src,
                width: None,
                density: 1.,
            });
        }
    }
    if has_width {
        let size = dom
            .attr(node, "sizes")
            .map(|v| catpaw_style::image_source_size(v, options))
            .unwrap_or(options.viewport_width);
        for c in &mut candidates {
            if let Some(width) = c.width {
                c.density = width as f32 / size;
            }
        }
    }
    let dpr = options.device_pixel_ratio.max(0.01);
    candidates
        .into_iter()
        .reduce(|a, b| {
            if (a.density < dpr && b.density > a.density)
                || (b.density >= dpr && b.density < a.density)
            {
                b
            } else {
                a
            }
        })
        .map(|c| (c.url, c.density))
}

pub fn image_source<'a>(
    dom: &'a Dom,
    node: NodeId,
    options: &StyleOptions,
) -> Option<(&'a str, f32)> {
    if let Some(picture) = dom
        .parent(node)
        .filter(|p| dom.is_html_element(*p, "picture"))
    {
        for n in dom.child_elements(picture).take_while(|&e| e != node) {
            if !dom.is_html_element(n, "source")
                || !can_decode(dom.attr(n, "type").unwrap_or_default())
            {
                continue;
            }
            if let Some(media) = dom.attr(n, "media")
                && !media.trim().is_empty()
                && !MediaQueryList::parse(media).matches(options)
            {
                continue;
            }
            if let Some(result) = select(dom, n, None, options) {
                return Some(result);
            }
        }
    }
    select(dom, node, dom.attr(node, "src"), options)
}

pub fn corrected_size(value: u32, density: f32) -> u32 {
    if density <= 0. {
        return value;
    }
    (value as f64 / density as f64)
        .round()
        .clamp(0., i32::MAX as f64) as u32
}
