//! Presentation samples for an SVG time container. Time advances on the
//! page clock, and a paused seek updates DOM, geometry and painting together.
use crate::PageState;
use catpaw_dom::{Dom, ElementData, NodeId, ns, serialize::SvgFrame};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Default)]
struct Clock {
    start: f64,
    offset: f64,
    paused: bool,
}
impl Clock {
    fn at(self, now: f64) -> f64 {
        if self.paused {
            self.offset
        } else {
            self.offset + (now - self.start).max(0.)
        }
    }
}

#[derive(Default)]
pub(crate) struct Timeline {
    clocks: HashMap<NodeId, Clock>,
    begun: HashMap<NodeId, f64>,
    wakeup: Option<i32>,
    last: Option<(u64, f64, Rc<SvgFrame>)>,
    generation: u64,
}

fn now(page: &PageState) -> f64 {
    page.clock.peek() / 1000.
}

pub fn paused(page: &PageState, root: NodeId) -> bool {
    page.svg_motion
        .borrow()
        .as_deref()
        .and_then(|t| t.clocks.get(&root))
        .is_some_and(|c| c.paused)
}
pub fn current(page: &PageState, root: NodeId) -> f64 {
    page.svg_motion
        .borrow()
        .as_deref()
        .and_then(|t| t.clocks.get(&root))
        .copied()
        .unwrap_or_default()
        .at(now(page))
}
pub fn seek(page: &PageState, root: NodeId, time: Option<f64>, pause: Option<bool>) {
    let mut data = page.svg_motion.borrow_mut();
    let timeline = data.get_or_insert_with(Default::default);
    let clock = timeline.clocks.entry(root).or_default();
    let at = now(page);
    clock.offset = time.unwrap_or_else(|| clock.at(at)).max(0.);
    clock.start = at;
    if let Some(value) = pause {
        clock.paused = value;
    }
    timeline.last = None;
}

fn time_container(dom: &Dom, id: NodeId) -> Option<NodeId> {
    dom.ancestors(id)
        .filter(|id| {
            dom.element(*id)
                .is_some_and(|e| e.name.ns == ns!(svg) && &*e.name.local == "svg")
        })
        .last()
}

// Timing belongs to the animation element, even when its target
// attribute is missing or cannot be animated. Deliver beginEvent after
// sampling, without holding the DOM or clock borrow across callbacks.
pub(crate) fn dispatch_begins(cx: &mut crate::page::Cx<'_>) -> bool {
    use crate::event_loop::{self, TimerAction};
    use crate::events::{self, Event};
    use catpaw_js::EventTargetRef;
    let page = cx.page;
    let mut ready = Vec::new();
    let mut wait = f64::INFINITY;
    let timer = {
        let dom = page.dom.borrow();
        if !dom.may_have_svg_animations() {
            return false;
        }
        let mut data = page.svg_motion.borrow_mut();
        let timeline = data.get_or_insert_with(Default::default);
        let mut current = HashMap::new();
        let at = now(page);
        for id in dom.descendants(dom.document()) {
            let Some(el) = dom.element(id) else {
                continue;
            };
            if el.name.ns != ns!(svg)
                || !matches!(
                    &*el.name.local,
                    "animate" | "set" | "animateColor" | "animateTransform"
                )
            {
                continue;
            }
            let Some(root) = time_container(&dom, id) else {
                continue;
            };
            let clock = timeline.clocks.get(&root).copied().unwrap_or_default();
            let t = clock.at(at);
            let mut latest = f64::NEG_INFINITY;
            for begin in el
                .attr("begin")
                .unwrap_or("0")
                .split(';')
                .filter_map(seconds)
            {
                if begin <= t {
                    latest = latest.max(begin);
                } else if !clock.paused {
                    wait = wait.min(begin - t);
                }
            }
            if latest.is_finite() {
                if timeline.begun.get(&id) != Some(&latest) {
                    ready.push(id);
                }
                current.insert(id, latest);
            }
        }
        timeline.begun = current;
        timeline.wakeup.take()
    };
    if let Some(timer) = timer {
        event_loop::clear_timer(page, timer);
    }
    if wait.is_finite() {
        let timer = event_loop::set_timer(
            page,
            TimerAction::Native(Rc::new(|cx| {
                if let Some(t) = cx.page.svg_motion.borrow_mut().as_mut() {
                    t.wakeup = None;
                }
            })),
            (wait * 1000.).ceil().clamp(1., i32::MAX as f64) as i32,
            false,
        );
        if let Some(t) = page.svg_motion.borrow_mut().as_mut() {
            t.wakeup = Some(timer);
        }
    }
    if ready.is_empty() {
        return false;
    }
    for id in ready {
        if !page.dom.borrow().contains(id) {
            continue;
        }
        let mut event = Event::new("beginEvent", false, false, page.clock.peek());
        event.trusted = true;
        let event = page.alloc(event);
        events::dispatch(cx, EventTargetRef::Node(id), event);
    }
    cx.checkpoint();
    true
}

pub fn frame(page: &PageState, dom: &Dom) -> Option<Rc<SvgFrame>> {
    if !dom.may_have_svg_animations() {
        return None;
    }
    let mut state = page.svg_motion.borrow_mut();
    let timeline = state.get_or_insert_with(Default::default);
    let stamp = dom.version();
    let now = now(page);
    if let Some((v, at, frame)) = &timeline.last
        && *v == stamp
        && (*at == now || at.is_nan())
    {
        return Some(frame.clone());
    }
    timeline.generation = timeline.generation.wrapping_add(1).max(1);
    let mut frame = SvgFrame::default();
    frame.generation = timeline.generation;
    let mut moving = false;
    let mut jobs = Vec::new();
    let mut ids = None;
    for id in dom.descendants(dom.document()) {
        let Some(anim) = dom.element(id) else {
            continue;
        };
        if anim.name.ns != ns!(svg)
            || !matches!(
                &*anim.name.local,
                "animate" | "set" | "animateColor" | "animateTransform"
            )
        {
            continue;
        }
        let Some(attr) = anim.attr("attributeName").and_then(property) else {
            continue;
        };
        let Some(root) = time_container(dom, id) else {
            continue;
        };
        let target = match anim
            .attr("href")
            .or_else(|| anim.attr_ns(&ns!(xlink), "href"))
        {
            Some(href) => {
                let Some(name) = href.strip_prefix('#') else {
                    continue;
                };
                let ids = ids.get_or_insert_with(|| {
                    let mut map = HashMap::new();
                    for node in dom.descendants(dom.document()) {
                        if let Some(id) = dom.attr(node, "id") {
                            map.entry(id).or_insert(node);
                        }
                    }
                    map
                });
                ids.get(name).copied()
            }
            None => dom.parent_element(id),
        };
        let Some(target) =
            target.filter(|node| dom.element(*node).is_some_and(|e| e.name.ns == ns!(svg)))
        else {
            continue;
        };
        let clock = timeline.clocks.get(&root).copied().unwrap_or_default();
        moving |= !clock.paused;
        if let Some(phase) = phase(anim, clock.at(now)) {
            jobs.push((phase, anim, target, attr));
        }
    }
    // Higher priority animations (later start, then document order) see
    // the lower layers' contribution as their underlying value.
    jobs.sort_by(|a, b| a.0.start.total_cmp(&b.0.start));
    let mut precision = HashMap::new();
    let mut colors = HashMap::new();
    for (phase, anim, target, attr) in jobs {
        let Some(el) = frame.element(dom, target) else {
            continue;
        };
        // The animated link string is separate from its base attribute.
        // Do not apply a link animation to an image or resource reference.
        if attr == "href" {
            if &*el.name.local == "a"
                && &*anim.name.local == "set"
                && let Some(to) = anim.attr("to")
            {
                frame.set(dom, target, attr, to.to_owned());
            }
            continue;
        }
        let underlying = base(dom, el, target, attr);
        let port = dom
            .ancestors(target)
            .filter_map(|n| dom.element(n))
            .find(|el| el.name.ns == ns!(svg) && &*el.name.local == "svg");
        let (width, height) = port
            .and_then(|p| p.attr("viewBox"))
            .and_then(|v| v.parse::<svgtypes::ViewBox>().ok())
            .map(|v| (v.w, v.h))
            .unwrap_or_else(|| {
                (
                    port.and_then(|p| p.attr("width"))
                        .and_then(user_units)
                        .unwrap_or(300.),
                    port.and_then(|p| p.attr("height"))
                        .and_then(user_units)
                        .unwrap_or(150.),
                )
            });
        let color = frame
            .value(target, "color")
            .map(str::to_string)
            .or_else(|| inherited(dom, target, "color"))
            .unwrap_or_else(|| "black".to_string());
        let basis = Basis {
            width,
            height,
            color,
            lower: precision.get(&(target, attr)),
            em: inherited(dom, target, "font-size")
                .as_deref()
                .and_then(user_units)
                .unwrap_or(16.),
        };
        let mut channels = None;
        if let Some(value) = sample(anim, attr, underlying, phase, &basis, &mut channels) {
            if let Some(channels) = channels {
                precision.insert((target, attr), channels);
            } else {
                precision.remove(&(target, attr));
            }
            if attr == "color" {
                colors.insert(target, value.clone());
            }
            frame.set(dom, target, attr, value);
        }
    }
    for (target, value) in colors {
        for paint in ["fill", "stroke", "stop-color", "flood-color"] {
            if frame.value(target, paint).is_none()
                && inherited(dom, target, paint)
                    .as_deref()
                    .is_some_and(current_color)
            {
                frame.set(dom, target, paint, value.clone());
            }
        }
    }
    let frame = Rc::new(frame);
    timeline.last = Some((stamp, if moving { now } else { f64::NAN }, frame.clone()));
    Some(frame)
}

pub fn value(page: &PageState, id: NodeId, name: &str) -> Option<String> {
    let dom = page.dom.borrow();
    let frame = frame(page, &dom)?;
    Some(frame.value(id, name)?.to_owned())
}

fn property(name: &str) -> Option<&'static str> {
    const NAMES: &[&str] = &[
        "href",
        "x",
        "y",
        "width",
        "height",
        "cx",
        "cy",
        "r",
        "rx",
        "ry",
        "x1",
        "y1",
        "x2",
        "y2",
        "dx",
        "dy",
        "fx",
        "fy",
        "fr",
        "refX",
        "refY",
        "markerWidth",
        "markerHeight",
        "pathLength",
        "startOffset",
        "textLength",
        "offset",
        "orient",
        "points",
        "rotate",
        "viewBox",
        "preserveAspectRatio",
        "transform",
        "gradientTransform",
        "patternTransform",
        "fill",
        "stroke",
        "color",
        "stop-color",
        "flood-color",
        "stroke-width",
        "opacity",
        "fill-opacity",
        "stroke-opacity",
        "stop-opacity",
        "flood-opacity",
        "visibility",
        "display",
        "d",
    ];
    NAMES.iter().copied().find(|&p| p == name)
}
fn base<'a>(dom: &'a Dom, el: &'a ElementData, id: NodeId, name: &str) -> &'a str {
    if let Some(v) = el.attr(name) {
        return v;
    }
    if matches!(
        name,
        "fill" | "stroke" | "color" | "stroke-width" | "visibility"
    ) {
        for p in dom.ancestors(id) {
            if let Some(v) = dom.attr(p, name) {
                return v;
            }
        }
    }
    match name {
        "fill" | "color" | "stop-color" | "flood-color" => "black",
        "stroke" => "none",
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity"
        | "stroke-width" => "1",
        "visibility" => "visible",
        "display" => "inline",
        "transform" | "gradientTransform" | "patternTransform" => "",
        _ => "0",
    }
}

#[derive(Debug, Clone, Copy)]
struct Phase {
    start: f64,
    progress: f64,
    cycle: f64,
}
fn numeric(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}
fn seconds(input: &str) -> Option<f64> {
    let raw = input.trim();
    if raw == "indefinite" {
        return Some(f64::INFINITY);
    }
    if raw.contains(':') {
        let fields: Vec<_> = raw.split(':').collect();
        if !(2..=3).contains(&fields.len()) {
            return None;
        }
        let mut seconds = 0.;
        for (i, f) in fields.iter().enumerate() {
            let v = numeric(f)?;
            if v < 0. || (i != 0 && v >= 60.) {
                return None;
            }
            seconds = seconds * 60. + v;
        }
        return Some(seconds);
    }
    for (s, k) in [("min", 60.), ("ms", 0.001), ("s", 1.), ("h", 3600.)] {
        if let Some(n) = raw.strip_suffix(s) {
            return numeric(n).map(|v| v * k);
        }
    }
    numeric(raw)
}
fn phase(el: &ElementData, now: f64) -> Option<Phase> {
    let start = el
        .attr("begin")
        .unwrap_or("0")
        .split(';')
        .filter_map(seconds)
        .filter(|&s| s <= now)
        .max_by(f64::total_cmp)?;
    let duration = el
        .attr("dur")
        .and_then(seconds)
        .filter(|&d| d > 0.)
        .unwrap_or(f64::INFINITY);
    let repeat_dur = el.attr("repeatDur").and_then(seconds).filter(|&d| d > 0.);
    let count = match el.attr("repeatCount") {
        Some("indefinite") => f64::INFINITY,
        Some(n) => numeric(n).filter(|v| *v > 0.).unwrap_or(1.),
        None if repeat_dur.is_some() => f64::INFINITY,
        None => 1.,
    };
    let end = el
        .attr("end")
        .and_then(|v| {
            v.split(';')
                .filter_map(seconds)
                .filter(|v| *v >= start)
                .min_by(f64::total_cmp)
        })
        .unwrap_or(f64::INFINITY);
    let active = (duration * count)
        .min(repeat_dur.unwrap_or(f64::INFINITY))
        .min(end - start);
    let elapsed = now - start;
    let done = elapsed >= active;
    if done && el.attr("fill") != Some("freeze") {
        return None;
    }
    let ratio = elapsed.min(active) / duration;
    let mut progress = ratio.fract();
    let mut cycle = ratio.floor();
    if done && progress == 0. && cycle > 0. {
        cycle -= 1.;
        progress = 1.;
    }
    Some(Phase {
        start,
        progress,
        cycle,
    })
}

// Timing functions operate on normalized simple duration. Decouple them
// from value interpolation so colors and shape parameters stay in sync.
fn spline(raw: &str, x: f64) -> Option<f64> {
    let points = raw
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(numeric)
        .collect::<Option<Vec<_>>>()?;
    let [x1, y1, x2, y2] = points[..] else {
        return None;
    };
    if !points.iter().all(|v| (0.0..=1.0).contains(v)) {
        return None;
    }
    let cubic =
        |a, b, t: f64| 3. * (1. - t) * (1. - t) * t * a + 3. * (1. - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..28 {
        let mid = (lo + hi) / 2.;
        if cubic(x1, x2, mid) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    Some(cubic(y1, y2, (lo + hi) / 2.))
}
fn segment(el: &ElementData, n: usize, mode: &str, t: f64) -> Option<(usize, f64)> {
    if n < 2 {
        return Some((0, 0.));
    }
    let discrete = mode == "discrete";
    let (i, mut u) = if let Some(raw) = el.attr("keyTimes").filter(|_| mode != "paced") {
        let times = raw
            .trim()
            .trim_end_matches(';')
            .split(';')
            .map(numeric)
            .collect::<Option<Vec<_>>>()?;
        if times.len() != n
            || times[0] != 0.
            || (!discrete && times[n - 1] != 1.)
            || times[n - 1] > 1.
            || times.windows(2).any(|s| s[0] > s[1])
        {
            return None;
        }
        let i = times.partition_point(|v| *v <= t).saturating_sub(1);
        if i == n - 1 {
            (i, 0.)
        } else {
            (i, (t - times[i]) / (times[i + 1] - times[i]))
        }
    } else {
        let x = t * (if discrete { n } else { n - 1 }) as f64;
        ((x.floor() as usize).min(n - 1), x.fract())
    };
    if discrete || i == n - 1 {
        return Some((i, 0.));
    }
    if mode == "spline" {
        let curves: Vec<_> = el
            .attr("keySplines")?
            .trim()
            .trim_end_matches(';')
            .split(';')
            .collect();
        if curves.len() != n - 1 {
            return None;
        }
        u = spline(curves[i], u)?;
    }
    Some((i, u))
}

/// Resolve dimensions in the target's SVG viewport, independent of the
/// enclosing HTML layout. This avoids entering layout while sampling it.
struct Basis<'a> {
    width: f64,
    height: f64,
    em: f64,
    color: String,
    lower: Option<&'a Vector>,
}
fn specified(el: &ElementData, name: &str) -> Option<String> {
    if let Some(raw) = el.attr("style") {
        let css = catpaw_style::InlineStyle::parse(raw).get(name);
        if !css.is_empty() {
            return Some(css);
        }
    }
    el.attr(name).map(str::to_owned)
}
fn inherited(dom: &Dom, id: NodeId, name: &str) -> Option<String> {
    std::iter::once(id)
        .chain(dom.ancestors(id))
        .find_map(|node| specified(dom.element(node)?, name))
}
fn current_color(s: &str) -> bool {
    if !s.contains('\\') {
        return s.trim().eq_ignore_ascii_case("currentcolor");
    }
    let mut parser = cssparser::Parser::new(s);
    parser.expect_ident_matching("currentcolor").is_ok() && parser.is_exhausted()
}
fn user_units(v: &str) -> Option<f64> {
    numeric(v.trim().trim_end_matches("px"))
}
impl Basis<'_> {
    fn scale(&self, name: &str, unit: &str) -> f64 {
        match unit {
            "em" => self.em,
            "ex" => self.em * 0.5,
            "%" => {
                (match name {
                    "y" | "y1" | "y2" | "dy" | "cy" | "ry" | "fy" | "refY" | "height"
                    | "markerHeight" => self.height,
                    "x" | "x1" | "x2" | "dx" | "cx" | "rx" | "fx" | "refX" | "width"
                    | "markerWidth" => self.width,
                    "offset" | "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity"
                    | "flood-opacity" => 1.,
                    _ => self.width.hypot(self.height) * std::f64::consts::FRAC_1_SQRT_2,
                }) / 100.
            }
            _ => 1.,
        }
    }
}

#[derive(Clone, Debug)]
struct Vector {
    channels: Vec<f64>,
    units: Vec<String>,
    color: bool,
}
impl Vector {
    fn parse_color(text: &str) -> Option<Self> {
        let c = text.parse::<svgtypes::Color>().ok()?;
        Some(Self {
            channels: vec![c.red as f64, c.green as f64, c.blue as f64, c.alpha as f64],
            units: Vec::new(),
            color: true,
        })
    }

    fn parse(raw: &str, name: &str, basis: &Basis<'_>) -> Option<Self> {
        let mut text = raw.trim();
        if let Some(inner) = text.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
            text = inner.trim();
        }
        if matches!(
            name,
            "fill" | "stroke" | "color" | "stop-color" | "flood-color"
        ) {
            return Self::parse_color(if current_color(text) {
                &basis.color
            } else {
                text
            });
        }
        let mut channels = Vec::new();
        let mut units = Vec::new();
        while !text.is_empty() {
            let s = text.trim_start();
            let end = s
                .find(|c: char| c == ',' || c.is_ascii_whitespace())
                .unwrap_or(s.len());
            let part = &s[..end];
            let cut = part
                .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
                .len();
            let (x, suffix) = part.split_at(cut);
            let x = numeric(x)?;
            let (v, unit) = match suffix {
                "px" | "" => (x, suffix),
                "cm" => (x * 96. / 2.54, ""),
                "mm" => (x * 96. / 25.4, ""),
                "in" => (x * 96., ""),
                "pt" => (x * 96. / 72., ""),
                "pc" => (x * 16., ""),
                "em" | "ex" | "%" => (x * basis.scale(name, suffix), ""),
                "deg" => (x, ""),
                "grad" => (x * 0.9, ""),
                "rad" => (x.to_degrees(), ""),
                "turn" => (x * 360., ""),
                _ => return None,
            };
            channels.push(v);
            units.push(unit.to_owned());
            text = s[end..].trim_start();
            if let Some(rest) = text.strip_prefix(',') {
                text = rest.trim_start();
            }
        }
        if channels.is_empty() || channels.iter().any(|v| !v.is_finite()) {
            return None;
        }
        Some(Self {
            channels,
            units,
            color: false,
        })
    }
    fn zeros(&self) -> Self {
        Self {
            channels: vec![0.; self.channels.len()],
            units: self.units.clone(),
            color: self.color,
        }
    }
    fn add(&mut self, other: &Self, k: f64) -> Option<()> {
        if self.color != other.color || self.channels.len() != other.channels.len() {
            return None;
        }
        for (i, (a, b)) in self.channels.iter_mut().zip(&other.channels).enumerate() {
            if !self.color && k >= 0.5 {
                self.units[i].clone_from(&other.units[i]);
            }
            *a += b * k;
        }
        Some(())
    }
    fn serialize(self, attr: &str, transform: Option<&str>) -> Option<String> {
        if !self.channels.iter().all(|v| v.is_finite()) {
            return None;
        }
        if self.color {
            let channel = |i: usize| self.channels[i].round().clamp(0., 255.) as u8;
            let (r, g, b, a) = (channel(0), channel(1), channel(2), channel(3));
            return Some(if a == 255 {
                format!("rgb({r}, {g}, {b})")
            } else {
                format!("rgba({r}, {g}, {b}, {})", a as f32 / 255.)
            });
        }
        let values = self
            .channels
            .into_iter()
            .zip(self.units)
            .map(|(v, u)| {
                let v = if attr.ends_with("opacity") {
                    v.clamp(0., 1.)
                } else {
                    v
                };
                format!("{v}{u}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        match transform {
            Some(kind @ ("translate" | "scale" | "rotate" | "skewX" | "skewY")) => {
                Some(format!("{kind}({values})"))
            }
            Some(_) => None,
            None => Some(values),
        }
    }
}

fn sample(
    el: &ElementData,
    name: &str,
    base: &str,
    phase: Phase,
    basis: &Basis<'_>,
    color: &mut Option<Vector>,
) -> Option<String> {
    let transform =
        (&*el.name.local == "animateTransform").then(|| el.attr("type").unwrap_or("translate"));
    let set = &*el.name.local == "set";
    let from = el.attr("from");
    let by = el.attr("by").filter(|_| el.attr("to").is_none());
    let values = el.attr("values").filter(|_| !set);
    let discrete = matches!(name, "visibility" | "display" | "preserveAspectRatio" | "d");
    let mode = if discrete {
        "discrete"
    } else {
        el.attr("calcMode").unwrap_or("linear")
    };
    let mut additive = el.attr("additive") == Some("sum");
    let parse = |s: &str| Vector::parse(s, name, basis);
    let underlying = || basis.lower.cloned().or_else(|| parse(base));
    let mut value = if let Some(raw) = values {
        let parts: Vec<_> = raw
            .trim()
            .trim_end_matches(';')
            .split(';')
            .map(str::trim)
            .collect();
        if parts.iter().any(|s| s.is_empty()) {
            return None;
        }
        let (i, u) = segment(el, parts.len(), mode, phase.progress)?;
        if discrete {
            return keyword(name, parts[i]);
        }
        let mut value = parse(parts[i])?;
        if u > 0. {
            let b = parse(parts[i + 1])?;
            for channel in &mut value.channels {
                *channel *= 1. - u;
            }
            value.add(&b, u)?;
        }
        if el.attr("accumulate") == Some("sum") && phase.cycle > 0. {
            value.add(&parse(parts.last()?)?, phase.cycle)?;
        }
        value
    } else {
        let to = el.attr("to").or(by)?;
        if set {
            if discrete {
                return keyword(name, to);
            }
            return parse(to)?.serialize(name, transform);
        }
        let (i, u) = segment(el, 2, mode, phase.progress)?;
        let t = if i == 1 { 1. } else { u };
        if discrete {
            return keyword(name, if t == 1. { to } else { from.unwrap_or(base) });
        }
        let mut end = parse(to)?;
        let mut v = if let Some(start) = from {
            parse(start)?
        } else if by.is_some() {
            additive = true;
            end.zeros()
        } else if transform.is_some() {
            end.zeros()
        } else {
            additive = false;
            underlying()?
        };
        if by.is_some() {
            end.add(&v, 1.)?;
        }
        for a in &mut v.channels {
            *a *= 1. - t;
        }
        let cycles = if el.attr("accumulate") == Some("sum") {
            phase.cycle
        } else {
            0.
        };
        v.add(&end, t + cycles)?;
        v
    };
    if additive && transform.is_none() {
        value.add(&underlying()?, 1.)?;
    }
    if value.color {
        *color = Some(value.clone());
    }
    let result = value.serialize(name, transform)?;
    if additive
        && transform.is_some()
        && !base.is_empty()
        && base.parse::<svgtypes::Transform>().is_ok()
    {
        Some(format!("{base} {result}"))
    } else {
        Some(result)
    }
}
fn keyword(name: &str, raw: &str) -> Option<String> {
    let s = raw.trim();
    let ok = match name {
        "display" => matches!(s, "none" | "block" | "inline" | "contents" | "inline-block"),
        "visibility" => matches!(s, "visible" | "hidden" | "collapse"),
        "preserveAspectRatio" => s.parse::<svgtypes::AspectRatio>().is_ok(),
        "d" => svgtypes::PathParser::from(s).all(|cmd| cmd.is_ok()),
        _ => false,
    };
    ok.then(|| s.to_owned())
}
