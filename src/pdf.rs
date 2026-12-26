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
        let a: usize = lo.parse().context("bad_request: invalid page range")?;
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
    let (mut w, mut h) = match j.paper.to_ascii_lowercase().as_str() {
        "letter" => (612., 792.),
        "legal" => (612., 1008.),
        "a4" => (595.28, 841.89),
        "a3" => (841.89, 1190.55),
        other => {
            let (a, b) = other
                .split_once('x')
                .context("bad_request: invalid paper size")?;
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
    job.width = (iw / 0.75).round() as u32;
    job.height = (ih / 0.75).round() as u32;
    job.full_page = true;
    job.transparent = false;
    job.kind = "pdf".into();
    let img = capture::pixels(tab, &job)?;
    let slice = (ih / iw * img.width() as f32).round().max(1.) as u32;
    let count = img.height().div_ceil(slice) as usize;
    let pages = selected(&j.page_ranges, count)?;
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        Vec::new(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    let mut kids = String::new();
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
        kids.push_str(&format!("{id} 0 R "));
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /Im {} 0 R >> /Font << /F 3 0 R >> >> /Contents {} 0 R >>",id+1,id+2).into_bytes());
        objects.push(stream(&format!("/Type /XObject /Subtype /Image /Width {} /Height {rows} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode",img.width()),&zip.finish()?));
        let mut draw = format!("q {iw} 0 0 {ph} {left} {} cm /Im Do Q\n", h - top - ph);
        if j.header_footer {
            draw.push_str(&format!("BT /F 9 Tf {left} {} Td ({title}) Tj ET\nBT /F 9 Tf {} 10 Td ({n} / {count}) Tj ET",h-16.,w/2.))
        }
        objects.push(stream("", draw.as_bytes()))
    }
    objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();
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
