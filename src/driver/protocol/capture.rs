//! Print and screenshot options shared with the native renderer.
use super::{Browser, Connection, V, View, fault, flag, invalid, list, optional, string, uint};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;

fn number(p: &V, key: &str) -> Result<f64> {
    p[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| invalid(key))
}

fn dimension(p: &V, key: &str, fallback: f64, smallest: f64) -> Result<f64> {
    if p.get(key).is_none() {
        return Ok(fallback);
    }
    let n = number(p, key)?;
    if n < smallest || n > 508.0 {
        return Err(invalid(key));
    }
    Ok(n)
}

fn range(value: &V) -> Result<String> {
    let page = |s: &str| -> Result<u64> {
        if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
            return Err(invalid("page range"));
        }
        s.parse::<u64>()
            .ok()
            .filter(|v| *v > 0 && *v <= super::MAX_SAFE)
            .ok_or_else(|| invalid("page range"))
    };
    if let Some(s) = value.as_str() {
        if let Some((lo, hi)) = s.split_once('-') {
            if lo.is_empty() && hi.is_empty() {
                return Err(invalid("page range"));
            }
            let first = if lo.is_empty() { 1 } else { page(lo)? };
            if !hi.is_empty() && first > page(hi)? {
                return Err(invalid("page range"));
            }
        } else {
            page(s)?;
        }
        Ok(s.to_string())
    } else {
        let n = uint(value, "page range")?;
        if n == 0 {
            return Err(invalid("page range"));
        }
        Ok(n.to_string())
    }
}

pub(in crate::driver) fn print(b: &Browser, p: &V) -> Result<String> {
    for field in ["page", "margin"] {
        if p.get(field).is_some_and(|v| !v.is_object()) {
            return Err(invalid(field));
        }
    }
    let mut j = b.config.clone();
    let landscape = match optional(p, "orientation")? {
        None | Some("portrait") => false,
        Some("landscape") => true,
        _ => return Err(invalid("orientation")),
    };
    let width = dimension(&p["page"], "width", 21.59, 0.0352)?;
    let height = dimension(&p["page"], "height", 27.94, 0.0352)?;
    let margin = |side| dimension(&p["margin"], side, 1.0, 0.0);
    let (top, right, bottom, left) = (
        margin("top")?,
        margin("right")?,
        margin("bottom")?,
        margin("left")?,
    );
    let (w, h) = if landscape {
        (height, width)
    } else {
        (width, height)
    };
    if top + bottom >= h || left + right >= w {
        return Err(invalid("printable area"));
    }
    let scale = if p.get("scale").is_some() {
        number(p, "scale")?
    } else {
        1.0
    };
    if !(0.1..=2.0).contains(&scale) {
        return Err(invalid("scale"));
    }
    let shrink = flag(p, "shrinkToFit", true)?;
    j.landscape = landscape;
    j.print_background = flag(p, "background", false)?;
    j.paper = format!("{width}cmx{height}cm");
    j.margin = format!("{top}cm {right}cm {bottom}cm {left}cm");
    if p.get("pageRanges").is_some() {
        j.page_ranges = list(p, "pageRanges")?
            .iter()
            .map(range)
            .collect::<Result<Vec<_>>>()?
            .join(",");
    }
    let bytes = crate::pdf::print_scaled(b.tab()?, &j, scale as f32, shrink).map_err(|e| {
        if e.to_string().starts_with("bad_request:") {
            invalid("print parameters")
        } else {
            e
        }
    })?;
    Ok(STANDARD.encode(bytes))
}

fn image_limit(bounds: &V, name: &str) -> Result<u32> {
    if let Some(value) = bounds.get(name) {
        let v = uint(value, name)?;
        if v == 0 {
            return Err(invalid(name));
        }
        Ok(v.min(u32::MAX as u64) as u32)
    } else {
        Ok(u32::MAX)
    }
}

pub(in crate::driver) fn element(b: &mut Browser, node: catpaw_dom::NodeId) -> Result<V> {
    crate::driver::elements::scroll(b, node)?;
    let j = b.config.clone();
    let page = b.tab_mut()?.live()?;
    let frame = page.current_frame();
    let state = page
        .frame_state(frame)
        .ok_or_else(|| fault("no such window", "Closed frame"))?;
    let empty = || fault("unable to capture screen", "Empty element rectangle");
    let (x, y, w, h) = catpaw_web::agent::element_rect(state, node).ok_or_else(empty)?;
    if w <= 0. || h <= 0. {
        return Err(empty());
    }
    let img = if frame.0 == 0 {
        crate::capture::paint(b.tab()?, &j, None)?
    } else {
        image::load_from_memory(&page.screenshot_of(frame, false).ok_or_else(empty)?)?.to_rgba8()
    };
    let scale = if frame.0 == 0 { j.scale } else { 1. };
    let left = (x * scale).floor() as u32;
    let top = (y * scale).floor() as u32;
    // Truncate the clipped size, independently of the subpixel origin.
    let right = left
        .saturating_add(((w + x.min(0.)) * scale) as u32)
        .min(img.width());
    let bottom = top
        .saturating_add(((h + y.min(0.)) * scale) as u32)
        .min(img.height());
    if right <= left || bottom <= top {
        return Err(empty());
    }
    let crop = image::imageops::crop_imm(&img, left, top, right - left, bottom - top).to_image();
    Ok(STANDARD
        .encode(crate::capture::encode_shot(crop, &j)?.bytes)
        .into())
}

impl Connection {
    pub(super) fn screenshot(
        &mut self,
        b: &mut Browser,
        p: &V,
        item: &View,
        views: &[View],
    ) -> Result<V> {
        let mut j = b.config.clone();
        if let Some(device) = b.devices.get(&item.tab) {
            if let Some(width) = device["width"].as_u64() {
                j.width = width as u32;
            }
            if let Some(height) = device["height"].as_u64() {
                j.height = height as u32;
            }
            if let Some(scale) = device["scale"].as_f64() {
                j.scale = scale as f32;
            }
        }
        j.full_page = match optional(p, "origin")? {
            None | Some("viewport") => false,
            Some("document") => true,
            _ => return Err(invalid("origin")),
        };
        if let Some(format) = p.get("format") {
            if !format.is_object() {
                return Err(invalid("format"));
            }
            let kind = string(format, "type")?;
            if format.get("quality").is_some() {
                let quality = number(format, "quality")?;
                if !(0.0..=1.0).contains(&quality) {
                    return Err(invalid("quality"));
                }
                j.quality = (quality * 100.).round().max(1.0) as u8;
            }
            // Per WebDriver BiDi, unknown or unsupported media types fall back to PNG.
            j.format = match kind {
                "image/jpeg" => "jpeg",
                _ => "png",
            }
            .into();
        }
        let (max_width, max_height) = if let Some(size) = p.get("imageSize") {
            if !size.is_object() {
                return Err(invalid("imageSize"));
            }
            (
                image_limit(size, "maxWidth")?,
                image_limit(size, "maxHeight")?,
            )
        } else {
            (u32::MAX, u32::MAX)
        };
        let mut bounds = None;
        if let Some(clip) = p.get("clip") {
            match string(clip, "type")? {
                "box" => {
                    bounds = Some((
                        number(clip, "x")?,
                        number(clip, "y")?,
                        number(clip, "width")?,
                        number(clip, "height")?,
                    ))
                }
                "element" => {
                    let id = string(&clip["element"], "sharedId")?;
                    let args = json!({"target":{"context":item.id},"awaitPromise":false,
                        "functionDeclaration":"el=>{if(el.nodeType!==1)return null;const r=el.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}",
                        "arguments":[{"sharedId":id}]});
                    let result = self.run_script(b, "script.callFunction", &args, views)?;
                    if result["result"]["type"] == "null" {
                        return Err(fault("no such element", "Clip target is not an element"));
                    }
                    let r = &result["result"]["value"];
                    let read = |i: usize| {
                        r[i]["value"].as_f64().ok_or_else(|| {
                            fault("unable to capture screen", "No element rectangle")
                        })
                    };
                    bounds = Some((read(0)?, read(1)?, read(2)?, read(3)?));
                }
                _ => return Err(invalid("clip type")),
            }
        }
        // Crop the actual image, intersecting the clip with the captured viewport.
        // Keep the element size in CSS pixels until the device scale is applied.
        let mut image = if item.frame.0 == 0 {
            crate::capture::paint(b.tab()?, &j, None)?
        } else {
            let bytes = b
                .tab_mut()?
                .live()?
                .screenshot_of(item.frame, j.full_page)
                .ok_or_else(|| super::no_context(&item.id))?;
            j.scale = 1.;
            image::load_from_memory(&bytes)?.to_rgba8()
        };
        if let Some((mut x, mut y, w, h)) = bounds {
            let scroll = b
                .tab_mut()?
                .live()?
                .frame_state(item.frame)
                .ok_or_else(|| super::no_context(&item.id))?
                .document_state
                .borrow();
            if j.full_page && p["clip"]["type"] == "element" {
                x += scroll.scroll_x;
                y += scroll.scroll_y;
            }
            let scale = f64::from(j.scale);
            let left = (x.min(x + w) * scale).floor().max(0.0) as u32;
            let top = (y.min(y + h) * scale).floor().max(0.0) as u32;
            let right = ((x.max(x + w) * scale).ceil() as u32).min(image.width());
            let bottom = ((y.max(y + h) * scale).ceil() as u32).min(image.height());
            if w == 0. || h == 0. || right <= left || bottom <= top {
                return Err(fault("unable to capture screen", "Empty clip"));
            }
            image =
                image::imageops::crop_imm(&image, left, top, right - left, bottom - top).to_image();
        }
        if image.width() > max_width || image.height() > max_height {
            let ratio = (f64::from(max_width) / f64::from(image.width()))
                .min(f64::from(max_height) / f64::from(image.height()));
            let scaled = |size| (f64::from(size) * ratio).round().max(1.) as u32;
            image = image::imageops::resize(
                &image,
                scaled(image.width()),
                scaled(image.height()),
                image::imageops::FilterType::Triangle,
            );
        }
        let shot = crate::capture::encode_shot(image, &j)?;
        Ok(json!({"data":STANDARD.encode(shot.bytes)}))
    }
}
