//! WebDriver storage uses the browser's cookie store. Explicit third-party
//! storage keys are isolated from the user's unpartitioned jar.
use super::*;
use catpaw_net::CookieJar;
use url::Url;

pub(super) fn attributes(cookie: &V) -> Result<()> {
    for key in ["name", "path", "domain"] {
        optional(cookie, key)?;
    }
    for key in ["secure", "httpOnly"] {
        flag(cookie, key, false)?;
    }
    if !matches!(
        optional(cookie, "sameSite")?,
        None | Some("strict" | "lax" | "none" | "default")
    ) {
        return Err(invalid("sameSite"));
    }
    Ok(())
}

fn criteria(filter: &V) -> Result<V> {
    let mut result = json!({});
    if !filter.is_object() {
        return Err(invalid("filter"));
    }
    attributes(filter)?;
    for key in ["name", "domain", "path", "secure", "httpOnly", "sameSite"] {
        if let Some(value) = filter.get(key) {
            result[key] = value.clone();
        }
    }
    for key in ["size", "expiry"] {
        if let Some(value) = filter.get(key) {
            result[key] = uint(value, key)?.into();
        }
    }
    if let Some(value) = filter.get("value") {
        result["value"] = wire_bytes(&bytes(value)?);
    }
    Ok(result)
}

fn prepare(c: &V) -> Result<(Url, String)> {
    attributes(c)?;
    let name = string(c, "name")?;
    let domain = string(c, "domain")?;
    let value = String::from_utf8(bytes(&c["value"])?).map_err(|_| invalid("cookie value"))?;
    let path = optional(c, "path")?.unwrap_or("/");
    let expiry = c.get("expiry").map(|n| uint(n, "expiry")).transpose()?;
    let failed = || fault("unable to set cookie", "Cookie rejected by store");
    if domain.contains(['/', '?', '#', '@', '\\'])
        || name.contains('=')
        || [name, domain, &value, path]
            .iter()
            .any(|s| s.contains([';', '\n', '\r', '\0']))
    {
        return Err(failed());
    }
    let host = domain.strip_prefix('.').unwrap_or(domain);
    let url = Url::parse(&format!("https://{host}/")).map_err(|_| failed())?;
    if url.port().is_some() || url.host_str().is_none() {
        return Err(failed());
    }
    let mut raw = format!("{name}={value}; Path={path}");
    if domain.starts_with('.') {
        raw.push_str(&format!("; Domain={host}"));
    }
    if c["secure"] == true {
        raw.push_str("; Secure");
    }
    if c["httpOnly"] == true {
        raw.push_str("; HttpOnly");
    }
    if let Some(site) = optional(c, "sameSite")?.filter(|s| *s != "default") {
        raw.push_str(&format!("; SameSite={site}"));
    }
    if let Some(expiry) = expiry {
        let age =
            (expiry as i64 - time::OffsetDateTime::now_utc().unix_timestamp()).min(400 * 86400);
        raw.push_str(&format!("; Max-Age={}", age.max(0)));
    }
    Ok((url, raw))
}

fn verify(jar: &CookieJar, c: &V, url: &Url) -> Result<()> {
    let name = string(c, "name")?;
    let host = url.host_str().ok_or_else(|| invalid("domain"))?;
    let path = optional(c, "path")?.unwrap_or("/");
    let value = bytes(&c["value"])?;
    if let Some(n) = c.get("expiry")
        && uint(n, "expiry")? as i64 <= time::OffsetDateTime::now_utc().unix_timestamp()
    {
        return Ok(());
    }
    if !jar.entries().iter().any(|e| {
        e.name == name
            && e.value.as_bytes() == value
            && e.path == path
            && e.domain.eq_ignore_ascii_case(host)
    }) {
        return Err(fault("unable to set cookie", "Cookie rejected by store"));
    }
    Ok(())
}

fn set(jar: &CookieJar, c: &V) -> Result<()> {
    let (url, raw) = prepare(c)?;
    let failed = || fault("unable to set cookie", "Cookie rejected by store");
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::SET_COOKIE,
        http::HeaderValue::from_bytes(raw.as_bytes()).map_err(|_| failed())?,
    );
    jar.store_response(&url, &headers);
    verify(jar, c, &url)
}

pub(super) fn cookie(c: &catpaw_net::cookies::CookieEntry) -> V {
    let domain = if c.host_only {
        c.domain.clone()
    } else {
        format!(".{}", c.domain)
    };
    let mut entry = json!({"name":c.name,"value":wire_bytes(c.value.as_bytes()),"domain":domain,
            "size":c.name.len()+c.value.len(),"path":c.path,"secure":c.secure,"httpOnly":c.http_only,
            "sameSite":c.same_site.as_deref().unwrap_or("default").to_ascii_lowercase()});
    if let Some(n) = c.expires {
        entry["expiry"] = n.into();
    }
    entry
}

fn query(jar: &CookieJar, filter: &V, remove: bool) -> Result<Vec<V>> {
    let wanted = criteria(filter)?;
    let mut matches = Vec::new();
    for c in jar.entries() {
        let entry = cookie(&c);
        if wanted
            .as_object()
            .unwrap()
            .iter()
            .all(|(key, value)| entry[key] == *value)
        {
            if remove {
                jar.delete(&c.name, Some(&c.domain), Some(&c.path), None);
            } else {
                matches.push(entry);
            }
        }
    }
    Ok(matches)
}

impl Connection {
    pub(super) fn storage(
        &mut self,
        b: &mut Browser,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let mut key = json!({});
        if let Some(part) = p.get("partition") {
            match string(part, "type")? {
                "context" => {
                    key["userContext"] = view(views, string(part, "context")?)?.user.clone().into()
                }
                "storageKey" => {
                    if let Some(id) = optional(part, "userContext")? {
                        key["userContext"] = id.into();
                    }
                    if let Some(s) = optional(part, "sourceOrigin")? {
                        let origin = Url::parse(s)
                            .map_err(|_| invalid("sourceOrigin"))?
                            .origin()
                            .ascii_serialization();
                        if origin == "null" {
                            return Err(invalid("sourceOrigin"));
                        }
                        key["sourceOrigin"] = origin.into();
                    }
                }
                _ => return Err(invalid("partition type")),
            }
        }
        let group = user(b, key["userContext"].as_str().unwrap_or("default"))?;
        let origin = key["sourceOrigin"].as_str();
        b.sync();
        let jar = CookieJar::new();
        let saved = if let Some(s) = origin {
            self.origin_jars.get(&(group.to_owned(), s.to_owned()))
        } else {
            b.contexts[group].jar.as_ref()
        };
        if let Some(data) = saved {
            jar.load_json(data).map_err(anyhow::Error::msg)?;
        }
        let mut result = json!({"partitionKey":key});
        if method == "storage.setCookie" {
            set(&jar, &p["cookie"])?;
        } else {
            let remove = method == "storage.deleteCookies";
            let matches = query(&jar, p.get("filter").unwrap_or(&json!({})), remove)?;
            if !remove {
                result["cookies"] = matches.into();
                return Ok(result);
            }
        }
        let data = jar.to_json();
        if let Some(s) = origin {
            self.origin_jars
                .insert((group.to_owned(), s.to_owned()), data);
        } else {
            for (id, tab) in &mut b.tabs {
                if b.groups.get(id).is_some_and(|g| g == group)
                    && let crate::page::Content::Live(page) = &tab.content
                {
                    let cookies = page.net().client().cookies();
                    cookies.clear();
                    cookies.load_json(&data).map_err(anyhow::Error::msg)?;
                }
            }
            b.contexts.get_mut(group).unwrap().jar = Some(data);
        }
        Ok(result)
    }
}

/// Classic exposes only cookies associated with the active document.
pub(in crate::driver) fn classic(
    b: &mut Browser,
    method: &str,
    name: Option<&str>,
    p: &V,
) -> Result<V> {
    let page = b.tab_mut()?.live()?;
    let url = page
        .url_of(page.current_frame())
        .ok_or_else(|| fault("no such window", "Missing document"))?;
    let jar = page.net().client().cookies();
    let http = matches!(url.scheme(), "http" | "https");
    if method == "POST" {
        let mut c = p["cookie"].clone();
        string(&c, "name")?;
        let value = string(&c, "value")?.to_owned();
        let site = match optional(&c, "sameSite")? {
            Some(s @ ("Strict" | "Lax" | "None")) => Some(s.to_ascii_lowercase()),
            Some(_) => return Err(invalid("sameSite")),
            None => None,
        };
        if let Some(site) = site {
            c["sameSite"] = site.into();
        }
        attributes(&c)?;
        if let Some(expiry) = c.get("expiry") {
            uint(expiry, "expiry")?;
        }
        let bad_domain = || {
            fault(
                "invalid cookie domain",
                "Cookie domain does not match document",
            )
        };
        let host = url.host_str().filter(|_| http).ok_or_else(bad_domain)?;
        if let Some(domain) = optional(&c, "domain")? {
            let domain = domain.strip_prefix('.').unwrap_or(domain);
            if !host.eq_ignore_ascii_case(domain) {
                return Err(bad_domain());
            }
            c["domain"] = if url.domain().is_some() {
                format!(".{host}").into()
            } else {
                host.into()
            };
        } else {
            c["domain"] = host.into();
        }
        c["value"] = wire_bytes(value.as_bytes());
        let (_, raw) = prepare(&c)?;
        let values = json!([raw]);
        let rejected = |_: anyhow::Error| fault("unable to set cookie", "Cookie rejected by store");
        if page.current_frame().0 == 0 {
            b.set_cookies(&values).map_err(rejected)?;
        } else {
            crate::net::add_cookies(jar, &url, &values).map_err(rejected)?;
            b.sync();
        }
        verify(b.tab_mut()?.live()?.net().client().cookies(), &c, &url)?;
        return Ok(V::Null);
    }
    let name = name.map(|s| percent_encoding::percent_decode_str(s).decode_utf8_lossy());
    let mut values = Vec::new();
    if http {
        let mut matches = jar.entries_for(std::slice::from_ref(&url));
        matches.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        for c in matches {
            if name.as_deref().is_some_and(|n| n != c.name) {
                continue;
            }
            if method == "DELETE" {
                jar.delete(&c.name, Some(&c.domain), Some(&c.path), Some(&url));
                continue;
            }
            let domain = if c.host_only {
                c.domain
            } else {
                format!(".{}", c.domain)
            };
            let mut value = json!({"name":c.name, "value":c.value, "path":c.path, "domain":domain,
                "secure":c.secure, "httpOnly":c.http_only, "sameSite":c.same_site.as_deref().unwrap_or("None")});
            if let Some(expiry) = c.expires {
                value["expiry"] = expiry.into();
            }
            values.push(value);
        }
    }
    if method == "DELETE" {
        b.sync();
        Ok(V::Null)
    } else if name.is_some() {
        values
            .into_iter()
            .next()
            .ok_or_else(|| fault("no such cookie", "Cookie not found"))
    } else {
        Ok(V::Array(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cookie_filters_are_conjunctive() {
        let jar = CookieJar::new();
        for path in ["/", "/sub"] {
            set(&jar,&json!({"name":"a","value":{"type":"base64","value":"Yg=="},"domain":"example.org","path":path,"sameSite":"strict"})).unwrap();
        }
        assert_eq!(
            query(&jar, &json!({"sameSite":"strict","size":2}), false)
                .unwrap()
                .len(),
            2
        );
        query(&jar, &json!({"name":"a","path":"/sub"}), true).unwrap();
        assert_eq!(query(&jar, &json!({}), false).unwrap()[0]["path"], "/");
        assert!(query(&jar, &json!({"size":false}), true).is_err());
        assert_eq!(jar.len(), 1);
    }
}
