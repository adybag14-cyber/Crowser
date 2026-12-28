//! In-memory automation permissions. No operating system clipboard or
//! location provider is opened. A context owns grants and clipboard text.
//! Each target in it has its own emulated position.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Grants {
    origins: HashMap<String, HashMap<String, &'static str>>,
    clipboard: String,
}

#[derive(Clone, Default)]
pub struct Permissions(Arc<Mutex<Grants>>);

impl std::fmt::Debug for Permissions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Permissions(..)")
    }
}

impl Permissions {
    pub fn reset(&self) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .origins
            .clear();
    }

    pub fn replace(&self, origin: String, granted: &[&str]) {
        let rules = ["geolocation", "clipboard-read", "clipboard-write"]
            .into_iter()
            .map(|name| {
                (
                    name.to_string(),
                    if granted.contains(&name) {
                        "granted"
                    } else {
                        "denied"
                    },
                )
            })
            .collect();
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .origins
            .insert(origin, rules);
    }

    pub fn set(&self, origin: String, names: &[&str], setting: &'static str) {
        let mut data = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let rules = data.origins.entry(origin).or_default();
        for &name in names {
            rules.insert(name.to_string(), setting);
        }
    }

    pub fn for_target(&self) -> PagePermissions {
        PagePermissions {
            grants: self.clone(),
            position: Default::default(),
        }
    }
}

impl Grants {
    fn state(&self, origin: &str, name: &str) -> &'static str {
        self.origins
            .get(origin)
            .and_then(|m| m.get(name))
            .or_else(|| self.origins.get("*").and_then(|m| m.get(name)))
            .copied()
            .unwrap_or("prompt")
    }
}

#[derive(Clone, Debug)]
pub struct PagePermissions {
    grants: Permissions,
    position: Arc<Mutex<Option<[f64; 3]>>>,
}

impl PagePermissions {
    pub fn set_position(&self, position: Option<[f64; 3]>) {
        *self.position.lock().unwrap_or_else(|e| e.into_inner()) = position;
    }
    pub fn state(&self, origin: &str, name: &str) -> &'static str {
        self.grants
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .state(origin, name)
    }
    pub fn position(&self, origin: &str) -> Option<[f64; 3]> {
        if self.state(origin, "geolocation") != "granted" {
            return None;
        }
        *self.position.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn read_text(&self, origin: &str) -> Option<String> {
        let data = self.grants.0.lock().unwrap_or_else(|e| e.into_inner());
        (data.state(origin, "clipboard-read") == "granted").then(|| data.clipboard.clone())
    }
    pub fn write_text(&self, origin: &str, text: String) -> bool {
        let mut data = self.grants.0.lock().unwrap_or_else(|e| e.into_inner());
        if data.state(origin, "clipboard-write") != "granted" || text.len() > 4 * 1024 * 1024 {
            return false;
        }
        data.clipboard = text;
        true
    }
}
