//! WebDriver action sources live with their top-level browsing context.
//! Parse every sequence before changing state or dispatching any events.
use super::{
    Connection, Result, V, View, fault, invalid, list, optional, sint, string, uint, view,
};
use crate::browser::Browser;
use catpaw_web::{agent, input};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    None,
    Key,
    Mouse,
    Touch,
    Pen,
    Wheel,
}
impl Kind {
    fn parse(source: &V) -> Result<Self> {
        match string(source, "type")? {
            "none" => Ok(Self::None),
            "key" => Ok(Self::Key),
            "wheel" => Ok(Self::Wheel),
            "pointer" => {
                let subtype = match source.get("parameters") {
                    None => None,
                    Some(v) if v.is_object() => optional(v, "pointerType")?,
                    Some(_) => return Err(invalid("parameters")),
                };
                match subtype.unwrap_or("mouse") {
                    "mouse" => Ok(Self::Mouse),
                    "touch" => Ok(Self::Touch),
                    "pen" => Ok(Self::Pen),
                    _ => Err(invalid("pointerType")),
                }
            }
            _ => Err(invalid("action source type")),
        }
    }
    fn pointer(self) -> Option<&'static str> {
        match self {
            Self::Mouse => Some("mouse"),
            Self::Touch => Some("touch"),
            Self::Pen => Some("pen"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Origin<'a> {
    Viewport,
    Pointer,
    Element(&'a str),
}
impl<'a> Origin<'a> {
    fn parse(action: &'a V, wheel: bool, bidi: bool) -> Result<Self> {
        match action.get("origin") {
            None => Ok(Self::Viewport),
            Some(V::String(s)) if s == "viewport" => Ok(Self::Viewport),
            Some(V::String(s)) if s == "pointer" && !wheel => Ok(Self::Pointer),
            Some(v) if v.is_object() && bidi && v["type"] == "element" => {
                Ok(Self::Element(string(&v["element"], "sharedId")?))
            }
            Some(v) if v.is_object() && !bidi => {
                Ok(Self::Element(string(v, crate::driver::ELEMENT)?))
            }
            _ => Err(invalid("origin")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pen {
    width: f64,
    height: f64,
    pressure: Option<f64>,
    tangential: f64,
    twist: i32,
    tilt: (i32, i32),
}
fn number(v: &V, key: &str, min: f64, max: f64) -> Result<Option<f64>> {
    v.get(key)
        .map(|n| {
            n.as_f64()
                .filter(|x| x.is_finite() && *x >= min && *x <= max)
                .ok_or_else(|| invalid(key))
        })
        .transpose()
}
impl Pen {
    fn parse(v: &V, bidi: bool) -> Result<Self> {
        let dimension = |k: &str| -> Result<f64> {
            if bidi {
                return v
                    .get(k)
                    .map(|v| uint(v, k).map(|x| x as f64))
                    .unwrap_or(Ok(1.0));
            }
            Ok(number(v, k, 0., f64::MAX)?.unwrap_or(1.))
        };
        let angle = |k: &str| -> Result<Option<i32>> {
            v.get(k)
                .map(|v| {
                    sint(v, k).and_then(|i| {
                        if (-90..=90).contains(&i) {
                            Ok(i as i32)
                        } else {
                            Err(invalid(k))
                        }
                    })
                })
                .transpose()
        };
        let twist = v
            .get("twist")
            .map(|v| uint(v, "twist"))
            .transpose()?
            .unwrap_or_default();
        if twist >= 360 {
            return Err(invalid("twist"));
        }
        let altitude = number(v, "altitudeAngle", 0., std::f64::consts::FRAC_PI_2)?;
        let azimuth = number(v, "azimuthAngle", 0., std::f64::consts::TAU)?;
        let mut tilt = (
            angle("tiltX")?.unwrap_or_default(),
            angle("tiltY")?.unwrap_or_default(),
        );
        if altitude.is_some() || azimuth.is_some() {
            let gradient = altitude.unwrap_or(std::f64::consts::FRAC_PI_2).tan();
            let direction = azimuth.unwrap_or_default();
            let project = |axis: f64| {
                if axis.abs() < 1e-12 {
                    0
                } else {
                    axis.atan2(gradient).to_degrees().round() as i32
                }
            };
            tilt = (project(direction.cos()), project(direction.sin()));
        }
        Ok(Self {
            width: dimension("width")?,
            height: dimension("height")?,
            pressure: number(v, "pressure", 0., 1.)?,
            tangential: number(v, "tangentialPressure", -1., 1.)?.unwrap_or_default(),
            twist: twist as i32,
            tilt,
        })
    }
}

#[derive(Clone, Copy, Debug)]
enum Action<'a> {
    Pause(u64),
    Key {
        down: bool,
        value: &'a str,
    },
    Button {
        down: bool,
        button: i16,
        pen: Pen,
    },
    Cancel,
    Move {
        point: (f64, f64),
        origin: Origin<'a>,
        duration: Option<u64>,
        pen: Pen,
    },
    Scroll {
        point: (f64, f64),
        origin: Origin<'a>,
        duration: Option<u64>,
        delta: (i64, i64),
    },
}

impl<'a> Action<'a> {
    fn parse(kind: Kind, v: &'a V, bidi: bool) -> Result<Self> {
        let duration = || v.get("duration").map(|d| uint(d, "duration")).transpose();
        let point = || -> Result<_> {
            if bidi || kind == Kind::Wheel {
                return Ok((sint(&v["x"], "x")? as f64, sint(&v["y"], "y")? as f64));
            }
            let coordinate = |k: &str| {
                number(v, k, -(super::MAX_SAFE as f64), super::MAX_SAFE as f64)?
                    .ok_or_else(|| invalid(k))
            };
            Ok((coordinate("x")?, coordinate("y")?))
        };
        match string(v, "type")? {
            "pause" => Ok(Self::Pause(duration()?.unwrap_or(0))),
            t @ ("keyDown" | "keyUp") if kind == Kind::Key => {
                let value = string(v, "value")?;
                let mut chars = value.chars();
                if chars.next().is_none()
                    || chars.next().is_some()
                        && icu_segmenter::GraphemeClusterSegmenter::new()
                            .segment_str(value)
                            .nth(2)
                            .is_some()
                {
                    return Err(invalid("key value"));
                }
                Ok(Self::Key {
                    down: t == "keyDown",
                    value,
                })
            }
            t @ ("pointerDown" | "pointerUp") if kind.pointer().is_some() => {
                let code = uint(&v["button"], "button")?;
                let button = i16::try_from(code).map_err(|_| invalid("button"))?;
                Ok(Self::Button {
                    down: t == "pointerDown",
                    button,
                    pen: Pen::parse(v, bidi)?,
                })
            }
            "pointerMove" if kind.pointer().is_some() => Ok(Self::Move {
                point: point()?,
                origin: Origin::parse(v, false, bidi)?,
                duration: duration()?,
                pen: Pen::parse(v, bidi)?,
            }),
            "pointerCancel" if kind.pointer().is_some() && !bidi => Ok(Self::Cancel),
            "scroll" if kind == Kind::Wheel => Ok(Self::Scroll {
                point: point()?,
                origin: Origin::parse(v, true, bidi)?,
                duration: duration()?,
                delta: (sint(&v["deltaX"], "deltaX")?, sint(&v["deltaY"], "deltaY")?),
            }),
            _ => Err(invalid("action type")),
        }
    }
    fn ticks(&self) -> u64 {
        match self {
            Self::Pause(ms) => *ms,
            Self::Move { duration, .. } | Self::Scroll { duration, .. } => {
                duration.unwrap_or_default()
            }
            _ => 0,
        }
    }
}

#[derive(Debug)]
struct Sequence<'a> {
    id: &'a str,
    kind: Kind,
    actions: Vec<Action<'a>>,
}
fn parse(data: &V, bidi: bool) -> Result<Vec<Sequence<'_>>> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for source in list(data, "actions")? {
        let kind = Kind::parse(source)?;
        let id = string(source, "id")?;
        if !seen.insert(id) {
            return Err(invalid("duplicate action source id"));
        }
        let actions = list(source, "actions")?
            .iter()
            .map(|a| Action::parse(kind, a, bidi))
            .collect::<Result<_>>()?;
        result.push(Sequence { id, kind, actions })
    }
    Ok(result)
}

#[derive(Default)]
pub(in crate::driver) struct Inputs(BTreeMap<String, Devices>);
#[derive(Default)]
struct Devices {
    sources: BTreeMap<String, Source>,
    cancel: Vec<(String, Held)>,
}
#[derive(Clone, PartialEq, Eq)]
enum Held {
    Key(String),
    Button(i16),
}
struct Source {
    kind: Kind,
    id: i32,
    point: (f32, f32),
    pressed: Vec<Held>,
    click: Option<(Instant, i16, (f32, f32), u8)>,
}

fn modifier(key: &str) -> u32 {
    match key {
        "\u{e008}" | "\u{e050}" => 8,
        "\u{e009}" | "\u{e051}" => 2,
        "\u{e00a}" | "\u{e052}" => 1,
        "\u{e03d}" | "\u{e053}" => 4,
        _ => 0,
    }
}

fn keyboard(raw: &str, shift: bool) -> (String, String, u32, bool) {
    let special = match raw {
        "\u{e000}" => Some(("Unidentified", "", 0)),
        "\u{e001}" => Some(("Cancel", "Pause", 0)),
        "\u{e002}" => Some(("Help", "Help", 0)),
        "\u{e003}" => Some(("Backspace", "Backspace", 0)),
        "\u{e004}" => Some(("Tab", "Tab", 0)),
        "\u{e005}" => Some(("Clear", "Numpad5", 3)),
        "\u{e006}" | "\n" => Some(("Enter", "Enter", 0)),
        "\u{e007}" => Some(("Enter", "NumpadEnter", 3)),
        "\u{e008}" => Some(("Shift", "ShiftLeft", 1)),
        "\u{e009}" => Some(("Control", "ControlLeft", 1)),
        "\u{e00a}" => Some(("Alt", "AltLeft", 1)),
        "\u{e00b}" => Some(("Pause", "Pause", 0)),
        "\u{e00c}" => Some(("Escape", "Escape", 0)),
        "\u{e00d}" | " " => Some((" ", "Space", 0)),
        "\u{e00e}" => Some(("PageUp", "PageUp", 0)),
        "\u{e00f}" => Some(("PageDown", "PageDown", 0)),
        "\u{e010}" => Some(("End", "End", 0)),
        "\u{e011}" => Some(("Home", "Home", 0)),
        "\u{e012}" => Some(("ArrowLeft", "ArrowLeft", 0)),
        "\u{e013}" => Some(("ArrowUp", "ArrowUp", 0)),
        "\u{e014}" => Some(("ArrowRight", "ArrowRight", 0)),
        "\u{e015}" => Some(("ArrowDown", "ArrowDown", 0)),
        "\u{e016}" => Some(("Insert", "Insert", 0)),
        "\u{e017}" => Some(("Delete", "Delete", 0)),
        "\u{e018}" => Some((";", "Semicolon", 0)),
        "\u{e019}" => Some(("=", "Equal", 0)),
        "\u{e024}" => Some(("*", "NumpadMultiply", 3)),
        "\u{e025}" => Some(("+", "NumpadAdd", 3)),
        "\u{e026}" => Some((",", "NumpadComma", 3)),
        "\u{e027}" => Some(("-", "NumpadSubtract", 3)),
        "\u{e028}" => Some((".", "NumpadDecimal", 3)),
        "\u{e029}" => Some(("/", "NumpadDivide", 3)),
        "\u{e03d}" => Some(("Meta", "MetaLeft", 1)),
        "\u{e040}" => Some(("ZenkakuHankaku", "ZenkakuHankaku", 0)),
        "\u{e050}" => Some(("Shift", "ShiftRight", 2)),
        "\u{e051}" => Some(("Control", "ControlRight", 2)),
        "\u{e052}" => Some(("Alt", "AltRight", 2)),
        "\u{e053}" => Some(("Meta", "MetaRight", 2)),
        "\u{e054}" => Some(("PageUp", "Numpad9", 3)),
        "\u{e055}" => Some(("PageDown", "Numpad3", 3)),
        "\u{e056}" => Some(("End", "Numpad1", 3)),
        "\u{e057}" => Some(("Home", "Numpad7", 3)),
        "\u{e058}" => Some(("ArrowLeft", "Numpad4", 3)),
        "\u{e059}" => Some(("ArrowUp", "Numpad8", 3)),
        "\u{e05a}" => Some(("ArrowRight", "Numpad6", 3)),
        "\u{e05b}" => Some(("ArrowDown", "Numpad2", 3)),
        "\u{e05c}" => Some(("Insert", "Numpad0", 3)),
        "\u{e05d}" => Some(("Delete", "NumpadDecimal", 3)),
        _ => None,
    };
    if let Some((name, code, location)) = special {
        return (
            name.to_owned(),
            code.to_owned(),
            location,
            name.chars().count() == 1 || name == "Enter",
        );
    }
    let c = raw.chars().next().unwrap_or_default();
    let index = c as u32;
    if (0xe01a..=0xe023).contains(&index) {
        let number = index - 0xe01a;
        return (number.to_string(), format!("Numpad{number}"), 3, true);
    }
    if (0xe031..=0xe03c).contains(&index) {
        let key = format!("F{}", index - 0xe030);
        return (key.clone(), key, 0, false);
    }
    if raw.len() == 1 {
        for (base, upper, code) in [
            ('1', '!', "Digit1"),
            ('2', '@', "Digit2"),
            ('3', '#', "Digit3"),
            ('4', '$', "Digit4"),
            ('5', '%', "Digit5"),
            ('6', '^', "Digit6"),
            ('7', '&', "Digit7"),
            ('8', '*', "Digit8"),
            ('9', '(', "Digit9"),
            ('0', ')', "Digit0"),
            ('-', '_', "Minus"),
            ('=', '+', "Equal"),
            ('[', '{', "BracketLeft"),
            (']', '}', "BracketRight"),
            ('\\', '|', "Backslash"),
            (';', ':', "Semicolon"),
            ('\'', '"', "Quote"),
            (',', '<', "Comma"),
            ('.', '>', "Period"),
            ('/', '?', "Slash"),
            ('`', '~', "Backquote"),
        ] {
            if c == base || c == upper {
                return (
                    (if shift { upper } else { c }).to_string(),
                    code.to_owned(),
                    0,
                    true,
                );
            }
        }
    }
    let name = if shift {
        raw.to_uppercase()
    } else {
        raw.to_owned()
    };
    (name, String::new(), 0, true)
}

impl Devices {
    fn modifiers(&self) -> u32 {
        self.sources
            .values()
            .filter(|v| v.kind == Kind::Key)
            .flat_map(|v| &v.pressed)
            .fold(0, |mask, k| {
                if let Held::Key(name) = k {
                    mask | modifier(name)
                } else {
                    mask
                }
            })
    }
    fn change(&mut self, id: &str, item: Held, down: bool) -> bool {
        let held = &mut self
            .sources
            .get_mut(id)
            .expect("parsed action source")
            .pressed;
        if let Some(pos) = held.iter().position(|x| x == &item) {
            if !down {
                held.remove(pos);
                self.cancel
                    .retain(|(source, key)| source != id || key != &item);
            }
            return true;
        }
        if down {
            held.push(item.clone());
            self.cancel.push((id.to_owned(), item));
        }
        false
    }
    fn key(&mut self, b: &mut Browser, id: &str, raw: &str, down: bool) -> Result<()> {
        let old = self.change(id, Held::Key(raw.to_owned()), down);
        if !down && !old {
            return Ok(());
        }
        let modifiers = self.modifiers();
        let (name, code, location, printable) = keyboard(raw, modifiers & 8 != 0);
        let text = if printable && modifiers & 7 == 0 {
            &name
        } else {
            ""
        };
        let page = b.tab_mut()?.live()?;
        page.input_in(page.current_frame(), |cx| {
            input::dispatch_key_sample(
                cx,
                if down { "keyDown" } else { "keyUp" },
                input::KeyboardSample {
                    name: &name,
                    code: &code,
                    text,
                    modifiers,
                    location,
                    repeat: old && down,
                },
            )
        })?;
        Ok(())
    }
    fn pointer(
        &mut self,
        b: &mut Browser,
        id: &str,
        phase: input::PointerPhase,
        pen: Pen,
    ) -> Result<()> {
        let source = &self.sources[id];
        let buttons = source.pressed.iter().fold(0u16, |bits, item| {
            bits | match item {
                Held::Button(0) => 1,
                Held::Button(1) => 4,
                Held::Button(2) => 2,
                Held::Button(i) if (3..16).contains(i) => 1u16 << *i,
                _ => 0,
            }
        });
        let options = input::PointerOptions {
            kind: source.kind.pointer().expect("pointer input source"),
            id: source.id,
            primary: !self
                .sources
                .values()
                .any(|v| v.kind == source.kind && v.id < source.id && !v.pressed.is_empty()),
            width: pen.width,
            height: pen.height,
            pressure: pen.pressure,
            tangential: pen.tangential,
            twist: pen.twist,
            tilt: pen.tilt,
            buttons,
            modifiers: self.modifiers(),
        };
        let page = b.tab_mut()?.live()?;
        page.input_in(page.current_frame(), |cx| {
            input::dispatch_pointer(cx, source.point, phase, options);
            Ok(())
        })?;
        Ok(())
    }
    fn button(
        &mut self,
        b: &mut Browser,
        id: &str,
        button: i16,
        down: bool,
        pen: Pen,
    ) -> Result<()> {
        if self.change(id, Held::Button(button), down) == down {
            return Ok(());
        }
        let src = self.sources.get_mut(id).expect("pointer input source");
        let mut count = 1;
        if let Some((at, previous, point, n)) = src.click
            && previous == button
            && (point.0 - src.point.0).hypot(point.1 - src.point.1) < 3.
            && (!down || at.elapsed() < Duration::from_millis(500))
        {
            count = if down { n.saturating_add(1) } else { n };
        }
        if down {
            src.click = Some((Instant::now(), button, src.point, count))
        }
        self.pointer(
            b,
            id,
            input::PointerPhase::Button {
                pressed: down,
                button,
                count,
            },
            pen,
        )
    }
}

type Remote<'a> = (&'a mut Connection, &'a [View], &'a str);

fn resolve(
    b: &mut Browser,
    remote: &mut Option<Remote<'_>>,
    origin: Origin<'_>,
    start: (f32, f32),
    offset: (f64, f64),
) -> Result<(f32, f32)> {
    let page = b.tab_mut()?.live()?;
    let state = page
        .frame_state(page.current_frame())
        .ok_or_else(|| fault("no such frame", "Detached frame"))?;
    let (width, height) = agent::viewport(state);
    let (width, height) = (f64::from(width), f64::from(height));
    let base = match origin {
        Origin::Viewport => (0., 0.),
        Origin::Pointer => (f64::from(start.0), f64::from(start.1)),
        Origin::Element(id) => {
            let (x, y, w, h) = if let Some((connection, views, context)) = remote.as_mut() {
                let args = serde_json::json!({
                    "target":{"context":*context},"awaitPromise":false,
                    "functionDeclaration":"el=>{const r=el.getClientRects()[0];return r?[r.x,r.y,r.width,r.height]:null}",
                    "arguments":[{"sharedId":id}]
                });
                let answer = connection.run_script(b, "script.callFunction", &args, views)?;
                let rect = &answer["result"]["value"];
                let read = |i: usize| {
                    rect[i]["value"]
                        .as_f64()
                        .ok_or_else(|| fault("no such element", "Element has no box"))
                };
                (read(0)?, read(1)?, read(2)?, read(3)?)
            } else {
                let el = b.node(id)?;
                let page = b.tab_mut()?.live()?;
                let frame = page
                    .frame_state(page.current_frame())
                    .ok_or_else(|| fault("no such frame", "Detached frame"))?;
                let (x, y, w, h) = agent::element_rect(frame, el)
                    .ok_or_else(|| fault("element not interactable", "Element has no box"))?;
                (f64::from(x), f64::from(y), f64::from(w), f64::from(h))
            };
            let center = |a: f64, size: f64, max: f64| {
                ((a.min(a + size).max(0.) + a.max(a + size).min(max)) / 2.).floor()
            };
            (center(x, w, width), center(y, h, height))
        }
    };
    let pos = (base.0 + offset.0, base.1 + offset.1);
    if !(0.0..=width).contains(&pos.0) || !(0.0..=height).contains(&pos.1) {
        return Err(fault(
            "move target out of bounds",
            "Requested coordinates lie outside the viewport",
        ));
    }
    Ok((pos.0 as f32, pos.1 as f32))
}

struct Motion<'a> {
    id: &'a str,
    duration: u64,
    start: (f32, f32),
    end: (f32, f32),
    operation: MotionKind,
}
enum MotionKind {
    Pointer(Pen),
    Wheel((i64, i64)),
}
impl Motion<'_> {
    fn sample(
        &self,
        b: &mut Browser,
        devices: &mut Devices,
        previous: u64,
        when: u64,
    ) -> Result<()> {
        let fraction = |time: u64| {
            if self.duration == 0 {
                1.
            } else {
                time.min(self.duration) as f64 / self.duration as f64
            }
        };
        let t = fraction(when);
        match self.operation {
            MotionKind::Pointer(pen) => {
                let source = devices.sources.get_mut(self.id).expect("pointer source");
                let lerp = |a: f32, z: f32| {
                    if t == 1. {
                        z
                    } else {
                        a + ((z - a) * t as f32).round()
                    }
                };
                let point = (
                    lerp(self.start.0, self.end.0),
                    lerp(self.start.1, self.end.1),
                );
                if source.point == point {
                    return Ok(());
                }
                source.point = point;
                if source.kind == Kind::Touch && source.pressed.is_empty() {
                    return Ok(());
                }
                devices.pointer(b, self.id, input::PointerPhase::Move, pen)
            }
            MotionKind::Wheel(total) => {
                let old = if self.duration == 0 {
                    0.
                } else {
                    fraction(previous)
                };
                let delta = |v: i64| (v as f64 * t).round() - (v as f64 * old).round();
                let d = (delta(total.0), delta(total.1));
                if d != (0., 0.) {
                    let page = b.tab_mut()?.live()?;
                    page.input_in(page.current_frame(), |cx| {
                        input::dispatch_wheel(cx, self.end, d, devices.modifiers());
                        Ok(())
                    })?;
                }
                Ok(())
            }
        }
    }
}

impl Inputs {
    pub(in crate::driver) fn classic(&mut self, b: &mut Browser, p: &V) -> Result<()> {
        self.perform(b, p, None)
    }
    pub(in crate::driver) fn release(&mut self, b: &mut Browser) -> Result<()> {
        let Some(mut devices) = self.0.remove(&b.current) else {
            return Ok(());
        };
        let pending = std::mem::take(&mut devices.cancel);
        for (id, item) in pending.into_iter().rev() {
            match item {
                Held::Key(key) => devices.key(b, &id, &key, false)?,
                Held::Button(button) => devices.button(b, &id, button, false, Pen::defaults())?,
            }
        }
        Ok(())
    }
    fn perform(&mut self, b: &mut Browser, p: &V, mut remote: Option<Remote<'_>>) -> Result<()> {
        let seq = parse(p, remote.is_some())?;
        self.0
            .retain(|tab, _| b.tabs.contains_key(tab) || b.popups.contains_key(tab));
        let devices = self.0.entry(b.current.clone()).or_default();
        for src in &seq {
            if devices
                .sources
                .get(src.id)
                .is_some_and(|old| old.kind != src.kind)
            {
                return Err(invalid("incompatible action source"));
            }
        }
        let count = seq
            .iter()
            .map(|s| s.actions.len())
            .max()
            .unwrap_or_default();
        let mut durations = vec![0; count];
        for s in &seq {
            for (total, step) in durations.iter_mut().zip(&s.actions) {
                *total = (*total).max(step.ticks())
            }
        }
        // Apply the session's command deadline once to the whole input
        // sequence. Sources in one tick share the longest duration.
        let limit = b.config.timeout_ms;
        if durations.iter().copied().fold(0u64, u64::saturating_add) > limit {
            return Err(fault(
                "timeout",
                "Input duration exceeds the browser's command timeout",
            ));
        }
        for s in &seq {
            if !devices.sources.contains_key(s.id) {
                let id = match s.kind {
                    Kind::Mouse => 1,
                    Kind::Pen | Kind::Touch => {
                        devices
                            .sources
                            .values()
                            .map(|v| v.id)
                            .max()
                            .unwrap_or(1)
                            .max(1)
                            + 1
                    }
                    _ => 0,
                };
                devices.sources.insert(
                    s.id.to_owned(),
                    Source {
                        kind: s.kind,
                        id,
                        point: (0., 0.),
                        pressed: Vec::new(),
                        click: None,
                    },
                );
            }
        }
        let started = Instant::now();
        for (i, ms) in durations.into_iter().enumerate() {
            if started.elapsed() > Duration::from_millis(limit) {
                return Err(fault("timeout", "Input sequence timed out"));
            }
            let tick = Instant::now();
            let mut motion = Vec::new();
            for source in &seq {
                let id = source.id;
                let Some(step) = source.actions.get(i).copied() else {
                    continue;
                };
                let moving = match step {
                    Action::Pause(_) => continue,
                    Action::Key { value, down } => {
                        devices.key(b, id, value, down)?;
                        continue;
                    }
                    Action::Button { button, down, pen } => {
                        devices.button(b, id, button, down, pen)?;
                        continue;
                    }
                    Action::Cancel => {
                        devices
                            .sources
                            .get_mut(id)
                            .expect("active pointer")
                            .pressed
                            .clear();
                        devices.cancel.retain(|(item, _)| item != id);
                        devices.pointer(b, id, input::PointerPhase::Cancel, Pen::defaults())?;
                        continue;
                    }
                    Action::Move {
                        point,
                        origin,
                        duration,
                        pen,
                    } => {
                        let start = devices.sources[id].point;
                        let end = resolve(b, &mut remote, origin, start, point)?;
                        Motion {
                            id,
                            start,
                            end,
                            duration: duration.unwrap_or(ms),
                            operation: MotionKind::Pointer(pen),
                        }
                    }
                    Action::Scroll {
                        point,
                        origin,
                        duration,
                        delta,
                    } => {
                        let start = (0., 0.);
                        let end = resolve(b, &mut remote, origin, start, point)?;
                        Motion {
                            id,
                            start,
                            end,
                            duration: duration.unwrap_or(ms),
                            operation: MotionKind::Wheel(delta),
                        }
                    }
                };
                if moving.duration == 0 {
                    moving.sample(b, devices, 0, 0)?
                } else {
                    motion.push(moving)
                }
            }
            let mut time = 0u64;
            while time < ms {
                let next = if motion.is_empty() {
                    ms
                } else {
                    ms.min(time + 16)
                };
                if let Some(wait) = Duration::from_millis(next).checked_sub(tick.elapsed()) {
                    std::thread::sleep(wait);
                }
                b.tab_mut()?.advance(next - time);
                for m in &motion {
                    if time < m.duration {
                        m.sample(b, devices, time, next)?
                    }
                }
                time = next;
            }
        }
        Ok(())
    }
}
impl Pen {
    fn defaults() -> Self {
        Self {
            width: 1.,
            height: 1.,
            pressure: None,
            tangential: 0.,
            twist: 0,
            tilt: (0, 0),
        }
    }
}

impl Connection {
    pub(super) fn input_command(
        &mut self,
        t: &mut crate::tools::Tools,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let id = string(p, "context")?;
        let active = view(views, id)?;
        let b = &mut t.browser;
        active.select(b)?;
        if method == "input.releaseActions" {
            t.webdriver.inputs.release(b)?;
        } else {
            t.webdriver.inputs.perform(b, p, Some((self, views, id)))?
        }
        Ok(serde_json::json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn input_payloads_are_validated_before_dispatch() {
        let bad = [
            json!({}),
            json!({"actions":null}),
            json!({"actions":[false]}),
            json!({"actions":[{"id":"n","type":"none","actions":[{"type":"pause","duration":-1}]}]}),
            json!({"actions":[{"id":"k","type":"key","actions":[{"type":"keyDown","value":"two"}]}]}),
            json!({"actions":[{"id":"m","type":"pointer","parameters":{},"actions":[{"type":"pointerDown","button":0,"pressure":2}]}]}),
            json!({"actions":[{"id":"m","type":"pointer","actions":[{"type":"pointerMove","x":0,"y":1,"tiltY":99}]}]}),
            json!({"actions":[{"id":"w","type":"wheel","actions":[{"type":"scroll","origin":"pointer","x":0,"y":0,"deltaX":1,"deltaY":0}]}]}),
        ];
        for v in bad {
            for bidi in [true, false] {
                let e = parse(&v, bidi).unwrap_err();
                assert_eq!(super::super::fault_code(&e), Some("invalid argument"));
            }
        }
        for key in ["a", "e\u{301}", "👩‍💻"] {
            let data = json!({"actions":[{"id":"letters","type":"key","actions":[{"type":"keyDown","value":key}]}]});
            assert!(parse(&data, true).is_ok())
        }
    }

    #[test]
    fn shifted_keys_use_the_same_physical_key() {
        assert_eq!(keyboard("1", true), ("!".into(), "Digit1".into(), 0, true));
        assert_eq!(
            keyboard("\u{e050}", false),
            ("Shift".into(), "ShiftRight".into(), 2, false)
        );
        assert_eq!(
            keyboard("\u{e01c}", false),
            ("2".into(), "Numpad2".into(), 3, true)
        );
    }

    fn with_page(run: impl FnOnce(&mut Browser, &mut Inputs) + Send + 'static) {
        std::thread::Builder::new().stack_size(crate::STACK).spawn(move||{
            let mut browser=Browser::new(false,false);
            browser.ensure_tab().unwrap();
            browser.goto("about:blank",Some("<!doctype html><style>body{margin:0;height:2500px}button{width:100px;height:50px}</style><button id=button>Open</button><input id=box>".into())).unwrap();
            run(&mut browser,&mut Inputs::default());
        }).unwrap().join().unwrap()
    }

    #[test]
    fn held_keys_repeat_and_release_in_reverse_order() {
        with_page(|b, devices| {
            b.tab_mut().unwrap().eval(r#"globalThis.seen=[];
                for(const type of ['keydown','keyup'])addEventListener(type,e=>seen.push([e.type,e.key,e.shiftKey,e.repeat,e.location]));
                document.querySelector('input').focus();true"#).unwrap();
            let initial = json!({"actions":[{"type":"key","id":"k","actions":[{"type":"keyDown","value":"\u{e008}"},{"type":"keyDown","value":"a"}]}]});
            devices.classic(b, &initial).unwrap();
            devices.classic(b,&json!({"actions":[{"type":"key","id":"k","actions":[{"type":"keyDown","value":"a"}]}]})).unwrap();
            devices.release(b).unwrap();
            devices.release(b).unwrap();
            assert_eq!(
                b.tab_mut()
                    .unwrap()
                    .eval("[seen,document.querySelector('input').value]")
                    .unwrap(),
                json!([
                    [
                        ["keydown", "Shift", true, false, 1],
                        ["keydown", "A", true, false, 0],
                        ["keydown", "A", true, true, 0],
                        ["keyup", "A", true, false, 0],
                        ["keyup", "Shift", false, false, 1]
                    ],
                    "AA"
                ])
            );
        });
    }

    #[test]
    fn pointer_ticks_and_cancelable_wheel_share_keyboard_state() {
        with_page(|b, devices| {
            b.tab_mut().unwrap().eval(r#"globalThis.seen=[];
                for(const type of ['pointerdown','pointerup','click','wheel'])addEventListener(type,e=>{
                  seen.push([type,e.clientX,e.shiftKey,e.buttons,e.deltaY||0]);if(type==='wheel')e.preventDefault();
                },{passive:false});true"#).unwrap();
            let payload = json!({"actions":[
                {"type":"key","id":"keys","actions":[{"type":"keyDown","value":"\u{e008}"},{"type":"pause"},{"type":"keyUp","value":"\u{e008}"}]},
                {"type":"pointer","id":"mouse","actions":[{"type":"pointerMove","x":30,"y":25},{"type":"pointerDown","button":0},{"type":"pointerUp","button":0}]}
            ]});
            devices.classic(b, &payload).unwrap();
            devices.classic(b,&json!({"actions":[{"type":"wheel","id":"w","actions":[{"type":"scroll","x":30,"y":25,"deltaX":0,"deltaY":140}]}]})).unwrap();
            assert_eq!(
                b.tab_mut().unwrap().eval("[seen,scrollY]").unwrap(),
                json!([
                    [
                        ["pointerdown", 30, true, 1, 0],
                        ["pointerup", 30, false, 0, 0],
                        ["click", 30, false, 0, 0],
                        ["wheel", 30, false, 0, 140]
                    ],
                    0
                ])
            );
        })
    }
}
