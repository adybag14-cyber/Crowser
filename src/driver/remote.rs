//! WebDriver Classic script arguments and results. Browser references
//! stay tied to the document and frame that returned them.
use super::{Browser, ELEMENT, V, element};
use anyhow::{Context, Result, bail, ensure};
use catpaw_dom::NodeId;
use catpaw_engine::Value;
use serde_json::json;

pub(super) const SHADOW: &str = "shadow-6066-11e4-a52e-4f735466cecf";
const WINDOW: &str = "window-fcc6-11e5-b4f8-330a88ab9d7f";
const FRAME: &str = "frame-075b-4da1-b6ba-e579c2d3230a";

pub(super) fn root(b: &mut Browser, id: &str) -> Result<V> {
    let host = b.node(id)?;
    let root = b
        .tab()?
        .with_frame_dom(|d| d.element(host).and_then(|e| e.shadow_root))
        .context("no such shadow root: element does not have a shadow root")?;
    Ok(json!({(SHADOW):b.bind_shadow(root)}))
}

fn frame_key(tab: &str, frame: catpaw_engine::FrameId) -> String {
    format!("{tab}/{}", frame.0)
}

fn child_frames(b: &Browser) -> Result<Vec<catpaw_engine::FrameId>> {
    let crate::page::Content::Live(page) = &b.tab()?.content else {
        bail!("no such frame: inactive document")
    };
    let parent = page.current_frame();
    let frames = page.frames();
    Ok(b.tab()?.with_frame_dom(|d| {
        d.descendants(d.document())
            .filter_map(|node| {
                if !d.is_html_element(node, "iframe") && !d.is_html_element(node, "frame") {
                    return None;
                }
                frames
                    .iter()
                    .find(|f| f.parent == Some(parent) && f.element == Some(node))
                    .map(|f| f.id)
            })
            .collect()
    }))
}

fn argument(browser: &Browser, arg: &V) -> Result<Value> {
    Ok(match arg {
        V::Null => Value::Null,
        V::Bool(v) => Value::Bool(*v),
        V::Number(n) => Value::Number(n.as_f64().context("invalid argument: invalid number")?),
        V::String(s) => Value::String(s.clone()),
        V::Array(items) => Value::Array(
            items
                .iter()
                .map(|v| argument(browser, v))
                .collect::<Result<_>>()?,
        ),
        V::Object(obj) => {
            let reference = |v: &V| {
                v.as_str()
                    .map(str::to_owned)
                    .context("invalid argument: expected reference id")
            };
            if let Some(v) = obj.get(ELEMENT) {
                Value::Node(browser.node(&reference(v)?)?)
            } else if let Some(v) = obj.get(SHADOW) {
                Value::Node(browser.shadow(&reference(v)?)?)
            } else if let Some(v) = obj.get(FRAME) {
                let id = reference(v)?;
                let index = child_frames(browser)?
                    .into_iter()
                    .position(|frame| frame_key(&browser.current, frame) == id)
                    .context("no such frame: unknown reference")?;
                Value::Record(vec![(FRAME.to_owned(), Value::Number(index as f64))])
            } else if let Some(v) = obj.get(WINDOW) {
                ensure!(
                    reference(v)? == browser.current,
                    "no such window: reference not in this context"
                );
                Value::Window
            } else {
                Value::Record(
                    obj.iter()
                        .map(|(key, value)| Ok((key.clone(), argument(browser, value)?)))
                        .collect::<Result<_>>()?,
                )
            }
        }
    })
}

fn unpack(b: &mut Browser, data: V, refs: &[NodeId]) -> Result<V> {
    let V::Array(parts) = data else {
        return Ok(data);
    };
    let [V::String(tag), value]: [V; 2] = parts
        .try_into()
        .map_err(|_| anyhow::anyhow!("script_error: invalid encoded result"))?
    else {
        bail!("script_error: invalid result tag")
    };
    match tag.as_str() {
        "node" => {
            let id = *value
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|i| refs.get(i))
                .context("script_error: no node")?;
            let shadow = b.tab()?.with_frame_dom(|d| -> Result<bool> {
                ensure!(d.contains(id), "stale element reference: discarded node");
                let shadow = d.shadow_host(id).is_some();
                if !d.is_connected(id) {
                    if shadow {
                        bail!("detached shadow root: detached host")
                    }
                    bail!("stale element reference: detached element")
                }
                ensure!(shadow || d.is_element(id), "script_error: not an element");
                Ok(shadow)
            })?;
            if shadow {
                Ok(json!({(SHADOW):b.bind_shadow(id)}))
            } else {
                Ok(element(&b.bind(id)))
            }
        }
        "window" => {
            let frame = b.tab_mut()?.live()?.current_frame();
            if frame.0 == 0 {
                Ok(json!({(WINDOW):b.current}))
            } else {
                Ok(json!({(FRAME):frame_key(&b.current,frame)}))
            }
        }
        "frame" => {
            let frame = value
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .context("script_error: invalid frame index")?;
            let id = *child_frames(b)?
                .get(frame)
                .context("no such frame: frame detached")?;
            Ok(json!({(FRAME):frame_key(&b.current,id)}))
        }
        "list" => {
            let V::Array(list) = value else {
                bail!("script_error: invalid sequence")
            };
            Ok(V::Array(
                list.into_iter()
                    .map(|v| unpack(b, v, refs))
                    .collect::<Result<_>>()?,
            ))
        }
        "map" => {
            let V::Object(mut record) = value else {
                bail!("script_error: invalid record")
            };
            for v in record.values_mut() {
                *v = unpack(b, v.take(), refs)?
            }
            Ok(V::Object(record))
        }
        _ => bail!("script_error: unknown result tag"),
    }
}

fn call(
    b: &mut Browser,
    source: &str,
    args: Vec<Value>,
    asynchronous: bool,
    timeout: Option<u64>,
) -> Result<V> {
    let tab = b.tab_mut()?;
    let mut limits = tab.options.limits.clone();
    if let Some(ms) = timeout {
        limits.wall = limits.wall.min(std::time::Duration::from_millis(ms));
        limits.virtual_ms = limits.virtual_ms.min(ms as f64);
    }
    let page = tab.live()?;
    let frame = page.current_frame();
    let prompts = page
        .frame_state(frame)
        .map_or(0, |s| s.dialogs.borrow().len());
    let answer = page.webdriver_script(
        source,
        args,
        asynchronous,
        &limits,
        limits.wall.as_secs_f64() * 1000.,
    );
    // Opening a user prompt unblocks the Classic script command. Keep
    // its record available for the alert endpoints and session policy.
    if page
        .frame_state(frame)
        .is_some_and(|s| s.dialogs.borrow().len() > prompts)
    {
        return Ok(V::Null);
    }
    let (text, nodes) = answer.map_err(|err| {
        if err.contains("promise did not settle") {
            anyhow::anyhow!("script timeout: {err}")
        } else {
            crate::page::script_error(err)
        }
    })?;
    let encoded = serde_json::from_str(&text).map_err(crate::page::script_error)?;
    let result = unpack(b, encoded, &nodes)?;
    let tab = b.tab_mut()?;
    let page = tab.live()?;
    page.follow_navigations()
        .map_err(crate::page::script_error)?;
    tab.url = page.url();
    Ok(result)
}
#[cfg(test)]
fn execute(b: &mut Browser, p: &V, asynchronous: bool) -> Result<V> {
    execute_timed(b, p, asynchronous, None)
}
pub(super) fn execute_timed(
    b: &mut Browser,
    p: &V,
    asynchronous: bool,
    timeout: Option<u64>,
) -> Result<V> {
    let args = p["args"]
        .as_array()
        .context("invalid argument: expected arguments")?
        .iter()
        .map(|v| argument(b, v))
        .collect::<Result<_>>()?;
    let source = p["script"]
        .as_str()
        .context("invalid argument: expected script")?;
    call(b, source, args, asynchronous, timeout)
}

pub(super) fn matching_links(
    b: &mut Browser,
    links: Vec<NodeId>,
    needle: &str,
    exact: bool,
) -> Result<Vec<NodeId>> {
    if links.is_empty() {
        return Ok(links);
    }
    let args = Value::Array(links.iter().copied().map(Value::Node).collect());
    let labels = call(
        b,
        "const a=arguments[0], r=[]; for(let i=0;i<a.length;i++)r[i]=a[i].innerText ?? a[i].textContent; return r;",
        vec![args],
        false,
        None,
    )?;
    let labels = labels
        .as_array()
        .context("script_error: invalid rendered labels")?;
    Ok(links
        .into_iter()
        .zip(labels)
        .filter_map(|(id, v)| {
            let label = v.as_str()?.replace('\u{a0}', " ");
            let trimmed = label.trim();
            (if exact {
                trimmed == needle
            } else {
                trimmed.contains(needle)
            })
            .then_some(id)
        })
        .collect())
}

pub(super) fn read_element(b: &mut Browser, node: NodeId, expression: &str) -> Result<V> {
    // The enabled endpoint also accounts for inherited disabledness. The
    // reflected disabled property only describes the element's own attribute.
    if expression == "!el.disabled" {
        return Ok(b.tab()?.with_frame_dom(|dom| {
            let tag = crate::read::tag(dom, node);
            let disabled = match tag {
                "option" | "optgroup" => {
                    std::iter::once(node).chain(dom.ancestors(node)).any(|n| {
                        matches!(crate::read::tag(dom, n), "option" | "optgroup" | "select")
                            && (dom.attr(n, "disabled").is_some() || dom.disabled_by_fieldset(n))
                    })
                }
                "input" | "textarea" | "button" | "select" | "fieldset" => {
                    dom.attr(node, "disabled").is_some() || dom.disabled_by_fieldset(node)
                }
                _ => false,
            };
            V::Bool(!disabled)
        }));
    }
    let source = format!("const el=arguments[0];return ({expression})");
    call(b, &source, vec![Value::Node(node)], false, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn active(run: impl FnOnce(&mut Browser) + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(crate::STACK)
            .spawn(move || {
                let mut b = Browser::new(false, false);
                b.ensure_tab().unwrap();
                b.goto(
                    "about:blank",
                    Some("<!doctype html><div id=host></div><button>outer</button>".to_owned()),
                )
                .unwrap();
                run(&mut b);
            })
            .unwrap()
            .join()
            .unwrap()
    }
    #[test]
    fn closed_shadow_children_round_trip_without_public_selectors() {
        active(|b| {
            let returned = execute(
                b,
                &json!({"script":r#"
                const el=document.getElementById("host");
                const shadow=el.attachShadow({mode:"closed"});
                shadow.innerHTML="<button data-value='inside'>child</button>";
                return {host:el,roots:[shadow,shadow],button:shadow.firstChild}
            "#,"args":[]}),
                false,
            )
            .unwrap();
            let host = returned["host"][ELEMENT].as_str().unwrap();
            let root_value = root(b, host).unwrap();
            assert_eq!(root_value, returned["roots"][0]);
            assert_eq!(root_value, returned["roots"][1]);
            let key = root_value[SHADOW].as_str().unwrap();
            assert!(b.node(key).is_err());
            assert!(b.shadow(host).is_err());
            let node = b
                .node(returned["button"][ELEMENT].as_str().unwrap())
                .unwrap();
            let shadow = b.shadow(key).unwrap();
            let matches = crate::driver::locate(b, Some(shadow), "css selector", "button").unwrap();
            assert_eq!(matches, [node]);
            let again=execute(b,&json!({"script":"return [arguments[0].b===arguments[1].firstChild,arguments[0].b.textContent]","args":[{"b":returned["button"]},root_value]}),false).unwrap();
            assert_eq!(again, json!([true, "child"]));
            assert_eq!(
                read_element(b, node, "el.getAttribute('data-value')").unwrap(),
                "inside"
            );
            execute(
                b,
                &json!({"script":"document.getElementById('host').remove()","args":[]}),
                false,
            )
            .unwrap();
            assert!(
                b.shadow(key)
                    .unwrap_err()
                    .to_string()
                    .contains("detached shadow root")
            );
            assert!(
                b.node(returned["button"][ELEMENT].as_str().unwrap())
                    .is_err()
            );
        })
    }
    #[test]
    fn remote_collections_preserve_order_and_ignore_replaced_intrinsics() {
        active(|b| {
            let r = execute(
                b,
                &json!({"args":[],"script":r#"
            JSON.stringify=()=>{throw Error("replaced")};
            Array.prototype.toJSON=()=>"other";
            return [document.querySelectorAll("button"),{empty:undefined,list:[1,null,"ok"]}]
            "#}),
                false,
            )
            .unwrap();
            assert!(r[0][0][ELEMENT].is_string());
            assert_eq!(r[1], json!({"empty":null,"list":[1,null,"ok"]}));
            let delayed=execute(b,&json!({"args":[r[0][0]],"script":"const node=arguments[0],done=arguments[1];setTimeout(()=>done(node),1)"}),true).unwrap();
            assert_eq!(delayed, r[0][0]);
            assert!(
                execute(
                    b,
                    &json!({"args":[],"script":"const a={};a.ref=a;return a"}),
                    false
                )
                .is_err()
            );
        })
    }
    #[test]
    fn classic_scripts_resume_after_prompts_and_keep_script_timeouts_distinct() {
        active(|b| {
            let result = execute(
                b,
                &json!({"args":[],"script":"setTimeout(()=>alert('continue'),0)"}),
                true,
            )
            .unwrap();
            assert!(result.is_null());
            let page = b.tab_mut().unwrap().live().unwrap();
            assert_eq!(
                page.state().dialogs.borrow_mut().pop().unwrap().message,
                "continue"
            );
            let result = execute(
                b,
                &json!({"args":[],"script":"return await Promise.resolve([1,2,3])"}),
                false,
            )
            .unwrap();
            assert_eq!(result, json!([1, 2, 3]));
            let timeout = execute_timed(
                b,
                &json!({"args":[],"script":"return new Promise(r=>setTimeout(r,1000))"}),
                false,
                Some(30),
            );
            assert!(
                timeout
                    .unwrap_err()
                    .to_string()
                    .starts_with("script timeout:")
            );
        })
    }

    #[test]
    fn classic_frame_handles_and_collection_results_remain_typed() {
        active(|b| {
            b.goto("about:blank",Some("<!doctype html><iframe srcdoc='<p>in</p>'></iframe><a href='#' style='text-transform:uppercase'>two<br>lines</a>".into())).unwrap();
            let first = execute(
                b,
                &json!({"args":[],"script":"return [window,window[0],arguments]"}),
                false,
            )
            .unwrap();
            assert!(first[0][WINDOW].is_string());
            assert!(first[1][FRAME].is_string());
            assert_ne!(first[1][FRAME], first[0][WINDOW]);
            assert_eq!(first[2], json!([]));
            assert_eq!(
                execute(
                    b,
                    &json!({"args":[first[1]],"script":"return arguments[0]===window[0]"}),
                    false
                )
                .unwrap(),
                true
            );
            assert_eq!(
                crate::driver::locate(b, None, "link text", "TWO\nLINES")
                    .unwrap()
                    .len(),
                1
            );
        })
    }
}
