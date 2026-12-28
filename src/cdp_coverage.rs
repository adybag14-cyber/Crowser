//! Per-document sessions for classic script execution counts and
//! style-rule matching. Only active inspector clients enable collection.
use super::*;
use catpaw_web::PageState;
use cssparser::{Parser, Token};

#[derive(Default)]
pub(super) struct Coverage {
    scripts: HashSet<(String, u64)>,
    baseline: HashMap<(String, u64, usize), u64>,
    sheets: HashMap<(String, String, String), Sheet>,
}
struct Sheet {
    text: std::rc::Rc<str>,
    matches: std::collections::BTreeMap<(usize, usize), bool>,
}

fn css_rules(
    parser: &mut Parser<'_>,
    page: &PageState,
    text: &str,
    depth: usize,
    ranges: &mut Vec<(usize, usize, bool)>,
) {
    if depth > 32 {
        return;
    }
    while !parser.is_exhausted() && ranges.len() < 32_768 {
        parser.skip_whitespace();
        let start = parser.position().byte_index();
        loop {
            let at = parser.position().byte_index();
            match parser.next_including_whitespace_and_comments() {
                Err(_) => return,
                Ok(Token::Semicolon) => break,
                Ok(Token::CurlyBracketBlock) => {
                    let selector = text[start..at].trim();
                    let media = selector
                        .strip_prefix("@media")
                        .map(|media| catpaw_web::inspector_media_matches(page, media.trim()));
                    let group = media == Some(true) || selector.starts_with("@layer");
                    let _: Result<(), cssparser::ParseError<()>> =
                        parser.parse_nested_block(|nested| {
                            if group {
                                css_rules(nested, page, text, depth + 1, ranges);
                            }
                            while nested.next_including_whitespace_and_comments().is_ok() {}
                            Ok(())
                        });
                    if !selector.starts_with('@') && !selector.is_empty() {
                        let matched =
                            catpaw_style::Selectors::parse(selector).is_some_and(|selectors| {
                                let dom = page.dom.borrow();
                                catpaw_style::query::query_first(&dom, dom.document(), &selectors)
                                    .is_some()
                            });
                        ranges.push((start, parser.position().byte_index(), matched));
                    }
                    break;
                }
                Ok(_) => {}
            }
        }
    }
}

impl Sheet {
    fn sample(&mut self, page: &PageState) {
        let mut parser = Parser::new(&self.text);
        let mut ranges = Vec::new();
        css_rules(&mut parser, page, &self.text, 0, &mut ranges);
        let (mut prev, mut offset) = (0, 0);
        for (start, end, used) in ranges {
            if start < prev || end < start || end > self.text.len() {
                continue;
            }
            offset += self.text[prev..start].encode_utf16().count();
            let begin = offset;
            offset += self.text[start..end].encode_utf16().count();
            prev = end;
            *self.matches.entry((begin, offset)).or_default() |= used;
        }
    }
}

fn ends(source: &str) -> (usize, usize) {
    (
        source.matches('\n').count(),
        source
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .encode_utf16()
            .count(),
    )
}

impl Coverage {
    pub(super) fn release(&mut self, sid: &str) {
        self.scripts.retain(|(owner, _)| owner != sid);
        self.baseline.retain(|(owner, _, _), _| owner != sid);
        self.sheets.retain(|(owner, _, _), _| owner != sid);
    }
}
impl Connection {
    pub(super) fn track_code_on(&self, target: &str) -> bool {
        self.attached
            .iter()
            .filter(|(_, id)| id.as_str() == target)
            .map(|(sid, _)| sid.as_str())
            .chain(std::iter::once(""))
            .any(|sid| {
                ["Debugger.enable", "Profiler.startPreciseCoverage"]
                    .iter()
                    .any(|domain| self.enabled.contains(&format!("{sid}:{domain}")))
            })
    }

    pub(super) fn publish_coverage(&mut self) {
        let listeners = self.interested(&["Debugger.enable"]);
        if !listeners.is_empty()
            && let Ok(tab) = self.b.tab_mut()
            && let Ok(page) = tab.live()
        {
            let entries = page.script_journal();
            for script in &entries {
                for sid in &listeners {
                    if !self.coverage.scripts.insert((sid.clone(), script.id)) {
                        continue;
                    }
                    let (line, column) = ends(&script.source);
                    self.send(sid,"Debugger.scriptParsed",json!({
                      "scriptId":script.id.to_string(),"url":script.url,"startLine":0,"startColumn":0,
                      "endLine":line,"endColumn":column,"length":script.source.encode_utf16().count(),
                      "executionContextId":1,"hasSourceURL":script.named,"isModule":false,
                      "scriptLanguage":"JavaScript"
                    }));
                }
            }
        }
        let css = self.interested(&["CSS.startRuleUsageTracking"]);
        if css.is_empty() {
            return;
        }
        let Ok(page) = self.b.tab_mut().and_then(crate::page::Tab::live) else {
            return;
        };
        let Some(state) = page.frame_state(page.current_frame()).cloned() else {
            return;
        };
        let mut bytes = 0;
        let target = self.b.current.clone();
        for (key, url, inline, text) in catpaw_web::inspector_stylesheets(&state)
            .into_iter()
            .take(256)
        {
            bytes += text.len();
            if bytes > 8 * 1024 * 1024 {
                break;
            }
            let id = format!("sheet-{}-{key}", state.epoch);
            for sid in &css {
                let key = (sid.clone(), target.clone(), id.clone());
                if !self.coverage.sheets.contains_key(&key) {
                    if self.coverage.sheets.len() >= 512 {
                        break;
                    }
                    let (line, column) = ends(&text);
                    self.send(sid,"CSS.styleSheetAdded",json!({"header":{
                         "styleSheetId":id,"frameId":target,"sourceURL":url,"origin":"regular",
                         "title":"","disabled":false,"isInline":inline,"isMutable":true,"isConstructed":false,
                         "startLine":0,"startColumn":0,"endLine":line,"endColumn":column,
                         "length":text.encode_utf16().count()
                    }}));
                }
                self.coverage
                    .sheets
                    .entry(key)
                    .or_insert_with(|| Sheet {
                        text: text.clone(),
                        matches: Default::default(),
                    })
                    .sample(&state);
            }
        }
    }

    pub(super) fn coverage_command(&mut self, m: &str, p: &V) -> Result<V> {
        let sid = self.sid.clone();
        let target = self.b.current.clone();
        let active = |cmd: &str| format!("{sid}:{cmd}");
        let now = self.timestamp();
        match m {
            "Debugger.enable" | "Profiler.startPreciseCoverage" => {
                self.enabled.insert(active(m));
                let page = self.b.tab_mut()?.live()?;
                page.track_scripts(true);
                if m == "Debugger.enable" {
                    self.publish_coverage();
                    return Ok(json!({"debuggerId":self.b.id("debugger-")}));
                }
                for script in page.script_journal() {
                    for (i, f) in script.functions.iter().enumerate() {
                        self.coverage
                            .baseline
                            .insert((sid.clone(), script.id, i), f.calls);
                    }
                }
                return Ok(json!({"timestamp":now}));
            }
            "Debugger.disable" | "Profiler.stopPreciseCoverage" => {
                if m == "Debugger.disable" {
                    self.enabled.remove(&active("Debugger.enable"));
                    self.coverage.scripts.retain(|(owner, _)| owner != &sid);
                } else {
                    self.enabled
                        .remove(&active("Profiler.startPreciseCoverage"));
                    self.coverage
                        .baseline
                        .retain(|(owner, _, _), _| owner != &sid);
                }
                let enabled = self.track_code_on(&target);
                self.b.tab_mut()?.live()?.track_scripts(enabled);
            }
            "Profiler.enable"
            | "Profiler.disable"
            | "Debugger.setSkipAllPauses"
            | "Debugger.setPauseOnExceptions" => {}
            "Debugger.getScriptSource" => {
                let id = p["scriptId"]
                    .as_str()
                    .context("Expected a script id")?
                    .parse::<u64>()?;
                ensure!(
                    self.coverage.scripts.contains(&(sid, id)),
                    "Script not observed in this session"
                );
                let script = self
                    .b
                    .tab_mut()?
                    .live()?
                    .script_journal()
                    .into_iter()
                    .find(|s| s.id == id)
                    .context("No active script")?;
                return Ok(json!({"scriptSource":script.source.as_ref()}));
            }
            "Profiler.takePreciseCoverage" => {
                ensure!(
                    self.enabled
                        .contains(&active("Profiler.startPreciseCoverage")),
                    "Precise coverage has not started"
                );
                let mut scripts = Vec::new();
                for script in self.b.tab_mut()?.live()?.script_journal() {
                    let mut functions = Vec::new();
                    for (i, f) in script.functions.iter().enumerate() {
                        let prior = self
                            .coverage
                            .baseline
                            .insert((sid.clone(), script.id, i), f.calls)
                            .unwrap_or(0);
                        functions.push(json!({"functionName":f.name,"isBlockCoverage":false,
                            "ranges":[{"startOffset":f.start,"endOffset":f.end,"count":f.calls.saturating_sub(prior)}]}));
                    }
                    scripts.push(json!({"scriptId":script.id.to_string(),"url":script.url,"functions":functions}));
                }
                return Ok(json!({"timestamp":now,"result":scripts}));
            }
            "CSS.startRuleUsageTracking" => {
                self.coverage
                    .sheets
                    .retain(|(owner, _, _), _| owner != &sid);
                self.enabled.insert(active(m));
                self.publish_coverage();
            }
            "CSS.getStyleSheetText" => {
                let id = p["styleSheetId"].as_str().context("Missing stylesheet")?;
                let sheet = self
                    .coverage
                    .sheets
                    .get(&(sid, target, id.to_owned()))
                    .context("No tracked stylesheet")?;
                return Ok(json!({"text":sheet.text.as_ref()}));
            }
            "CSS.stopRuleUsageTracking" | "CSS.takeCoverageDelta" => {
                self.publish_coverage();
                let mut rules = Vec::new();
                for ((owner, tab, id), sheet) in &mut self.coverage.sheets {
                    if owner == &sid && tab == &target {
                        for ((start, end), used) in &mut sheet.matches {
                            rules.push(json!({"styleSheetId":id,"startOffset":start,"endOffset":end,"used":*used}));
                            *used = false;
                        }
                    }
                }
                if m == "CSS.stopRuleUsageTracking" {
                    self.enabled.remove(&active("CSS.startRuleUsageTracking"));
                    return Ok(json!({"ruleUsage":rules}));
                }
                return Ok(json!({"coverage":rules,"timestamp":now}));
            }
            _ => bail!("unknown method {m}"),
        }
        Ok(json!({}))
    }
}
