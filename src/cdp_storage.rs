//! CDP cookie operations address a browser context, even before its first
//! page exists. The wire format includes defaults omitted by Set-Cookie.
use super::{Connection, Context, Result, V, ensure, json};
use catpaw_net::CookieJar;
use url::Url;

fn set(jar: &CookieJar, cookie: &V, current: Option<&Url>) -> Result<()> {
    let domain = cookie["domain"].as_str().filter(|d| !d.is_empty());
    let secure = cookie["secure"] == true;
    let origin = if let Some(url) = cookie["url"].as_str() {
        Url::parse(url).context("Invalid cookie URL")?
    } else if let Some(d) = domain {
        let scheme = if secure { "https" } else { "http" };
        let host = d.trim_start_matches('.');
        ensure!(
            !host.contains([';', '/', '?', '#', '@', '\\']),
            "Invalid cookie domain"
        );
        Url::parse(&format!("{scheme}://{host}/")).context("Invalid cookie domain")?
    } else {
        current
            .cloned()
            .context("Cookie requires a URL or domain")?
    };
    ensure!(
        matches!(origin.scheme(), "http" | "https"),
        "Cookie requires an HTTP URL"
    );
    let name = cookie["name"].as_str().context("Missing cookie name")?;
    let value = cookie["value"].as_str().context("Missing cookie value")?;
    let path = cookie["path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("/");
    ensure!(
        !name.contains([';', '='])
            && !value.contains(';')
            && !path.contains(';')
            && path.starts_with('/'),
        "Invalid cookie fields"
    );
    let mut text = format!("{name}={value}; Path={path}");
    if let Some(domain) = domain.filter(|d| d.starts_with('.')) {
        ensure!(!domain.contains(';'), "Invalid cookie domain");
        text.push_str(&format!("; Domain={domain}"));
    }
    if secure {
        text.push_str("; Secure")
    }
    if cookie["httpOnly"] == true {
        text.push_str("; HttpOnly")
    }
    if let Some(site) = cookie["sameSite"].as_str() {
        ensure!(
            matches!(site, "Strict" | "Lax" | "None"),
            "Invalid SameSite"
        );
        text.push_str(&format!("; SameSite={site}"));
    }
    if let Some(expires) = cookie["expires"].as_f64().filter(|e| *e >= 0.) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs_f64();
        text.push_str(&format!(
            "; Max-Age={}",
            (expires - now).ceil().max(0.) as u64
        ));
    }
    let mut fields = http::HeaderMap::new();
    fields.insert(
        http::header::SET_COOKIE,
        http::HeaderValue::from_str(&text)?,
    );
    jar.store_response(&origin, &fields);
    Ok(())
}

impl Connection {
    pub(super) fn cookie_command(&mut self, method: &str, p: &V) -> Result<V> {
        let context = if method.starts_with("Storage.") {
            p["browserContextId"].as_str().unwrap_or("").to_owned()
        } else {
            self.b.group()
        };
        let current = if self.b.group() == context {
            self.b.sync();
            self.b.tab().ok().map(|t| t.url.clone())
        } else {
            None
        };
        let state = self
            .b
            .contexts
            .get_mut(&context)
            .context("Unknown browser context")?;
        let jar = CookieJar::new();
        if let Some(value) = state.jar.as_deref() {
            jar.load_json(value).map_err(anyhow::Error::msg)?;
        }
        match method {
            "Network.getAllCookies" | "Network.getCookies" | "Storage.getCookies" => {
                let mut urls = Vec::new();
                if method == "Network.getCookies" {
                    if let Some(list) = p["urls"].as_array() {
                        for value in list {
                            urls.push(Url::parse(value.as_str().context("Invalid cookie URL")?)?);
                        }
                    }
                    if urls.is_empty()
                        && let Some(url) = current
                    {
                        urls.push(url);
                    }
                }
                let values=jar.entries_for(&urls).into_iter().map(|c|{
                    let size=c.name.len()+c.value.len();
                    let domain=if c.host_only{c.domain}else{format!(".{}",c.domain.trim_start_matches('.'))};
                    let mut info=json!({"name":c.name,"value":c.value,"domain":domain,"path":c.path,"secure":c.secure,
                        "httpOnly":c.http_only,"expires":c.expires.unwrap_or(-1),"session":c.expires.is_none(),
                        "size":size,"priority":"Medium","sameParty":false,"sourceScheme":if c.secure {"Secure"}else{"NonSecure"},"sourcePort":-1});
                    if let Some(site)=c.same_site {info["sameSite"]=site.into();}
                    info
                }).collect::<Vec<_>>();
                return Ok(json!({"cookies":values}));
            }
            "Network.setCookie" => set(&jar, p, current.as_ref())?,
            "Network.setCookies" | "Storage.setCookies" => {
                for c in p["cookies"].as_array().context("Expected cookie list")? {
                    set(&jar, c, current.as_ref())?;
                }
            }
            "Network.deleteCookies" => {
                let url = p["url"].as_str().map(Url::parse).transpose()?;
                jar.delete(
                    p["name"].as_str().context("Missing cookie name")?,
                    p["domain"].as_str(),
                    p["path"].as_str(),
                    url.as_ref(),
                );
            }
            "Storage.clearCookies" | "Network.clearBrowserCookies" => jar.clear(),
            _ => unreachable!(),
        }
        let serialized = jar.to_json();
        state.jar = Some(serialized.clone());
        // A later switch must not resurrect a cookie that was deleted
        // when another tab in this group was active.
        for (id, tab) in &mut self.b.tabs {
            if self.b.groups.get(id) != Some(&context) {
                continue;
            }
            if let Ok(page) = tab.live() {
                let live = page.net().client().cookies();
                live.clear();
                live.load_json(&serialized).map_err(anyhow::Error::msg)?;
            }
            tab.options.net.cookies_json = Some(serialized.clone());
        }
        Ok(if method == "Network.setCookie" {
            json!({"success":true})
        } else {
            json!({})
        })
    }
}
