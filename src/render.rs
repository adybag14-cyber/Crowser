//! One output or a bundle. Page script for data runs after all other reads.
use crate::{job::Job, net::Session, page::Tab, pdf, read::Reader};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value as V, json};
use std::time::Instant;

pub struct Output {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}
impl Output {
    pub fn json(value: &V) -> Self {
        Self {
            mime: "application/json",
            bytes: value.to_string().into_bytes(),
        }
    }
}
impl Tab {
    fn bundle(&mut self, j: &Job) -> Result<V> {
        let mut data = json!({});
        if j.wants("screenshot") {
            data["screenshot"] = self.snapshot(j)?.value();
        }
        // Selection and style resolution share one DOM borrow. Capture
        // stays first and arbitrary script stays last, as in a single read.
        let markdown = j.wants("markdown");
        let text = j.wants("text");
        let html = j.wants("html");
        if text || (markdown && self.markdown.is_none()) {
            self.with_dom(|dom| -> Result<()> {
                let reader = Reader::styled(
                    dom,
                    &self.url,
                    j,
                    Some(&self.options),
                    self.folder.as_deref(),
                )?;
                if markdown {
                    data["markdown"] = self
                        .markdown
                        .clone()
                        .unwrap_or_else(|| reader.text(true))
                        .into();
                }
                if html {
                    data["html"] = reader.html().into();
                }
                if text {
                    data["text"] = reader.text(false).into();
                }
                Ok(())
            })?;
        } else {
            if markdown {
                data["markdown"] = self.read("markdown", j)?;
            }
            if html {
                data["html"] = self.read("html", j)?;
            }
        }
        if j.wants("data") {
            data["data"] = self.eval(&j.script)?;
        }
        Ok(data)
    }
}
/// A single HTML or metadata read can finish on the CLI thread if no
/// page script, layout, selector or user callback can run. All other
/// jobs keep the sized page stack and the outer worker deadline.
pub(crate) enum ReadStart {
    Finished(Result<Output>),
    Page(Option<Box<crate::page::Prepared>>),
}

fn plain_read(session: &Session, j: &Job) -> bool {
    matches!(j.kind.as_str(), "html" | "metadata")
        && j.selector.is_empty()
        && j.actions.is_empty()
        && j.wait_for.is_empty()
        && j.wait_function.is_empty()
        && j.delay_ms == 0
        && j.advance_ms == 0
        && j.block.is_empty()
        && j.block_hosts.is_empty()
        && session.init.is_empty()
        && !j.wants("data")
}

pub(crate) fn begin_read(session: &mut Session, j: &Job, id: &str) -> ReadStart {
    if !plain_read(session, j)
        || !j.proxy.is_empty()
        || j.timeout_ms < 1000
        || !(j.html.is_some() || j.url.starts_with("http://") || j.url.starts_with("https://"))
    {
        return ReadStart::Page(None);
    }
    let prepared = match session.prepare(j, false) {
        Ok(ready) => ready,
        Err(e) => return ReadStart::Finished(Err(e)),
    };
    match passive(session, j, id, &prepared) {
        Ok(None) => ReadStart::Page(Some(Box::new(prepared))),
        Ok(Some(output)) => ReadStart::Finished(Ok(output)),
        Err(e) => ReadStart::Finished(Err(e)),
    }
}

fn passive(
    session: &mut Session,
    j: &Job,
    id: &str,
    prepared: &crate::page::Prepared,
) -> Result<Option<Output>> {
    let input = &prepared.input;
    if input.mime != "text/html"
        || input
            .response_fields
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("refresh"))
    {
        return Ok(None);
    }
    let wrap = j.json || j.timings;
    let mut envelope = if wrap {
        json!({"url":input.url.as_str(),"status":input.status})
    } else {
        V::Null
    };
    let out = if j.kind == "html" {
        // A passive whole-document read does not need node identity.
        let Some((markup, title)) = crate::read::linear::serialize(&input.html) else {
            return Ok(None);
        };
        if wrap {
            envelope["title"] = crate::read::collapse(title).into();
        }
        Output {
            mime: "text/html; charset=utf-8",
            bytes: markup.into_bytes(),
        }
    } else {
        // Keep parser and metadata traversal on a small, bounded tree.
        // Rich or deeply nested input goes to the regular page worker.
        if input.html.len() > 32768
            || input
                .html
                .as_bytes()
                .iter()
                .filter(|&&b| b == b'<')
                .take(129)
                .count()
                > 128
        {
            return Ok(None);
        }
        let dom = crate::page::parse(&input.html, &input.url, j.javascript);
        if crate::page::active_elements(&dom)
            || dom.descendants(dom.document()).any(|n| {
                dom.is_html_element(n, "meta")
                    && dom
                        .attr(n, "http-equiv")
                        .is_some_and(|v| v.eq_ignore_ascii_case("refresh"))
            })
        {
            return Ok(None);
        }
        let meta = Reader::styled(&dom, &input.url, j, Some(&prepared.options), None)?.metadata();
        if wrap {
            envelope["title"] = crate::read::title(&dom).into();
            envelope["data"] = meta;
            Output {
                mime: "application/json",
                bytes: Vec::new(),
            }
        } else {
            Output::json(&meta)
        }
    };
    anyhow::ensure!(
        prepared.start.elapsed().as_millis() < u128::from(j.timeout_ms),
        "timeout: page deadline exceeded"
    );
    session.jar = prepared.options.net.cookies_json.clone();
    finish(
        j,
        id,
        prepared.start,
        Instant::now(),
        envelope,
        Vec::new(),
        out,
    )
    .map(Some)
}

pub fn render(session: &mut Session, j: &Job, id: &str) -> Result<Output> {
    let prepared = session.prepare(j, false)?;
    if plain_read(session, j)
        && let Some(output) = passive(session, j, id, &prepared)?
    {
        return Ok(output);
    }
    render_page(session, j, id, prepared)
}

pub(crate) fn render_page(
    session: &mut Session,
    j: &Job,
    id: &str,
    prepared: crate::page::Prepared,
) -> Result<Output> {
    let start = prepared.start;
    let mut tab = session.open_prepared(j, prepared)?;
    let loaded = Instant::now();
    let mut envelope = if j.json || j.timings {
        json!({"url":tab.url.as_str(),"status":tab.status,"title":tab.title()})
    } else {
        V::Null
    };
    let kind = j.kind.as_str();
    let wrap = j.json || j.timings;
    let out = match kind {
        "screenshot" => {
            let shot = tab.snapshot(j)?;
            if wrap {
                envelope["width"] = shot.width.into();
                envelope["height"] = shot.height.into();
            }
            Output {
                mime: shot.mime,
                bytes: shot.bytes,
            }
        }
        "pdf" => Output {
            mime: "application/pdf",
            bytes: pdf::print(&tab, j)?,
        },
        _ => {
            let value = match kind {
                "render" => tab.bundle(j)?,
                "evaluate" => tab.eval(&j.script)?,
                _ => tab.read(kind, j)?,
            };
            let mime = match kind {
                "html" => "text/html; charset=utf-8",
                "text" => "text/plain; charset=utf-8",
                "markdown" => "text/markdown; charset=utf-8",
                "tables" if j.format == "csv" => "text/csv; charset=utf-8",
                _ => "application/json",
            };
            if mime == "application/json" {
                if wrap {
                    envelope["data"] = value;
                    Output {
                        mime,
                        bytes: vec![],
                    }
                } else {
                    Output::json(&value)
                }
            } else {
                Output {
                    mime,
                    bytes: match value {
                        V::String(s) => s.into_bytes(),
                        _ => Vec::new(),
                    },
                }
            }
        }
    };
    session.remember(&tab);
    finish(j, id, start, loaded, envelope, tab.notes, out)
}

fn finish(
    j: &Job,
    id: &str,
    start: Instant,
    loaded: Instant,
    mut envelope: V,
    notes: Vec<String>,
    out: Output,
) -> Result<Output> {
    if !j.json && !j.timings {
        return Ok(out);
    }
    envelope["content_type"] = out.mime.into();
    if out.mime.starts_with("text/") {
        envelope["content"] = String::from_utf8(out.bytes)?.into()
    } else if out.mime != "application/json" {
        envelope["base64"] = STANDARD.encode(out.bytes).into()
    }
    envelope["notes"] = json!(notes);
    if j.timings {
        envelope["timings"] = json!({"load":loaded.duration_since(start).as_micros(),"output":loaded.elapsed().as_micros(),"total":start.elapsed().as_micros()})
    }
    envelope["request_id"] = id.into();
    let mut output = Output::json(&envelope);
    output.bytes.push(b'\n');
    Ok(output)
}
