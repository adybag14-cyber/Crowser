//! Print at 96 CSS pixels per inch, split the painted document at paper boundaries.
use crate::{capture, job::Job, page::Tab};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;

fn length(s: &str) -> Result<f32> {
    let s = s.trim();
    let at = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let number = s[..at]
        .parse::<f32>()
        .context("bad_request: invalid paper or margin length")?;
    let mul = match &s[at..] {
        "in" => 72.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "pt" => 1.,
        "px" | "" => 0.75,
        _ => anyhow::bail!("bad_request: expected in, cm, mm, pt or px"),
    };
    Ok(number * mul)
}
fn selected(ranges: &str, count: usize) -> Result<Vec<usize>> {
    if ranges.is_empty() {
        return Ok((1..=count).collect());
    }
    let mut pages = std::collections::BTreeSet::new();
    for r in ranges.split(',') {
        let (lo, hi) = r.trim().split_once('-').unwrap_or((r.trim(), r.trim()));
        let a: usize = if lo.is_empty() && !hi.is_empty() {
            1
        } else {
            lo.parse().context("bad_request: invalid page range")?
        };
        let b = if hi.is_empty() {
            count
        } else {
            hi.parse().context("bad_request: invalid page range")?
        };
        ensure!(a >= 1 && a <= b, "bad_request: invalid page range");
        pages.extend(a..=b.min(count))
    }
    ensure!(!pages.is_empty(), "bad_request: no pages selected");
    Ok(pages.into_iter().collect())
}
fn stream(attrs: &str, data: &[u8]) -> Vec<u8> {
    let mut buf = format!("<< /Length {} {attrs} >>\nstream\n", data.len()).into_bytes();
    buf.extend_from_slice(data);
    buf.extend_from_slice(b"\nendstream");
    buf
}
pub fn print(tab: &Tab, j: &Job) -> Result<Vec<u8>> {
    print_scaled(tab, j, 1.0, true)
}

pub(crate) fn print_scaled(tab: &Tab, j: &Job, scale: f32, shrink: bool) -> Result<Vec<u8>> {
    ensure!(
        (0.1..=2.0).contains(&scale),
        "bad_request: invalid PDF scale"
    );
    let (mut w, mut h) = match j.paper.trim().to_ascii_lowercase().as_str() {
        "letter" => (612., 792.),
        "legal" => (612., 1008.),
        "a4" => (595.28, 841.89),
        "a3" => (841.89, 1190.55),
        other => {
            // A CSS pair may use whitespace. In WxH form, the x in a px
            // suffix belongs to the unit, never to the separator.
            let (a, b) = if let Some((offset, _)) = other
                .match_indices('x')
                .find(|(i, _)| !other[..*i].ends_with('p'))
            {
                (&other[..offset], &other[offset + 1..])
            } else {
                other
                    .split_once(char::is_whitespace)
                    .context("bad_request: invalid paper size")?
            };
            (length(a)?, length(b)?)
        }
    };
    if j.landscape {
        std::mem::swap(&mut w, &mut h)
    }
    let margins = j
        .margin
        .split_whitespace()
        .map(length)
        .collect::<Result<Vec<_>>>()?;
    let (top, right, bottom, left) = match *margins.as_slice() {
        [a] => (a, a, a, a),
        [a, b] => (a, b, a, b),
        [a, b, c] => (a, b, c, b),
        [a, b, c, d] => (a, b, c, d),
        _ => anyhow::bail!("bad_request: invalid margins"),
    };
    let iw = w - right - left;
    let ih = h - top - bottom;
    ensure!(
        iw > 1. && ih > 1. && w <= 14400. && h <= 14400.,
        "bad_request: invalid printable area"
    );
    let mut job = j.clone();
    job.width = (iw / (0.75 * scale)).round().max(1.0) as u32;
    job.height = (ih / (0.75 * scale)).round().max(1.0) as u32;
    ensure!(
        job.width <= 32768 && job.height <= 32768,
        "bad_request: PDF surface too large"
    );
    job.full_page = true;
    job.transparent = false;
    job.kind = "pdf".into();
    let mut lines = Vec::new();
    let mut img = capture::paint(tab, &job, Some(&mut lines))?;
    let page_width = (job.width as f32 * job.scale).round().max(1.0) as u32;
    if !shrink && img.width() > page_width {
        let height = img.height();
        img = image::imageops::crop_imm(&img, 0, 0, page_width, height).to_image();
    }
    let slice = (ih / iw * img.width() as f32).round().max(1.) as u32;
    let count = img.height().div_ceil(slice) as usize;
    let pages = selected(&j.page_ranges, count)?;
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        Vec::new(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    let (chars, resources) = fonts(&lines, &mut objects);
    let mut kids = String::new();
    let mut destinations = std::collections::HashMap::new();
    let title = tab
        .title()
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(90)
        .collect::<String>()
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    for n in &pages {
        let start = (*n as u32 - 1) * slice;
        let rows = slice.min(img.height() - start);
        let ph = iw * rows as f32 / img.width() as f32;
        let mut zip = ZlibEncoder::new(Vec::new(), Compression::fast());
        let mut rgb = Vec::with_capacity(3 * img.width() as usize);
        for y in start..start + rows {
            rgb.clear();
            for px in img.rows().nth(y as usize).unwrap() {
                rgb.extend_from_slice(&px.0[..3])
            }
            zip.write_all(&rgb)?;
        }
        let id = objects.len() + 1;
        if j.outline {
            destinations.insert(*n, id);
        }
        kids.push_str(&format!("{id} 0 R "));
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /Im {} 0 R >> /Font << /F 3 0 R {resources} >> >> /Contents {} 0 R >>",id+1,id+2).into_bytes());
        objects.push(stream(&format!("/Type /XObject /Subtype /Image /Width {} /Height {rows} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode",img.width()),&zip.finish()?));
        let mut draw = format!("q {iw} 0 0 {ph} {left} {} cm /Im Do Q\n", h - top - ph);
        let unit = iw / img.width() as f32;
        for line in &lines {
            if line.baseline < start as f32 || line.baseline >= (start + rows) as f32 {
                continue;
            }
            let x = left + line.x * unit;
            let y = h - top - (line.baseline - start as f32) * unit;
            let advance = line.width * unit / line.text.chars().count().max(1) as f32;
            let size = line.height * unit;
            draw.push_str(&format!(
                "BT 3 Tr {advance:.5} 0 0 {size:.5} {x:.4} {y:.4} Tm "
            ));
            let mut current = None;
            for c in line.text.chars() {
                let Some(&i) = chars.get(&c) else { continue };
                let subset = i / 255;
                if current != Some(subset) {
                    if current.is_some() {
                        draw.push_str("> Tj ")
                    }
                    draw.push_str(&format!("/T{subset} 1 Tf <"));
                    current = Some(subset)
                }
                draw.push_str(&format!("{:02X}", i % 255 + 1))
            }
            if current.is_some() {
                draw.push_str("> Tj ")
            }
            draw.push_str("0 Tr ET\n")
        }
        if j.header_footer {
            draw.push_str(&format!("BT /F 9 Tf {left} {} Td ({title}) Tj ET\nBT /F 9 Tf {} 10 Td ({n} / {count}) Tj ET",h-16.,w/2.))
        }
        objects.push(stream("", draw.as_bytes()))
    }
    objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();
    if j.outline {
        add_bookmarks(
            &mut objects,
            &lines,
            &destinations,
            slice,
            h - top,
            iw / img.width() as f32,
        );
    }
    let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj", i + 1)?;
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n")
    }
    let start = out.len();
    let size = objects.len() + 1;
    writeln!(out, "xref\n0 {size}\n0000000000 65535 f ")?;
    for off in offsets {
        writeln!(out, "{off:010} 00000 n ")?
    }
    writeln!(
        out,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    )?;
    Ok(out)
}

/// Search and copy layer. Pixel positions come from the same layout as the paint pass.
/// Wrapped nodes are split between their rendered lines by advance, near word boundaries.
pub struct Line {
    pub x: f32,
    pub baseline: f32,
    pub width: f32,
    pub height: f32,
    pub text: String,
    heading: Option<(catpaw_dom::NodeId, u8)>,
}
pub fn text_layer(
    dom: &catpaw_dom::Dom,
    styles: &catpaw_style::StyleEngine,
    tree: &catpaw_layout::LayoutTree,
    opts: &catpaw_paint::Options,
    lines: &mut Vec<Line>,
) {
    for node in dom.descendants(dom.document()) {
        let Some(text) = dom.node(node).as_text() else {
            continue;
        };
        if text.trim().is_empty()
            || dom.parent_element(node).is_some_and(|id| {
                styles.is_visibility_hidden(id) || styles.is_display_none(dom, id)
            })
        {
            continue;
        }
        let rects = tree.node_rects(dom, node);
        if rects.is_empty() {
            continue;
        }
        let heading = dom.ancestors(node).find_map(|n| {
            if !dom.is_element(n) {
                return None;
            }
            let level = match crate::read::tag(dom, n) {
                "h1" => 1,
                "h2" => 2,
                "h3" => 3,
                "h4" => 4,
                "h5" => 5,
                "h6" => 6,
                _ if dom.attr(n, "role") == Some("heading") => dom
                    .attr(n, "aria-level")
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|&n| n > 0)
                    .unwrap_or(2),
                _ => return None,
            };
            Some((n, level))
        });
        let text = crate::read::collapse(text);
        let mut rest = text.as_str();
        let mut width = rects.iter().map(|r| r.width).sum::<f32>();
        for (i, r) in rects.iter().enumerate() {
            if rest.is_empty() || r.width <= 0. || r.height <= 0. {
                continue;
            }
            let end = if i + 1 == rects.len() {
                rest.len()
            } else {
                let at = rest.floor_char_boundary(
                    ((rest.len() as f32 * r.width / width.max(1.)).round() as usize)
                        .min(rest.len()),
                );
                rest[..at].rfind(' ').filter(|&b| b >= at / 2).unwrap_or(at)
            };
            let part = rest[..end].trim();
            rest = rest[end..].trim_start();
            width -= r.width;
            let x = r.x - opts.scroll.0;
            let y = r.y - opts.scroll.1;
            if part.is_empty()
                || x < 0.
                || y < 0.
                || x >= opts.width as f32
                || y >= opts.height as f32
            {
                continue;
            }
            lines.push(Line {
                x: x * opts.scale,
                baseline: (y + r.height * 0.8) * opts.scale,
                width: r.width * opts.scale,
                height: r.height * opts.scale,
                text: part.into(),
                heading,
            })
        }
    }
}
/// The glyphs are already painted. A Type 3 font with an empty glyph program
/// and an explicit ToUnicode map supplies searchable text without drawing twice.
fn fonts(
    lines: &[Line],
    objects: &mut Vec<Vec<u8>>,
) -> (std::collections::HashMap<char, usize>, String) {
    let mut map = std::collections::HashMap::new();
    let mut alphabet = Vec::new();
    for c in lines.iter().flat_map(|line| line.text.chars()) {
        map.entry(c).or_insert_with(|| {
            alphabet.push(c);
            alphabet.len() - 1
        });
    }
    let mut resources = String::new();
    if map.is_empty() {
        return (map, resources);
    }
    objects.push(stream("", b"1000 0 d0"));
    let glyph = objects.len();
    for (index, chars) in alphabet.chunks(255).enumerate() {
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Crowser) /Ordering (Unicode) /Supplement 0 >> def\n/CMapName /CrowserUnicode def\n/CMapType 2 def\n1 begincodespacerange\n<01> <FF>\nendcodespacerange\n",
        );
        let mut procs = String::new();
        let mut names = String::new();
        for (group, set) in chars.chunks(100).enumerate() {
            cmap.push_str(&format!("{} beginbfchar\n", set.len()));
            for (i, &c) in set.iter().enumerate() {
                let code = group * 100 + i + 1;
                let units = c
                    .encode_utf16(&mut [0; 2])
                    .iter()
                    .map(|n| format!("{n:04X}"))
                    .collect::<String>();
                cmap.push_str(&format!("<{code:02X}> <{units}>\n"));
                procs.push_str(&format!("/g{code} {glyph} 0 R "));
                names.push_str(&format!("/g{code} "));
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        objects.push(stream("", cmap.as_bytes()));
        let unicode = objects.len();
        objects.push(format!("<< /Type /Font /Subtype /Type3 /FontBBox [0 -200 1000 800] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << {procs} >> /Encoding << /Type /Encoding /Differences [1 {names}] >> /Resources << >> /FirstChar 1 /LastChar {} /Widths [{}] /ToUnicode {unicode} 0 R >>",chars.len(),"1000 ".repeat(chars.len())).into_bytes());
        resources.push_str(&format!("/T{index} {} 0 R ", objects.len()));
    }
    (map, resources)
}

// Build the hierarchy from visible heading fragments and point every
// bookmark at the page actually emitted, including non-contiguous ranges.
fn add_bookmarks(
    objects: &mut Vec<Vec<u8>>,
    lines: &[Line],
    pages: &std::collections::HashMap<usize, usize>,
    slice: u32,
    offset: f32,
    unit: f32,
) {
    #[derive(Default)]
    struct Item {
        label: String,
        level: u8,
        parent: usize,
        previous: Option<usize>,
        next: Option<usize>,
        first: Option<usize>,
        last: Option<usize>,
        descendants: usize,
        page: usize,
        top: f32,
    }
    let mut items = vec![Item::default()];
    let mut chain = vec![0usize];
    let mut last = None;
    for line in lines {
        let Some((node, level)) = line.heading else {
            continue;
        };
        let number = line.baseline.max(0.) as usize / slice as usize + 1;
        let Some(&page) = pages.get(&number) else {
            continue;
        };
        if last == Some(node) {
            let item = items.last_mut().unwrap();
            item.label.push(' ');
            item.label.push_str(&line.text);
            continue;
        }
        last = Some(node);
        while chain.len() > 1 && items[*chain.last().unwrap()].level >= level {
            chain.pop();
        }
        let parent = *chain.last().unwrap();
        let index = items.len();
        let previous = items[parent].last;
        if let Some(before) = previous {
            items[before].next = Some(index);
        } else {
            items[parent].first = Some(index);
        }
        items[parent].last = Some(index);
        for &i in &chain {
            items[i].descendants += 1;
        }
        let y = line.baseline - (number - 1) as f32 * slice as f32 - line.height * 0.8;
        items.push(Item {
            label: line.text.clone(),
            level,
            parent,
            previous,
            page,
            top: offset - y.max(0.) * unit,
            ..Item::default()
        });
        chain.push(index);
    }
    if items.len() == 1 {
        return;
    }
    use std::fmt::Write as _;
    let base = objects.len() + 1;
    objects[0] = format!("<< /Type /Catalog /Pages 2 0 R /Outlines {base} 0 R >>").into_bytes();
    for (index, item) in items.iter().enumerate() {
        let mut out = String::from("<<");
        if index == 0 {
            out.push_str(" /Type /Outlines");
        } else {
            // Hex encoding avoids any special treatment for title
            // punctuation and preserves supplementary Unicode characters.
            out.push_str(" /Title <FEFF");
            for unit in item.label.encode_utf16() {
                let _ = write!(out, "{unit:04X}");
            }
            let _ = write!(
                out,
                "> /Parent {} 0 R /Dest [{} 0 R /XYZ null {} null]",
                base + item.parent,
                item.page,
                item.top
            );
            if let Some(prev) = item.previous {
                let _ = write!(out, " /Prev {} 0 R", base + prev);
            }
            if let Some(next) = item.next {
                let _ = write!(out, " /Next {} 0 R", base + next);
            }
        }
        if let (Some(first), Some(last)) = (item.first, item.last) {
            let _ = write!(
                out,
                " /First {} 0 R /Last {} 0 R /Count {}",
                base + first,
                base + last,
                item.descendants
            );
        }
        out.push_str(" >>");
        objects.push(out.into_bytes());
    }
}
