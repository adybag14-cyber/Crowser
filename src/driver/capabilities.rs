//! WebDriver Classic capability negotiation and atomic timeout updates.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value as V, json};

type Fields = Map<String, V>;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

pub(super) fn timeouts(current: &V, input: &V) -> Result<V> {
    let mut next = current.clone();
    for (name, value) in input.as_object().context("Timeouts must be an object")? {
        if !matches!(name.as_str(), "implicit" | "pageLoad" | "script") {
            continue;
        }
        if value.is_null() {
            next[name] = V::Null;
            continue;
        }
        let number = value
            .as_f64()
            .context("Timeout must be an integer or null")?;
        ensure!(
            (0.0..=MAX_SAFE_INTEGER as f64).contains(&number) && number.fract() == 0.0,
            "Timeout outside the safe integer range"
        );
        next[name] = V::from(number as u64);
    }
    Ok(next)
}

fn valid_proxy_host(s: &str) -> bool {
    if s.is_empty()
        || s.ends_with(':')
        || s.contains("://")
        || s.bytes()
            .any(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'?' | b'#' | b'@'))
    {
        return false;
    }
    url::Url::parse(&format!("http://{s}")).is_ok_and(|u| {
        u.host().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.path() == "/"
            && u.query().is_none()
            && u.fragment().is_none()
    })
}

pub(super) fn validate(input: &V) -> Result<Fields> {
    let mut fields = Fields::new();
    for (name, value) in input
        .as_object()
        .context("Expected a capabilities object")?
    {
        if value.is_null() {
            continue;
        }
        match name.as_str() {
            "browserName" | "browserVersion" | "platformName" => {
                ensure!(value.is_string(), "{name} requires a string");
            }
            "acceptInsecureCerts"
            | "strictFileInteractability"
            | "setWindowRect"
            | "webSocketUrl" => {
                ensure!(value.is_boolean(), "{name} requires a boolean");
            }
            "pageLoadStrategy" => ensure!(
                matches!(value.as_str(), Some("normal" | "eager" | "none")),
                "Invalid page load strategy"
            ),
            "timeouts" => {
                ensure!(
                    value.as_object().is_some_and(|values| values
                        .keys()
                        .all(|k| matches!(k.as_str(), "pageLoad" | "script" | "implicit"))),
                    "Invalid timeout capability"
                );
                fields.insert(name.clone(), timeouts(&json!({}), value)?);
                continue;
            }
            "unhandledPromptBehavior" => {
                let valid = |s: &V| {
                    matches!(
                        s.as_str(),
                        Some(
                            "accept"
                                | "dismiss"
                                | "accept and notify"
                                | "dismiss and notify"
                                | "ignore"
                        )
                    )
                };
                if let Some(handlers) = value.as_object() {
                    for (kind, handler) in handlers {
                        ensure!(
                            matches!(
                                kind.as_str(),
                                "alert"
                                    | "confirm"
                                    | "prompt"
                                    | "beforeUnload"
                                    | "default"
                                    | "file"
                            ) && valid(handler),
                            "Invalid prompt handler"
                        );
                    }
                } else {
                    ensure!(valid(value), "Invalid prompt behavior");
                }
            }
            "proxy" => {
                let proxy = value.as_object().context("Expected a proxy object")?;
                ensure!(
                    matches!(
                        value["proxyType"].as_str(),
                        Some("direct" | "system" | "manual" | "pac" | "autodetect")
                    ),
                    "Invalid proxy type"
                );
                for (key, setting) in proxy {
                    let valid = match key.as_str() {
                        "httpProxy" | "sslProxy" | "socksProxy" => {
                            value["proxyType"] == "manual"
                                && setting.as_str().is_some_and(valid_proxy_host)
                        }
                        "socksVersion" => {
                            value["proxyType"] == "manual"
                                && setting.as_u64().is_some_and(|v| v <= 255)
                        }
                        "proxyAutoconfigUrl" => {
                            value["proxyType"] == "pac"
                                && setting
                                    .as_str()
                                    .is_some_and(|s| !s.is_empty() && url::Url::parse(s).is_ok())
                        }
                        "noProxy" => {
                            value["proxyType"] == "manual"
                                && setting
                                    .as_array()
                                    .is_some_and(|a| a.iter().all(V::is_string))
                        }
                        "proxyType" => true,
                        _ => false,
                    };
                    ensure!(valid, "Invalid proxy capability {key}");
                }
                ensure!(
                    !proxy.contains_key("socksProxy") || proxy.contains_key("socksVersion"),
                    "SOCKS version is required"
                );
                ensure!(
                    !proxy.contains_key("socksVersion") || proxy.contains_key("socksProxy"),
                    "SOCKS proxy is required"
                );
                ensure!(
                    value["proxyType"] != "pac" || proxy.contains_key("proxyAutoconfigUrl"),
                    "Proxy autoconfig URL is required"
                );
            }
            _ if name.contains(':') => {}
            _ => bail!("Unknown capability {name}"),
        }
        fields.insert(name.clone(), value.clone());
    }
    Ok(fields)
}

fn supports(request: &Fields) -> bool {
    request.iter().all(|(name, value)| match name.as_str() {
        // Selenium's ChromeOptions supplies a compatibility entry for Chrome.
        // The returned capabilities always identify the actual browser.
        "browserName" => {
            value == "crowser" || (value == "chrome" && request.contains_key("goog:chromeOptions"))
        }
        "browserVersion" => value == env!("CARGO_PKG_VERSION"),
        "platformName" => value == "any" || value == std::env::consts::OS,
        "acceptInsecureCerts" => value == false,
        "setWindowRect" => value == true,
        "proxy" => matches!(value["proxyType"].as_str(), Some("direct" | "system")),
        _ => true,
    })
}

/// A malformed request fails even when a previous candidate would have matched.
pub(super) fn negotiate(input: &V) -> Result<Option<V>> {
    let caps = input["capabilities"]
        .as_object()
        .context("A capabilities object is required")?;
    let required = caps
        .get("alwaysMatch")
        .map(validate)
        .transpose()?
        .unwrap_or_default();
    let default_choices = json!([{}]);
    let choices = caps
        .get("firstMatch")
        .unwrap_or(&default_choices)
        .as_array()
        .context("firstMatch must be an array")?;
    ensure!(!choices.is_empty(), "Empty firstMatch");
    let mut selected = None;
    for choice in choices {
        let mut merged = validate(choice)?;
        ensure!(
            merged.keys().all(|k| !required.contains_key(k)),
            "Overlapping capability"
        );
        if selected.is_none() {
            merged.extend(required.clone());
            if supports(&merged) {
                selected = Some(merged);
            }
        }
    }
    let Some(selected) = selected else {
        return Ok(None);
    };
    let mut caps = json!({
        "browserName": "crowser", "browserVersion": env!("CARGO_PKG_VERSION"),
        "platformName": std::env::consts::OS, "userAgent": crate::job::UA, "acceptInsecureCerts": false,
        "pageLoadStrategy": "normal", "setWindowRect": true, "strictFileInteractability": false,
        "proxy": {}, "timeouts": {"implicit": 0, "pageLoad": 300000, "script": 30000},
        "unhandledPromptBehavior": "dismiss and notify"
    });
    for (name, value) in selected {
        match name.as_str() {
            "timeouts" => caps["timeouts"] = timeouts(&caps["timeouts"], &value)?,
            "pageLoadStrategy"
            | "unhandledPromptBehavior"
            | "proxy"
            | "strictFileInteractability" => caps[name] = value,
            "webSocketUrl" if value == true => caps[name] = V::Bool(true),
            _ => {}
        }
    }
    Ok(Some(caps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_all_choices_and_preserve_the_first_compatible_match() {
        let mut input = json!({"capabilities":{"alwaysMatch":{"browserName":"crowser"},
           "firstMatch":[{"platformName":"missing"},{"timeouts":{"script":null}},{}]}});
        let result = negotiate(&input).unwrap().unwrap();
        assert_eq!(
            result["timeouts"],
            json!({"script":null,"pageLoad":300000,"implicit":0})
        );
        input["capabilities"]["firstMatch"][2] = json!({"pageLoadStrategy":"later"});
        assert!(negotiate(&input).is_err());
        input["capabilities"]["firstMatch"][2] = json!({"browserName":"crowser"});
        assert!(negotiate(&input).is_err());
        input["capabilities"]["firstMatch"] = json!([{"platformName":"missing"}]);
        assert!(negotiate(&input).unwrap().is_none());
    }

    #[test]
    fn timeout_validation_is_atomic_and_keeps_null_and_safe_integer_values() {
        let t = json!({"script":2,"pageLoad":10,"implicit":3});
        for invalid in [
            json!(false),
            json!(-1),
            json!(0.25),
            json!(1_u64 << 53),
            json!("3"),
        ] {
            assert!(timeouts(&t, &json!({"implicit":4,"script":invalid})).is_err());
        }
        assert_eq!(
            timeouts(
                &t,
                &json!({"pageLoad":null,"script":MAX_SAFE_INTEGER,"extra":false})
            )
            .unwrap(),
            json!({"pageLoad":null,"script":MAX_SAFE_INTEGER,"implicit":3})
        );
    }

    #[test]
    fn proxy_validation_checks_host_port_socks_and_pac_rules() {
        assert!(validate(&json!({"proxy":{"proxyType":"manual","httpProxy":"127.0.0.1:80","sslProxy":"[::1]:443","socksProxy":"proxy.local:1080","socksVersion":5,"noProxy":["localhost"]}})).is_ok());
        assert!(validate(&json!({"proxy":{"proxyType":"pac","proxyAutoconfigUrl":"http://proxy.local/pac.js"}})).is_ok());
        for bad in [
            json!({"proxy":{"proxyType":"manual","httpProxy":"http://foo"}}),
            json!({"proxy":{"proxyType":"manual","httpProxy":"foo:-1"}}),
            json!({"proxy":{"proxyType":"manual","httpProxy":"foo:65536"}}),
            json!({"proxy":{"proxyType":"manual","httpProxy":"foo/test"}}),
            json!({"proxy":{"proxyType":"manual","sslProxy":"foo#42"}}),
            json!({"proxy":{"proxyType":"manual","sslProxy":"foo?bar=1"}}),
            json!({"proxy":{"proxyType":"manual","socksVersion":5}}),
            json!({"proxy":{"proxyType":"manual","socksProxy":"foo:1080"}}),
            json!({"proxy":{"proxyType":"pac"}}),
        ] {
            assert!(validate(&bad).is_err(), "expected invalid proxy: {bad}");
        }
    }
}
