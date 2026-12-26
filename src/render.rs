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
pub fn render(session: &mut Session, j: &Job, id: &str) -> Result<Output> {
    let start = Instant::now();
    let mut tab = session.open(j, false)?;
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
    if !wrap {
        return Ok(out);
    }
    envelope["content_type"] = out.mime.into();
    if out.mime.starts_with("text/") {
        envelope["content"] = String::from_utf8(out.bytes)?.into()
    } else if out.mime != "application/json" {
        envelope["base64"] = STANDARD.encode(out.bytes).into()
    }
    envelope["notes"] = json!(tab.notes);
    if j.timings {
        envelope["timings"] = json!({"load":loaded.duration_since(start).as_micros(),"output":loaded.elapsed().as_micros(),"total":start.elapsed().as_micros()})
    }
    envelope["request_id"] = id.into();
    let mut output = Output::json(&envelope);
    output.bytes.push(b'\n');
    Ok(output)
}
