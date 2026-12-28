//! Virtual window geometry and HTML's window-feature tokenization.
//! https://html.spec.whatwg.org/multipage/nav-history-apis.html#concept-window-open-features-tokenize
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Features {
    pub size: (u32, u32),
    pub origin: (i32, i32),
    pub popup: bool,
    pub explicit_size: bool,
    pub user_gesture: bool,
    pub noopener: bool,
    pub noreferrer: bool,
}

fn whitespace(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn separator(b: u8) -> bool {
    whitespace(b) || matches!(b, b',' | b'=')
}

fn tokens(text: &str) -> HashMap<String, String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut map = HashMap::new();
    while i < bytes.len() {
        while i < bytes.len() && separator(bytes[i]) {
            i += 1;
        }
        let name_at = i;
        while i < bytes.len() && !separator(bytes[i]) {
            i += 1;
        }
        if i == name_at {
            break;
        }
        let name = match text[name_at..i].to_ascii_lowercase().as_str() {
            "innerwidth" => "width",
            "innerheight" => "height",
            "screenx" => "left",
            "screeny" => "top",
            other => other,
        }
        .to_owned();
        while i < bytes.len() && whitespace(bytes[i]) {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            while i < bytes.len() && bytes[i] != b',' && separator(bytes[i]) {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && !separator(bytes[i]) {
                i += 1;
            }
            value = text[start..i].to_ascii_lowercase();
        }
        map.insert(name, value);
    }
    map
}

fn integer(value: &str) -> i32 {
    let bytes = value.as_bytes();
    let negative = bytes.first() == Some(&b'-');
    let skip = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut n = 0i32;
    for &b in &bytes[skip..] {
        if !b.is_ascii_digit() {
            break;
        }
        n = n.saturating_mul(10).saturating_add(i32::from(b - b'0'));
    }
    if negative { -n } else { n }
}

fn enabled(value: &str) -> bool {
    matches!(value, "" | "true" | "yes") || integer(value) != 0
}

impl Features {
    pub fn parse(text: &str, parent: (u32, u32)) -> Self {
        let mut map = tokens(text);
        let noreferrer = map.remove("noreferrer").as_deref().is_some_and(enabled);
        let noopener = map.remove("noopener").as_deref().is_some_and(enabled) || noreferrer;
        map.remove("attributionsrc");
        let check = |key: &str, default: bool| map.get(key).map_or(default, |s| enabled(s));
        let popup = if map.contains_key("popup") {
            check("popup", false)
        } else {
            !map.is_empty()
                && (!check("location", false) && !check("toolbar", false)
                    || !check("menubar", false)
                    || !check("resizable", true)
                    || !check("scrollbars", false)
                    || !check("status", false))
        };
        let number = |key: &str| map.get(key).map_or(0, |s| integer(s));
        let size = |key: &str, base: u32| match number(key) {
            0 => base,
            n => n.clamp(100, 8192) as u32,
        };
        Self {
            size: (size("width", parent.0), size("height", parent.1)),
            origin: (number("left").max(0), number("top").max(0)),
            popup,
            explicit_size: map.contains_key("width") || map.contains_key("height"),
            user_gesture: false,
            noopener,
            noreferrer,
        }
    }
}
