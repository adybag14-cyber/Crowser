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

// The Date host hook consumes TZDB names. The fixed-offset Etc/GMT
// entries use POSIX signs, the opposite of an ISO 8601 UTC offset.
fn fixed_zone(s: &str) -> Option<String> {
    let [
        sign @ (b'+' | b'-'),
        a @ b'0'..=b'9',
        b @ b'0'..=b'9',
        b':',
        b'0',
        b'0',
    ] = *s.as_bytes()
    else {
        return None;
    };
    let hours = i16::from((a - b'0') * 10 + (b - b'0'));
    let east = if sign == b'+' { hours } else { -hours };
    if east == 0 {
        Some("Etc/GMT".into())
    } else {
        (-12..=14)
            .contains(&east)
            .then(|| format!("Etc/GMT{:+}", -east))
    }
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

fn per_frame(key: &str) -> bool {
    matches!(
        key,
        "maxTouchPoints"
            | "screenOrientation"
            | "features"
            | "theme"
            | "clientHints"
            | "screenArea"
            | "timezone"
            | "geolocation"
            | "locale"
    )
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
        for v in views
            .iter()
            .filter(|v| scope.applies(v) && (v.frame.0 == 0 || per_frame(key)))
        {
            self.apply(b, v, key)?;
        }
        Ok(json!({}))
    }
    /// Header overrides compose per field, from widest to narrowest scope.
    /// Clearing a scope reveals the values still set in enclosing scopes.
    pub(super) fn headers(&self, v: &View) -> BTreeMap<String, String> {
        let mut result = BTreeMap::new();
        if let Some(locale) = self.get(v, "locale").as_str() {
            result.insert("accept-language".into(), locale.into());
        }
        let hints = self.get(v, "clientHints");
        // Only send the low entropy UA hints by default. Other hints
        // require an opt-in from the server.
        let quote = |value: &str| {
            value
                .bytes()
                .all(|c| (0x20..=0x7e).contains(&c))
                .then(|| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")))
        };
        if let Some(brands) = hints["brands"].as_array()
            && let Some(list) = brands
                .iter()
                .map(|item| {
                    Some(format!(
                        "{};v={}",
                        quote(item["brand"].as_str()?)?,
                        quote(item["version"].as_str()?)?
                    ))
                })
                .collect::<Option<Vec<_>>>()
        {
            result.insert("sec-ch-ua".into(), list.join(", "));
        }
        if let Some(mobile) = hints["mobile"].as_bool() {
            result.insert(
                "sec-ch-ua-mobile".into(),
                if mobile { "?1" } else { "?0" }.into(),
            );
        }
        if let Some(platform) = hints["platform"].as_str().and_then(quote) {
            result.insert("sec-ch-ua-platform".into(), platform);
        }
        for scope in [
            Some(&self.global),
            self.users.get(&v.user),
            self.tabs.get(&v.tab),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(fields) = scope.get("headers").and_then(V::as_object) {
                for (name, value) in fields {
                    if let Some(text) = value.as_str() {
                        result.insert(name.to_ascii_lowercase(), text.to_owned());
                    }
                }
            }
        }
        result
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
        b.config.headers.extend(self.headers(v));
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
                if v.frame.0 == 0 || per_frame(key) {
                    let _ = self.apply(b, v, key);
                }
            }
        }
    }
    fn apply(&self, b: &mut Browser, v: &View, key: &str) -> Result<()> {
        let val = self.get(v, key);
        let device = b.devices.entry(v.tab.clone()).or_insert_with(|| json!({}));
        let tab = b.tabs.get_mut(&v.tab).ok_or_else(|| no_context(&v.id))?;
        let log = tab.options.net.inspection.clone();
        let page = tab.live()?;
        // The override belongs to the top-level context, but each frame
        // has its own Navigator and Screen. Restore the inspector selection
        // even if a page's own property descriptor rejects the update.
        if per_frame(key) {
            let source = if key == "geolocation" {
                format!("({})({})", include_str!("geolocation.js"), val)
            } else if matches!(key, "timezone" | "locale") {
                if key == "timezone" {
                    device["timezoneId"] = val.clone();
                } else {
                    device["locale"] = val.clone();
                    device["acceptLanguage"] = val.as_str().unwrap_or(&b.config.language).into();
                }
                let mut source = crate::page::device_patch_script(device);
                let locale = self.get(v, "locale");
                let offset = self
                    .get(v, "timezone")
                    .as_str()
                    .filter(|s| fixed_zone(s).is_some());
                source.push_str(&format!(
                    ";({})({locale},{})",
                    include_str!("locale.js"),
                    json!(offset)
                ));
                source
            } else if matches!(key, "features" | "theme") {
                let mut features = self.get(v, "features").clone();
                if let Some(theme) = self.get(v, "theme").as_str() {
                    features["prefers-color-scheme"] = theme.into();
                }
                format!("({})(\"features\",{})", include_str!("media.js"), features)
            } else if key == "screenArea" {
                let dimensions = if val.is_null() {
                    json!({"width":b.config.width,"height":b.config.height})
                } else {
                    val.clone()
                };
                format!(
                    "({})({},{})",
                    include_str!("media.js"),
                    json!(key),
                    dimensions
                )
            } else if key == "clientHints" {
                format!("({})({},{})", include_str!("media.js"), json!(key), val)
            } else if key == "maxTouchPoints" {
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
            let result = (|| {
                match key {
                    "timezone" => {
                        let name = val.as_str().and_then(fixed_zone);
                        page.set_time_zone(name.as_deref().or_else(|| val.as_str()))
                            .map_err(|_| invalid(key))?;
                    }
                    "locale" => {
                        // The current page may have been loaded under the
                        // previous override. Its languages are not the
                        // session defaults when the override is cleared.
                        let fallback = b
                            .config
                            .language
                            .split([',', ';'])
                            .next()
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        page.set_locale(val.as_str().or(fallback))
                            .map_err(|_| invalid(key))?;
                    }
                    _ => {}
                }
                page.eval(&source).map_err(crate::page::script_error)?;
                if key == "geolocation" {
                    page.position_changed().map_err(crate::page::script_error)?;
                }
                Ok::<_, anyhow::Error>(())
            })();
            let _ = page.select_inspector_frame(previous);
            result?;
            return Ok(());
        }
        match key {
            "userAgent" => {
                device["userAgent"] = val.as_str().unwrap_or(&b.config.user_agent).into()
            }
            "networkConditions" => {
                let offline = val["type"] == "offline";
                device["networkOffline"] = offline.into();
                device["online"] = (!offline).into();
                if let Some(log) = log {
                    log.set_offline(offline);
                }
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
    fn fixed_zone_has_posix_sign_and_no_dst() {
        assert_eq!(fixed_zone("+05:00").as_deref(), Some("Etc/GMT-5"));
        assert_eq!(fixed_zone("-12:00").as_deref(), Some("Etc/GMT+12"));
        assert_eq!(fixed_zone("+00:00").as_deref(), Some("Etc/GMT"));
        for zone in ["-14:00", "+00:15", "19:00", "Europe/London"] {
            assert_eq!(fixed_zone(zone), None);
        }
    }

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
