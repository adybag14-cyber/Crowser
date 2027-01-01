//! HTML sanitization. Configuration conversion can run user code, so
//! snapshot it before parsing. Never serialize and reparse filtered nodes.
use super::*;
use catpaw_dom::{Dom, NodeKind, ns};
use catpaw_web::{
    Web,
    generated::{ChildNodeImpl, NodeOrString, ParentNodeImpl},
};
use serde_json::Value as Json;

const HTML: &str = "http://www.w3.org/1999/xhtml";
const SVG: &str = "http://www.w3.org/2000/svg";
const MATH: &str = "http://www.w3.org/1998/Math/MathML";

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    const KEY: &str = "[[Sanitizer]]";
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let api = extension_call(ctx, include_str!("sanitizer.js"), &[])?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

// Snapshot the policy result in a native object. The filter contains
// only owned JSON, never JS references or mutable author dictionaries.
#[derive(Clone, Trace, Finalize, JsData)]
pub(super) struct ParserOptions {
    #[unsafe_ignore_trace]
    filter: Option<Filter>,
    run_scripts: bool,
}

pub(super) fn vet_options(
    callback: &JsObject,
    input: &JsValue,
    extra: &[JsValue],
    ctx: &mut Context,
) -> JsResult<ParserOptions> {
    dictionary_object(input, "HTML parsing options")?;
    let copy = api(ctx)?
        .get(js_string!("copyOptions"), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), std::slice::from_ref(input), ctx)?;
    let mut args = vec![copy];
    args.extend_from_slice(extra);
    let value = callback.call(&JsValue::undefined(), &args, ctx)?;
    if !value.is_object() {
        return Err(type_error("Expected HTML parser options from policy"));
    }
    Ok(ParserOptions {
        run_scripts: scripts_enabled(&value, ctx)?,
        filter: Filter::read(&value, false, false, ctx)?,
    })
}

#[derive(Clone)]
struct Filter {
    config: Json,
    safe: bool,
}

fn entry<'a>(list: &'a Json, ns: &str, name: &str) -> Option<&'a Json> {
    list.as_array()?
        .iter()
        .find(|e| e["name"] == name && e["namespace"].as_str().unwrap_or_default() == ns)
}

fn unsafe_element(ns: &str, tag: &str) -> bool {
    matches!(
        (ns, tag),
        (
            HTML,
            "base" | "embed" | "frame" | "iframe" | "object" | "script"
        ) | (SVG, "script" | "use")
    )
}

fn unsafe_url(ns: &str, tag: &str, attr: &catpaw_dom::Attr) -> bool {
    let plain = attr.name.ns.is_empty();
    let name = &*attr.name.local;
    if ns == SVG
        && matches!(tag, "animate" | "animateTransform" | "set")
        && plain
        && name == "attributeName"
    {
        return attr.value.rsplit(':').next() == Some("href");
    }
    let navigates = match (ns, tag, name) {
        (HTML, "a" | "area", "href")
        | (HTML, "form", "action")
        | (HTML, "button" | "input", "formaction") => plain,
        (SVG, "a", "href") | (MATH, _, "href") => plain || attr.name.ns == ns!(xlink),
        _ => false,
    };
    navigates && url::Url::parse(&attr.value).is_ok_and(|url| url.scheme() == "javascript")
}

impl Filter {
    fn read(
        options: &JsValue,
        safe: bool,
        fragment: bool,
        ctx: &mut Context,
    ) -> JsResult<Option<Self>> {
        let options = dictionary_object(options, "HTML parsing options")?;
        let value = dictionary_member(&options, "sanitizer", ctx)?;
        Self::snapshot(value, safe, fragment, ctx)
    }

    fn snapshot(
        value: Option<JsValue>,
        safe: bool,
        fragment: bool,
        ctx: &mut Context,
    ) -> JsResult<Option<Self>> {
        if value.is_none() && !safe {
            return Ok(None);
        }
        let config = api(ctx)?
            .get(js_string!("snapshot"), ctx)?
            .as_callable()
            .ok_or_else(illegal_invocation)?
            .call(
                &JsValue::undefined(),
                &[value.unwrap_or_default(), safe.into(), fragment.into()],
                ctx,
            )?
            .to_json(ctx)?
            .filter(Json::is_object)
            .ok_or_else(|| type_error("Invalid sanitizer configuration"))?;
        Ok(Some(Self { config, safe }))
    }

    fn keep(&self, ns: &str, tag: &str) -> bool {
        let c = &self.config;
        !(self.safe && unsafe_element(ns, tag))
            && entry(&c["removeElements"], ns, tag).is_none()
            && (!c["elements"].is_array() || entry(&c["elements"], ns, tag).is_some())
    }

    fn attribute(&self, local: &Json, ns: &str, name: &str) -> bool {
        let c = &self.config;
        if (self.safe && ns.is_empty() && trusted_types::event_attribute(name))
            || entry(&c["removeAttributes"], ns, name).is_some()
            || entry(&local["removeAttributes"], ns, name).is_some()
        {
            return false;
        }
        (!c["attributes"].is_array() && !local["attributes"].is_array())
            || (ns.is_empty() && name.starts_with("data-") && c["dataAttributes"] == true)
            || entry(&c["attributes"], ns, name).is_some()
            || entry(&local["attributes"], ns, name).is_some()
    }

    fn declarative(&self) -> bool {
        let local = entry(&self.config["elements"], HTML, "template").unwrap_or(&Json::Null);
        self.keep(HTML, "template")
            && self.attribute(local, "", "shadowrootmode")
            && entry(
                &self.config["replaceWithChildrenElements"],
                HTML,
                "template",
            )
            .is_none()
    }

    fn apply(&self, dom: &mut Dom, root: NodeId) {
        let c = &self.config;
        let remove_urls = self.safe || c["javascriptURLs"] != true;
        let mut parents = vec![root];
        while let Some(parent) = parents.pop() {
            let mut next = dom.first_child(parent);
            let mut previous_text = None;
            while let Some(id) = next {
                next = dom.next_sibling(id);
                let remove = match dom.kind(id) {
                    NodeKind::Text(_) => {
                        if let Some(prev) = previous_text {
                            let text = dom.node(id).as_text().unwrap().to_owned();
                            if let NodeKind::Text(value) = &mut dom.node_mut(prev).kind {
                                value.push_str(&text);
                            }
                            dom.remove_subtree(id);
                        } else {
                            previous_text = Some(id);
                        }
                        continue;
                    }
                    NodeKind::Comment(_) => c["comments"] != true,
                    NodeKind::ProcessingInstruction { target, .. } => {
                        let has = |items: &Json| {
                            items.as_array().is_some_and(|list| {
                                list.iter().any(|v| v["target"].as_str() == Some(target))
                            })
                        };
                        has(&c["removeProcessingInstructions"])
                            || (c["processingInstructions"].is_array()
                                && !has(&c["processingInstructions"]))
                    }
                    NodeKind::Element(el) => {
                        let ns = &*el.name.ns;
                        let tag = &*el.name.local;
                        if entry(&c["replaceWithChildrenElements"], ns, tag).is_some()
                            && !(self.safe && unsafe_element(ns, tag))
                        {
                            let first = dom.first_child(id);
                            while let Some(child) = dom.first_child(id) {
                                dom.insert_before(parent, child, Some(id));
                            }
                            next = first.or(next);
                            true
                        } else if !self.keep(ns, tag) {
                            true
                        } else {
                            let local = entry(&c["elements"], ns, tag).unwrap_or(&Json::Null);
                            parents.push(id);
                            parents.extend(el.template_contents);
                            parents.extend(el.shadow_root);
                            if !el.attrs.is_empty() {
                                let el = dom.element_mut(id).unwrap();
                                let ns = &*el.name.ns;
                                let tag = &*el.name.local;
                                el.attrs.retain(|a| {
                                    self.attribute(local, &a.name.ns, &a.name.local)
                                        && !(remove_urls && unsafe_url(ns, tag, a))
                                });
                                if el.is_value.is_some() && !el.has_attr("is") {
                                    dom.set_is_value(id, None);
                                }
                            }
                            false
                        }
                    }
                    _ => false,
                };
                if remove {
                    dom.remove_subtree(id);
                } else {
                    previous_text = None;
                }
            }
        }
    }
}

fn scripts_enabled(input: &JsValue, ctx: &mut Context) -> JsResult<bool> {
    let options = dictionary_object(input, "HTML parsing options")?;
    Ok(dictionary_member(&options, "runScripts", ctx)?.is_some_and(|v| v.to_boolean()))
}

fn vetted_options(
    input: &JsValue,
    label: &str,
    ctx: &mut Context,
) -> JsResult<Option<ParserOptions>> {
    if let Some(obj) = input.as_object()
        && let Some(data) = obj.downcast_ref::<ParserOptions>()
    {
        return Ok(Some(data.clone()));
    }
    let Some(callback) = trusted_types::parser_callback(ctx) else {
        return Ok(None);
    };
    let extra = [
        js_string!("TrustedHTMLParserOptions").into(),
        JsString::from(label).into(),
    ];
    vet_options(&callback, input, &extra, ctx).map(Some)
}

// Parser-created scripts normally stay inert. Only the ordinary descendants
// of a fragment with the runScripts flag are eligible for connection steps.
// Template contents have their own document and must remain inert.
fn prepare_fragment(
    context: NodeId,
    markup: &str,
    options: &ParserOptions,
    ctx: &mut Context,
) -> NodeId {
    let rt = runtime(ctx);
    let arena = &rt.page.dom;
    let fragment = catpaw_dom::html::parse_fragment_with_shadow(
        arena,
        markup,
        context,
        true,
        options.filter.as_ref().is_none_or(Filter::declarative),
    );
    let mut dom = arena.borrow_mut();
    if let Some(filter) = &options.filter {
        filter.apply(&mut dom, fragment);
    }
    if options.run_scripts && !dom.is_html_element(context, "template") {
        let scripts: Vec<_> = dom
            .descendants(fragment)
            .filter(|&id| {
                dom.element(id).is_some_and(|el| {
                    matches!(&*el.name.ns, HTML | SVG) && &*el.name.local == "script"
                })
            })
            .collect();
        for id in scripts {
            let el = dom.element_mut(id).unwrap();
            el.script_already_started = false;
            el.script_force_async = true;
        }
    }
    fragment
}

#[derive(Trace, Finalize, JsData)]
struct StreamOptions(ParserOptions);

// These two operations live only on the private positional sink holder.
// In particular, a stream's snapshot is not a TrustedHTMLParserOptions
// token and cannot authorize another insertion.
fn start_stream(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let input = arg(args, 0);
    let label = string_from_js(arg(args, 1), ctx)?;
    let safe = !label.ends_with("Unsafe");
    let target = node_from_js(arg(args, 3), I::Node, ctx)?;
    let supplied = input
        .as_object()
        .and_then(|o| o.downcast_ref::<ParserOptions>().map(|x| x.clone()));
    let vetted = if safe {
        None
    } else if let Some(allowed) =
        catpaw_web::csp::peer_trusted_sink(&runtime(ctx).page, target, &label, supplied.is_some())
    {
        if !allowed {
            return Err(type_error("Trusted HTML parser options required"));
        }
        supplied
    } else {
        let vetted = vetted_options(input, &label, ctx)?;
        let rt = runtime(ctx);
        if vetted.is_none()
            && catpaw_web::csp::trusted_sinks(&rt.page)
            && !catpaw_web::csp::report_untrusted_input(&rt.page, &label, "")
        {
            return Err(type_error("Trusted HTML parser options required"));
        }
        vetted
    };
    // Policy callbacks may change the tree. Check the insertion context
    // after vetting, but before validating an untrusted sanitizer config.
    arg(args, 2)
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), &[], ctx)?;
    let options = match vetted {
        Some(options) => options,
        None => ParserOptions {
            run_scripts: !safe && scripts_enabled(input, ctx)?,
            filter: Filter::read(input, safe, false, ctx)?,
        },
    };
    let run_scripts = options.run_scripts;
    let state = JsObject::from_proto_and_data(None, StreamOptions(options));
    state.insert_property(js_string!("runScripts"), hidden_descriptor(run_scripts));
    Ok(state.into())
}

fn stream_fragment(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let context = node_from_js(arg(args, 0), I::Element, ctx)?;
    let input = string_from_js(arg(args, 1), ctx)?;
    let state = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
    let options = state
        .downcast_ref::<StreamOptions>()
        .ok_or_else(illegal_invocation)?;
    let fragment = prepare_fragment(context, &input, &options.0, ctx);
    let parent = node_from_js(arg(args, 3), I::Node, ctx)?;
    with_cx(ctx, |cx| Web::prepare_html_fragment(cx, fragment, parent));
    Ok(runtime(ctx).wrap_node(fragment, ctx))
}

pub(super) fn install(ctx: &Context, holder: &JsObject, iface: I, names: &[&'static str]) {
    if iface == I::Element && names.contains(&"appendHTML") {
        for (name, op) in [
            ("startStream", NativeFunction::from_fn_ptr(start_stream)),
            (
                "streamFragment",
                NativeFunction::from_fn_ptr(stream_fragment),
            ),
        ] {
            holder.insert_property(
                JsString::from(name),
                hidden_descriptor(function(ctx, op, name, 3, false)),
            );
        }
    }
    for &method in names {
        let op = NativeFunction::from_copy_closure(move |this, args, ctx| {
            parse(this, args, ctx, iface, method)
        });
        holder.insert_property(
            JsString::from(method),
            method_descriptor(function(ctx, op, method, 1, false)),
        );
    }
}

fn parse(
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
    iface: I,
    method: &'static str,
) -> JsResult<JsValue> {
    let document = iface == I::Document;
    let safe = !method.ends_with("Unsafe");
    let op = method.strip_suffix("Unsafe").unwrap_or(method);
    require_args(args, 1, method)?;
    let receiver = if document {
        None
    } else {
        Some(this_node(this, iface, ctx)?)
    };
    let rt = runtime(ctx);
    let adjacent = matches!(op, "beforeHTML" | "afterHTML" | "replaceWithHTML");
    let label = format!("{} {method}", if adjacent { "Node" } else { iface.name() });
    let input = arg(args, 1);
    let trusted = if safe {
        None
    } else {
        vetted_options(input, &label, ctx)?
    };
    let mut sanitizer = None;
    let (mut options, markup) = if let Some(options) = trusted {
        (options, string_from_js(arg(args, 0), ctx)?)
    } else {
        let run_scripts = !safe
            && (adjacent || matches!(op, "appendHTML" | "prependHTML"))
            && scripts_enabled(input, ctx)?;
        let dict = dictionary_object(input, "HTML parsing options")?;
        let member = dictionary_member(&dict, "sanitizer", ctx)?;
        let markup = if safe {
            string_from_js(arg(args, 0), ctx)?
        } else {
            if (member.is_some() || run_scripts)
                && catpaw_web::csp::trusted_sinks(&rt.page)
                && !catpaw_web::csp::report_untrusted_input(&rt.page, &label, "")
            {
                return Err(type_error("Trusted HTML parser options required"));
            }
            trusted_types::sink(arg(args, 0), 0, &label, false, ctx)?
        };
        sanitizer = Some(member);
        (
            ParserOptions {
                filter: None,
                run_scripts,
            },
            markup,
        )
    };
    let arena = &rt.page.dom;
    let version = arena.borrow().version();
    let value = if let Some(node) = receiver {
        with_ce_reactions(ctx, |ctx| {
            let (parent, context, target) = {
                let dom = arena.borrow();
                let parent = if adjacent {
                    let Some(parent) = dom.parent(node) else {
                        return Ok(JsValue::undefined());
                    };
                    parent
                } else {
                    node
                };
                let context = match dom.kind(parent) {
                    NodeKind::DocumentFragment(catpaw_dom::FragmentKind::TemplateContents {
                        host,
                    }) => *host,
                    _ => dom.shadow_host(parent).unwrap_or(parent),
                };
                if !dom.is_element(context)
                    || (adjacent && dom.is_html_element(parent, "template"))
                    || (op != "setHTML" && dom.is_html_element(context, "html"))
                {
                    drop(dom);
                    return Err(exception_to_js(
                        Exception::hierarchy_request(
                            "The parent cannot be used as a fragment context",
                        ),
                        ctx,
                    ));
                }
                let el = dom.element(context).unwrap();
                if safe && matches!(&*el.name.ns, HTML | SVG) && &*el.name.local == "script" {
                    return Ok(JsValue::undefined());
                }
                let target = dom
                    .element(parent)
                    .and_then(|e| e.template_contents)
                    .unwrap_or(parent);
                (parent, context, target)
            };
            if let Some(value) = sanitizer {
                options.filter = Filter::snapshot(value, safe, op == "setHTML", ctx)?;
            }
            let fragment = prepare_fragment(context, &markup, &options, ctx);
            let result = with_cx(ctx, |cx| {
                Web::prepare_html_fragment(cx, fragment, parent);
                let nodes = vec![NodeOrString::Node(fragment)];
                match op {
                    "beforeHTML" => Web::before(cx, node, nodes),
                    "afterHTML" => Web::after(cx, node, nodes),
                    "replaceWithHTML" => Web::replace_with(cx, node, nodes),
                    "appendHTML" => Web::append(cx, target, nodes),
                    "prependHTML" => Web::prepend(cx, target, nodes),
                    _ => Web::replace_children(cx, target, nodes),
                }
            });
            ret(result, ctx)
        })?
    } else {
        if let Some(value) = sanitizer {
            options.filter = Filter::snapshot(value, safe, false, ctx)?;
        }
        let filter = options.filter.as_ref();
        let doc = if filter.is_some_and(|f| !f.declarative()) {
            let doc = arena
                .borrow_mut()
                .create_document(catpaw_dom::DocumentData {
                    url: Some(rt.page.url.borrow().clone()),
                    ..Default::default()
                });
            catpaw_dom::html::parse_document_with_shadow(
                arena,
                doc,
                &markup,
                &catpaw_dom::HtmlParseOptions {
                    scripting_enabled: false,
                    ..Default::default()
                },
                false,
            );
            doc
        } else {
            with_cx(ctx, |cx| {
                catpaw_web::element::parse_html_unsafe(cx, &markup)
            })
        };
        if let Some(filter) = filter {
            filter.apply(&mut arena.borrow_mut(), doc);
        }
        rt.wrap_node(doc, ctx)
    };
    if markup.contains("shadowrootreferencetarget") {
        remember_reference_targets(&rt, version);
    }
    Ok(value)
}
