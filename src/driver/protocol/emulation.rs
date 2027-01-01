//! Scope overrides by top-level browsing context, user, or session.
use super::*;

#[derive(Clone, Default)]
pub(super) enum Scope {
    #[default]
    Global,
    Tabs(BTreeSet<String>),
    Users(BTreeSet<String>),
}

impl Scope {
    pub(super) fn parse(b: &Browser, p: &V, views: &[View]) -> Result<Self> {
        match (p.get("contexts"), p.get("userContexts")) {
            (Some(_), Some(_)) => Err(invalid("scope")),
            (Some(_), None) => {
                let ids = strings(p, "contexts")?;
                for id in &ids {
                    if view(views, id)?.parent.is_some() {
                        return Err(invalid("top-level context"));
                    }
                }
                Ok(Self::Tabs(ids))
            }
            (None, Some(_)) => {
                let users = strings(p, "userContexts")?;
                for id in &users {
                    user(b, id)?;
                }
                Ok(Self::Users(users))
            }
            _ => Ok(Self::Global),
        }
    }
    pub(super) fn applies(&self, v: &View) -> bool {
        match self {
            Self::Global => true,
            Self::Tabs(ids) => ids.contains(&v.tab),
            Self::Users(ids) => ids.contains(&v.user),
        }
    }
}

type Values = BTreeMap<&'static str, V>;
#[derive(Default)]
pub(super) struct Settings {
    global: Values,
    tabs: BTreeMap<String, Values>,
    users: BTreeMap<String, Values>,
}

fn check_features(v: &V) -> Result<()> {
    for (key, value) in v.as_object().ok_or_else(|| invalid("features"))? {
        if value.is_null() {
            continue;
        }
        let options = match key.as_str() {
            "color"
            | "color-index"
            | "monochrome"
            | "horizontal-viewport-segments"
            | "vertical-viewport-segments" => {
                uint(value, key)?;
                continue;
            }
            "grid" if uint(value, key)? <= 1 => continue,
            "any-hover" | "hover" => "none hover",
            "any-pointer" | "pointer" => "none fine coarse",
            "color-gamut" | "video-color-gamut" => "srgb p3 rec2020",
            "display-mode" => {
                "fullscreen standalone minimal-ui browser picture-in-picture window-controls-overlay"
            }
            "dynamic-range" | "video-dynamic-range" => "standard high",
            "environment-blending" => "opaque additive subtractive",
            "forced-colors" => "none active",
            "inverted-colors" => "none inverted",
            "nav-controls" => "none back",
            "overflow-block" => "none scroll paged optional-paged",
            "overflow-inline" => "none scroll",
            "prefers-color-scheme" => "light dark",
            "prefers-contrast" => "no-preference less more custom",
            "prefers-reduced-data" | "prefers-reduced-motion" | "prefers-reduced-transparency" => {
                "no-preference reduce"
            }
            "scan" => "interlace progressive",
            "scripting" => "initial-only enabled none",
            "update" => "none slow fast",
            _ => return Err(invalid("media feature")),
        };
        if !options.split_whitespace().any(|s| value == s) {
            return Err(invalid(key));
        }
    }
    Ok(())
}

fn geolocation(p: &V) -> Result<V> {
    let c = match (p.get("coordinates"), p.get("error")) {
        (Some(V::Null), None) => return Ok(V::Null),
        (Some(c), None) => c,
        (None, Some(e)) if e["type"] == "positionUnavailable" => return Ok(e.clone()),
        _ => return Err(invalid("coordinates or error")),
    };
    for (k, limit) in [("latitude", 90.), ("longitude", 180.)] {
        if !c[k].as_f64().is_some_and(|n| n.abs() <= limit) {
            return Err(invalid(k));
        }
    }
    for k in [
        "accuracy",
        "altitude",
        "altitudeAccuracy",
        "heading",
        "speed",
    ] {
        if let Some(value) = c.get(k) {
            if value.is_null() && k != "accuracy" {
                continue;
            }
            let n = value.as_f64().ok_or_else(|| invalid(k))?;
            if k != "altitude" && n < 0.
                || k == "heading" && n >= 360.
                || k == "altitudeAccuracy" && !c["altitude"].is_number()
            {
                return Err(invalid(k));
            }
        }
    }
    Ok(c.clone())
}

fn validated(method: &str, p: &V) -> Result<(&'static str, V)> {
    let key = match method {
        "emulation.setGeolocationOverride" => return Ok(("geolocation", geolocation(p)?)),
        "emulation.setForcedColorsModeThemeOverride" => "theme",
        "emulation.setLocaleOverride" => "locale",
        "emulation.setTimezoneOverride" => "timezone",
        "emulation.setUserAgentOverride" => "userAgent",
        "userAgentClientHints.setClientHintsOverride" => "clientHints",
        "emulation.setTouchOverride" => "maxTouchPoints",
        "emulation.setScreenSettingsOverride" => "screenArea",
        "emulation.setScreenOrientationOverride" => "screenOrientation",
        "emulation.setScriptingEnabled" => "enabled",
        "emulation.setNetworkConditions" => "networkConditions",
        "emulation.setScrollbarTypeOverride" => "scrollbarType",
        "emulation.setTextLayoutModeOverride" => "textLayoutMode",
        "emulation.setViewportMetaOverride" => "viewportMeta",
        "emulation.setMediaFeaturesOverride" => "features",
        _ => return Err(fault("unknown command", method)),
    };
    let v = p.get(key).ok_or_else(|| invalid(key))?;
    if !v.is_null() {
        match key {
            "clientHints" => {
                if !v.is_object() {
                    return Err(invalid(key));
                }
                for field in ["brands", "fullVersionList"] {
                    if v.get(field).is_some() {
                        for entry in list(v, field)? {
                            string(entry, "brand")?;
                            string(entry, "version")?;
                        }
                    }
                }
                for field in [
                    "model",
                    "architecture",
                    "platform",
                    "bitness",
                    "platformVersion",
                ] {
                    optional(v, field)?;
                }
                for field in ["mobile", "wow64"] {
                    flag(v, field, false)?;
                }
            }
            "maxTouchPoints" => return Ok(("maxTouchPoints", uint(v, key)?.into())),
            "userAgent" => {
                if string(p, key)?.contains(['\r', '\n', '\0']) {
                    return Err(invalid(key));
                }
            }
            "locale" | "timezone" => {
                let s = string(p, key)?;
                if s.is_empty() || !s.is_ascii() || key == "locale" && s.contains('_') || s == "Z" {
                    return Err(invalid(key));
                }
                let mut cx = boa_engine::Context::default();
                if key == "locale" {
                    cx.set_default_locale(Some(s))
                } else {
                    cx.set_default_time_zone(Some(s))
                }
                .map_err(|_| invalid(key))?;
            }
            "screenArea" => {
                let width = uint(&v["width"], "width")?;
                let height = uint(&v["height"], "height")?;
                return Ok(("screenArea", json!({"width":width,"height":height})));
            }
            "screenOrientation"
                if matches!(v["natural"].as_str(), Some("portrait" | "landscape"))
                    && matches!(
                        v["type"].as_str(),
                        Some(
                            "portrait-primary"
                                | "portrait-secondary"
                                | "landscape-primary"
                                | "landscape-secondary"
                        )
                    ) => {}
            "theme" if matches!(v.as_str(), Some("light" | "dark")) => {}
            "enabled" if v == false => {}
            "viewportMeta" if v == true => {}
            "networkConditions" if v["type"] == "offline" => {}
            "scrollbarType" if matches!(v.as_str(), Some("classic" | "overlay")) => {}
            "textLayoutMode" if matches!(v.as_str(), Some("mobile" | "desktop")) => {}
            "features" => check_features(v)?,
            _ => return Err(invalid(key)),
        }
    }
    Ok((key, v.clone()))
}

impl Settings {
    pub(super) fn remove_user(&mut self, id: &str) {
        self.users.remove(id);
    }
    pub(super) fn store(&mut self, scope: &Scope, key: &'static str, value: V) {
        let update = |map: &mut Values| {
            if value.is_null() {
                map.remove(key);
            } else {
                map.insert(key, value.clone());
            }
        };
        match scope {
            Scope::Global => update(&mut self.global),
            Scope::Users(ids) => {
                for id in ids {
                    update(self.users.entry(id.clone()).or_default());
                }
            }
            Scope::Tabs(ids) => {
                for id in ids {
                    update(self.tabs.entry(id.clone()).or_default());
                }
            }
        }
    }
    pub(super) fn get(&self, v: &View, key: &str) -> &V {
        self.tabs
            .get(&v.tab)
            .and_then(|m| m.get(key))
            .or_else(|| self.users.get(&v.user).and_then(|m| m.get(key)))
            .or_else(|| self.global.get(key))
            .unwrap_or(&V::Null)
    }
    pub(super) fn command(
        &mut self,
        b: &mut Browser,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let (key, value) = validated(method, p)?;
        let scope = Scope::parse(b, p, views)?;
        if key == "enabled" && matches!(scope, Scope::Global) {
            return Err(invalid("scripting scope"));
        }
        self.store(&scope, key, value);
        for v in views.iter().filter(|v| {
            scope.applies(v)
                && (v.frame.0 == 0 || matches!(key, "maxTouchPoints" | "screenOrientation"))
        }) {
            self.apply(b, v, key)?;
        }
        Ok(json!({}))
    }
    pub(super) fn navigation(&self, b: &mut Browser, v: &View) {
        if self.get(v, "enabled") == false {
            b.config.javascript = false;
        }
        let features = self.get(v, "features");
        if let Some(s) = self
            .get(v, "theme")
            .as_str()
            .or_else(|| features["prefers-color-scheme"].as_str())
        {
            b.config.dark = s == "dark";
        }
        if let Some(s) = features["prefers-reduced-motion"].as_str() {
            b.config.reduced_motion = s == "reduce";
        }
        if let Some(headers) = self.get(v, "headers").as_object() {
            for (name, value) in headers {
                if let Some(s) = value.as_str() {
                    b.config.headers.insert(name.clone(), s.to_owned());
                }
            }
        }
    }
    pub(super) fn refresh(&mut self, b: &mut Browser, old: &[View], new: &[View]) {
        self.tabs.retain(|id, _| b.tabs.contains_key(id));
        for v in new
            .iter()
            .filter(|v| !old.iter().any(|o| o.id == v.id && o.epoch == v.epoch))
        {
            let keys: BTreeSet<_> = self
                .global
                .keys()
                .chain(self.users.get(&v.user).into_iter().flat_map(Values::keys))
                .chain(self.tabs.get(&v.tab).into_iter().flat_map(Values::keys))
                .copied()
                .collect();
            for key in keys {
                if v.frame.0 == 0 || matches!(key, "maxTouchPoints" | "screenOrientation") {
                    let _ = self.apply(b, v, key);
                }
            }
        }
    }
    fn apply(&self, b: &mut Browser, v: &View, key: &str) -> Result<()> {
        let val = self.get(v, key);
        let device = b.devices.entry(v.tab.clone()).or_insert_with(|| json!({}));
        let tab = b.tabs.get_mut(&v.tab).ok_or_else(|| no_context(&v.id))?;
        let permissions = tab.options.page.permissions.clone();
        let log = tab.options.net.inspection.clone();
        let page = tab.live()?;
        // The override belongs to the top-level context, but each frame
        // has its own Navigator and Screen. Restore the inspector selection
        // even if a page's own property descriptor rejects the update.
        if matches!(key, "maxTouchPoints" | "screenOrientation") {
            let source = if key == "maxTouchPoints" {
                let points = val.as_u64().unwrap_or(0);
                device["touches"] = points.into();
                format!(
                    "Reflect.defineProperty(navigator,'maxTouchPoints',{{configurable:true,value:{points}}})"
                )
            } else {
                format!(
                    "({})(\"screenOrientation\",{})",
                    include_str!("media.js"),
                    val
                )
            };
            let previous = page.current_frame();
            page.select_inspector_frame(v.frame)
                .map_err(|_| no_context(&v.id))?;
            let result = page.eval(&source);
            let _ = page.select_inspector_frame(previous);
            result.map_err(crate::page::script_error)?;
            return Ok(());
        }
        match key {
            "locale" => {
                page.set_locale(val.as_str()).map_err(|_| invalid(key))?;
                device["locale"] = val.clone();
                device["acceptLanguage"] = val.as_str().unwrap_or(&b.config.language).into();
            }
            "timezone" => {
                page.set_time_zone(val.as_str()).map_err(|_| invalid(key))?;
                device["timezoneId"] = val.clone();
            }
            "userAgent" => {
                device["userAgent"] = val.as_str().unwrap_or(&b.config.user_agent).into()
            }
            "screenArea" => {
                device["screenWidth"] = val["width"]
                    .as_u64()
                    .unwrap_or(b.config.width.into())
                    .into();
                device["screenHeight"] = val["height"]
                    .as_u64()
                    .unwrap_or(b.config.height.into())
                    .into();
            }
            "networkConditions" => {
                let offline = val["type"] == "offline";
                device["networkOffline"] = offline.into();
                device["online"] = (!offline).into();
                if let Some(log) = log {
                    log.set_offline(offline);
                }
            }
            "geolocation" => {
                if let Some(perms) = permissions {
                    perms.set_position(val["latitude"].as_f64().map(|lat| {
                        [
                            lat,
                            val["longitude"].as_f64().unwrap(),
                            val["accuracy"].as_f64().unwrap_or(1.),
                        ]
                    }));
                    page.position_changed().map_err(crate::page::script_error)?;
                }
                return Ok(());
            }
            "features" | "theme" => {
                let mut features = self.get(v, "features").clone();
                if let Some(theme) = self.get(v, "theme").as_str() {
                    features["prefers-color-scheme"] = theme.into();
                }
                let script = format!("({})(\"features\",{})", include_str!("media.js"), features);
                page.eval(&script).map_err(crate::page::script_error)?;
                return Ok(());
            }
            "clientHints" => {
                let script = format!("({})({},{})", include_str!("media.js"), json!(key), val);
                page.eval(&script).map_err(crate::page::script_error)?;
                return Ok(());
            }
            _ => return Ok(()),
        }
        page.eval(&crate::page::device_patch_script(device))
            .map_err(crate::page::script_error)?;
        Ok(())
    }
}

pub(in crate::driver) fn permission(b: &Browser, p: &V) -> Result<V> {
    let name = string(&p["descriptor"], "name")?;
    if !matches!(
        name,
        "geolocation"
            | "clipboard-read"
            | "clipboard-write"
            | "notifications"
            | "camera"
            | "microphone"
    ) {
        return Err(invalid("descriptor"));
    }
    let state = match string(p, "state")? {
        "granted" => "granted",
        "denied" => "denied",
        "prompt" => "prompt",
        _ => return Err(invalid("state")),
    };
    let origin = url::Url::parse(string(p, "origin")?)
        .map_err(|_| invalid("origin"))?
        .origin()
        .ascii_serialization();
    if origin == "null" {
        return Err(invalid("origin"));
    }
    let group = user(b, optional(p, "userContext")?.unwrap_or("default"))?;
    b.contexts[group].permissions.set(origin, &[name], state);
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_are_atomic() {
        for c in [
            json!({"latitude":90.1,"longitude":0}),
            json!({"latitude":0,"longitude":false}),
            json!({"latitude":0,"longitude":0,"altitudeAccuracy":1}),
        ] {
            assert!(geolocation(&json!({"coordinates":c})).is_err());
        }
        assert!(
            geolocation(&json!({"coordinates":{"latitude":-90,"longitude":180,"altitude":-20}}))
                .is_ok()
        );
    }
}
