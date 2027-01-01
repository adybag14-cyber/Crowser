//! Boa bindings for the CatPaw web platform.
//!
//! This crate connects `catpaw-web` (the DOM and Web APIs in plain Rust) to
//! the Boa JavaScript engine:
//!
//! - [`generated`] is the glue `cargo xtask bindgen` emits from Web IDL: one
//!   native function per attribute accessor and operation, converting
//!   arguments and results and calling the `catpaw_web::generated` traits.
//! - [`rt`] is the runtime that glue is written against: wrappers,
//!   conversions, and the installation of interfaces into a realm.
//! - [`BoaPage`] owns a Boa context set up for one page.

mod crypto;
pub mod generated;
mod host;
mod modules;
pub mod rt;
mod seeds;

use std::rc::Rc;

use boa_engine::builtins::promise::{OperationType, Promise};
use boa_engine::context::HostHooks;
use boa_engine::context::time::{Clock, JsInstant};
use boa_engine::job::PromiseJob;
pub use boa_engine::vm::coverage::ScriptInfo;
use boa_engine::{Context, JsObject, JsValue, Source, js_string};
use catpaw_js::Value;
use catpaw_js_boa::{Jobs, inspect};
use catpaw_web::{Cx, PageState};
use timezone_provider::{
    experimental_tzif::ZeroCompiledTzdbProvider,
    provider::{TimeZoneId, TimeZoneProvider},
};

pub use crate::rt::Realm;

use crate::rt::{Prelude, Runtime};

/// The locale `Intl` uses when script names none, if the page's languages
/// offer none that parses.
const FALLBACK_LOCALE: &str = "en-US";

const PRELUDE: &str = include_str!("prelude.js");

/// How deep script calls may nest. The engine's default (512) is far below
/// what real pages need.
const RECURSION_LIMIT: usize = 3_000;
const STACK_SIZE_LIMIT: usize = 1024 * 256;

/// `Date` and friends read the page clock, so virtual time is consistent
/// across `Date.now()`, `performance.now()` and timers.
struct PageClock(Rc<catpaw_web::clock::Clock>);

impl Clock for PageClock {
    fn now(&self) -> JsInstant {
        let ms = self.0.peek().max(0.0);
        JsInstant::new((ms / 1000.0) as u64, ((ms % 1000.0) * 1_000_000.0) as u32)
    }

    fn system_time_millis(&self) -> i64 {
        self.0.unix_ms() as i64
    }
}

struct Hooks {
    /// The page's time zone, as seconds east of UTC.
    utc_offset_seconds: i32,
    zone: std::cell::RefCell<Option<(ZeroCompiledTzdbProvider<'static>, TimeZoneId)>>,
}

/// A time zone `minutes` east of UTC as `Intl` names it (`+05:30`); `None`
/// for UTC, its default.
fn offset_time_zone(minutes: i32) -> Option<String> {
    if minutes == 0 {
        return None;
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.unsigned_abs();
    Some(format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60))
}

impl HostHooks for Hooks {
    fn resolve_lazy_global(
        &self,
        name: &boa_engine::JsString,
        context: &mut Context,
    ) -> boa_engine::JsResult<bool> {
        rt::resolve_lazy_global(name, context)
    }

    fn delete_lazy_global(
        &self,
        name: &boa_engine::JsString,
        context: &mut Context,
    ) -> bool {
        rt::delete_lazy_global(name, context)
    }

    fn lazy_global_keys(&self, context: &mut Context) -> Vec<boa_engine::JsString> {
        rt::lazy_global_keys(context)
    }

    fn trusted_script_source(&self, value: &boa_engine::JsValue) -> Option<boa_engine::JsString> {
        rt::trusted_types::token(value, 1)
    }
    fn check_dynamic_source(
        &self,
        prefix: Option<&str>,
        parameters: &[boa_engine::JsString],
        body: &boa_engine::JsString,
        trusted: bool,
        context: &mut Context,
    ) -> boa_engine::JsResult<()> {
        if trusted {
            return Ok(());
        }
        if let Some(rt) = rt::try_runtime(context)
            && !rt.inspector_turn.get()
            && catpaw_web::csp::trusted_sinks(&rt.page)
        {
            rt::trusted_types::dynamic(prefix, parameters, body, context)?;
        }
        Ok(())
    }

    fn ensure_can_compile_strings(
        &self,
        _realm: boa_engine::realm::Realm,
        _parameters: &[boa_engine::JsString],
        _body: &boa_engine::JsString,
        _direct: bool,
        context: &mut Context,
    ) -> boa_engine::JsResult<()> {
        if let Some(rt) = rt::try_runtime(context)
            && !rt.inspector_turn.get()
            && !catpaw_web::csp::allow_compile(&rt.page)
        {
            return Err(boa_engine::JsNativeError::eval()
                .with_message(
                    "Refused to evaluate a string under the document's Content Security Policy",
                )
                .into());
        }
        Ok(())
    }

    /// `Date` shows local time in the page's configured zone, never the
    /// host's: a run prints the same dates wherever it runs, and sites
    /// learn nothing of the machine's zone.
    fn local_timezone_offset_seconds(&self, unix_time_seconds: i64) -> i32 {
        if let Some((provider, id)) = self.zone.borrow().as_ref()
            && let Ok(offset) = provider.transition_nanoseconds_for_utc_epoch_nanoseconds(
                *id,
                i128::from(unix_time_seconds) * 1_000_000_000,
            )
        {
            return offset.0 as i32;
        }
        self.utc_offset_seconds
    }

    fn promise_rejection_tracker(
        &self,
        promise: &JsObject<Promise>,
        operation: OperationType,
        context: &mut Context,
    ) {
        let Some(rt) = rt::try_runtime(context) else {
            return;
        };
        if let Some(boa_engine::vm::ActiveRunnable::Script(script)) =
            context.get_active_script_or_module()
            && script.errors_muted()
        {
            return;
        }
        match operation {
            OperationType::Reject => rt.rejections.borrow_mut().push(promise.clone().upcast()),
            OperationType::Handle => {
                let object = promise.clone().upcast();
                rt.rejections
                    .borrow_mut()
                    .retain(|p| !JsObject::equals(p, &object));
                if !promise.borrow_mut().data_mut().take_rejection_notice() {
                    return;
                }
                let Ok(p) = boa_engine::object::builtins::JsPromise::from_object(object.clone())
                else {
                    return;
                };
                let boa_engine::builtins::promise::PromiseState::Rejected(reason) = p.state()
                else {
                    return;
                };
                catpaw_web::event_loop::queue_task(
                    &rt.page,
                    "promise rejection handled",
                    move |cx| {
                        let value = Value::Opaque(rt::root(object.into()));
                        let reason = Value::Opaque(rt::root(reason));
                        catpaw_web::events::report_handled_rejection(cx, value, reason);
                    },
                );
            }
        }
    }
}

/// A Boa context set up as the script environment of one page.
pub struct BoaPage {
    isolated: bool,
    pub inspector_mapper: Option<(String, catpaw_js::Callback)>,
    hooks: Rc<Hooks>,
    context: Rc<std::cell::RefCell<Context>>,
    runtime: Rc<Runtime>,
}

impl BoaPage {
    /// Creates the realm for `page`: the global object becomes its
    /// `Window`, and every window interface in the binding manifest is
    /// installed. Dates show the page's time zone (`Intl`'s too), `Intl`
    /// defaults to its first language, and in a seeded run (`random_seed`)
    /// `Math.random` and `crypto` draw from sequences of the realm's own.
    pub fn new(page: Rc<PageState>) -> Result<Self, String> {
        Self::with_realm(page, Realm::Window, false)
    }

    /// A fresh global and wrapper cache for a debugger world. The owning
    /// page retains its main window, channels and native microtask queue.
    pub fn isolated(&self) -> Result<Self, String> {
        let isolated = Self::with_realm(self.page().clone(), Realm::Window, true)?;
        isolated
            .runtime
            .main_world
            .replace(Rc::downgrade(&self.context));
        Ok(isolated)
    }

    /// Creates the realm of a dedicated worker whose state is `page`: the
    /// global object becomes its `DedicatedWorkerGlobalScope`, with the
    /// worker interfaces.
    pub fn new_worker(page: Rc<PageState>) -> Result<Self, String> {
        Self::with_realm(page, Realm::Worker, false)
    }

    fn with_realm(page: Rc<PageState>, realm: Realm, isolated: bool) -> Result<Self, String> {
        if !isolated {
            catpaw_web::channels::attach(&page);
        }
        let jobs = Jobs::new();
        jobs.set_idle(Box::new(|ctx| {
            rt::with_cx(ctx, |cx| {
                catpaw_web::net::deliver(cx, Some(std::time::Duration::from_millis(50))) > 0
            })
        }));
        let hooks = Rc::new(Hooks {
            utc_offset_seconds: page.config.timezone_offset_minutes.saturating_mul(60),
            zone: Default::default(),
        });
        let mut context = Context::builder()
            .job_executor(jobs.clone())
            .clock(Rc::new(PageClock(page.clock.clone())))
            .host_hooks(hooks.clone())
            .module_loader(Rc::new(modules::PageModuleLoader::new(page.clone())))
            .build()
            .map_err(|e| format!("failed to create a script context: {e}"))?;
        let limits = context.runtime_limits_mut();
        limits.set_recursion_limit(RECURSION_LIMIT);
        limits.set_stack_size_limit(STACK_SIZE_LIMIT);

        // The page's languages, not the host's, decide how numbers and
        // dates are written when script asks for no locale.
        let language = page
            .config
            .languages
            .iter()
            .map(String::as_str)
            .find(|language| !language.trim().is_empty())
            .unwrap_or(FALLBACK_LOCALE);
        let language = page.config.locale_override.as_deref().unwrap_or(language);
        if context.set_default_locale(Some(language)).is_err() {
            context
                .set_default_locale(Some(FALLBACK_LOCALE))
                .map_err(|e| format!("failed to set the default locale: {e}"))?;
        }
        // `Intl` shows dates in the page's time zone too (`Date` has it from
        // the hooks). An offset no time zone has (beyond 18 hours) leaves it
        // in UTC.
        if let Some(zone) = offset_time_zone(page.config.timezone_offset_minutes) {
            let _ = context.set_default_time_zone(Some(&zone));
        }

        // Random sequences of the realm's own (see `seeds`); `crypto`'s is
        // set up once the realm stands.
        let seed = seeds::realm_seed(&page, realm);
        context
            .realm()
            .set_random_seed(seed.map(|seed| seed.rotate_left(17)));

        // Microtasks the page queues itself run in order with script's.
        if !isolated {
            let queue = jobs.clone();
            page.set_microtask_queue(move |task| {
                queue.enqueue_microtask(PromiseJob::new(move |ctx| {
                    rt::with_cx(ctx, task);
                    Ok(JsValue::undefined())
                }));
            });
        }
        let runtime = Runtime::new(page, jobs);
        runtime.attach(&mut context);
        rt::install(&mut context, &runtime, realm)
            .map_err(|e| format!("failed to install the bindings: {e}"))?;

        boa_engine::Script::register_host_expression(None, PRELUDE);
        let exports = boa_engine::Script::parse_host_expression(PRELUDE, None, &mut context)
            .and_then(|script| script.evaluate(&mut context))
            .map_err(|e| format!("failed to evaluate the prelude: {e}"))?;
        let exports = exports
            .as_object()
            .ok_or("the prelude did not return its exports")?;
        let mut export = |name: &'static str| -> Result<JsObject, String> {
            exports
                .get(rt::intern_str(name), &mut context)
                .ok()
                .and_then(|v| v.as_object())
                .ok_or_else(|| format!("the prelude does not export `{name}`"))
        };
        *runtime.prelude.borrow_mut() = Some(Prelude {
            dom_exception: export("DOMException")?,
            is_dom_exception: export("isDOMException")?,
            quota_error: export("QuotaExceededError")?,
            make_cloner: export("makeCloner")?,
            make_editor: export("makeEditor")?,
            evaluate_json: export("evaluateJson")?,
            editor: None,
            structured_clone: None,
            message_codec: None,
            descriptors: export("descriptors")?,
            json_parse: export("jsonParse")?,
            json_stringify: export("jsonStringify")?,
        });
        rt::exception_constants(&mut context, &runtime)
            .map_err(|e| format!("DOM exception constants: {e}"))?;
        // `globalThis` must be the global object scripts see as `window`
        // or `self`.
        debug_assert!(
            context
                .global_object()
                .has_property(
                    js_string!(match realm {
                        Realm::Window => "window",
                        Realm::Worker => "self",
                    }),
                    &mut context
                )
                .unwrap_or(false)
        );
        if !isolated {
            catpaw_web::crypto::seed_realm(&runtime.page, seed);
        }
        let context = Rc::new(std::cell::RefCell::new(context));
        runtime.context.replace(Rc::downgrade(&context));
        if !isolated && realm == Realm::Window {
            runtime.page.frames.publish_realm(&context);
        }
        let zone = runtime.page.config.timezone_name.clone();
        let mut page = Self {
            isolated,
            inspector_mapper: None,
            context,
            runtime,
            hooks,
        };
        if let Some(zone) = zone {
            page.set_time_zone(Some(&zone))?;
        }
        Ok(page)
    }

    pub fn install_service_globals(
        &mut self,
        scope: &url::Url,
        client: &url::Url,
    ) -> Result<JsObject, String> {
        let context = &mut *self.context.borrow_mut();
        if let Some(loader) = context.downcast_module_loader::<modules::PageModuleLoader>() {
            loader.service_scope();
        }
        let factory = context
            .eval(Source::from_bytes(include_str!(
                "extensions/service-scope.js"
            )))
            .map_err(|e| e.to_string())?;
        let init = factory
            .as_callable()
            .ok_or("Invalid service worker scope")?;
        let start = init
            .call(
                &JsValue::undefined(),
                &[
                    boa_engine::JsString::from(scope.as_str()).into(),
                    boa_engine::JsString::from(client.as_str()).into(),
                ],
                context,
            )
            .map_err(|e| e.to_string())?;
        start
            .as_callable()
            .ok_or_else(|| "Service worker failed to initialize".to_string())
    }

    pub fn start_service_worker(&mut self, start: JsObject) -> Result<(), String> {
        if let Some(error) = self.runtime.page.errors.borrow().first() {
            return Err(error.clone());
        }
        start
            .call(&JsValue::undefined(), &[], &mut self.context.borrow_mut())
            .map_err(|e| e.to_string())?;
        self.with_cx(|cx| cx.checkpoint());
        Ok(())
    }

    pub fn init_shared_worker(&mut self) -> Result<(), String> {
        self.context
            .borrow_mut()
            .eval(Source::from_bytes(include_str!(
                "extensions/shared-global.js"
            )))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Publish an inert, same-origin document view when a child finishes loading.
    /// No handles into the child's realm cross this boundary.
    pub fn present_frame(
        &mut self,
        owner: catpaw_dom::NodeId,
        document: Option<(url::Url, Rc<std::cell::RefCell<catpaw_dom::Dom>>)>,
    ) {
        let rt = &self.runtime;
        // A paused parser may have already published a same-origin view.
        // Preserve that document's identity at completion. A denied view
        // always goes through prepare_view to revoke earlier access.
        if let Some((_, source)) = &document
            && rt.page.frames.viewing_source(owner, source)
        {
            catpaw_web::frames::refresh_presented(&rt.page, owner);
            return;
        }
        let initial_blank = document
            .as_ref()
            .is_some_and(|(url, _)| catpaw_web::frames::is_initial_blank(url));
        let existing = rt
            .page
            .frames
            .prepare_view(owner, document.is_some(), initial_blank);
        if let Some((url, source)) = document {
            if let Some(doc) = existing {
                if initial_blank {
                    let mut parent = rt.page.dom.borrow_mut();
                    if let Some(data) = parent.document_data_of_mut(doc) {
                        data.url = Some(url);
                    }
                    catpaw_web::frames::sync_initial_document(
                        &mut source.borrow_mut(),
                        &parent,
                        doc,
                    );
                }
            } else {
                let doc = catpaw_web::frames::import_document(&rt.page, &source.borrow(), url);
                rt.page.frames.register_view(owner, doc);
                rt.page
                    .frames
                    .register_mirror(doc, &rt.page.dom.borrow(), &source);
            }
        }
    }

    pub fn page(&self) -> &Rc<PageState> {
        &self.runtime.page
    }

    pub fn runtime(&self) -> &Rc<Runtime> {
        &self.runtime
    }

    /// CDP Runtime bindings enqueue one string payload in their own realm.
    /// Script never gets access to the controller or the delivery queue.
    pub fn add_inspector_binding(&mut self, name: &str) -> Result<(), String> {
        use boa_engine::{JsNativeError, JsString, NativeFunction};
        let key = JsString::from(name);
        let function = NativeFunction::from_copy_closure_with_captures(
            |_, args, name: &JsString, ctx| {
                let [value] = args else {
                    return Err(JsNativeError::typ()
                        .with_message("Expected one string argument")
                        .into());
                };
                let payload = value.as_string().ok_or_else(|| {
                    JsNativeError::typ().with_message("Expected a string argument")
                })?;
                let runtime = rt::runtime(ctx);
                let mut calls = runtime.page.binding_calls.borrow_mut();
                if calls.len() >= 1024 || payload.len() > 1024 * 1024 {
                    return Err(JsNativeError::range()
                        .with_message("Too many debugger binding messages")
                        .into());
                }
                let text = payload.to_std_string_lossy();
                if calls
                    .iter()
                    .map(|(key, data)| key.len() + data.len())
                    .sum::<usize>()
                    + text.len()
                    > 4 * 1024 * 1024
                {
                    return Err(JsNativeError::range()
                        .with_message("Debugger binding message limit exceeded")
                        .into());
                }
                calls.push((name.to_std_string_lossy(), text));
                Ok(JsValue::undefined())
            },
            key.clone(),
        );
        self.context()
            .register_global_builtin_callable(key, 1, function)
            .map_err(|e| e.to_string())
    }

    /// The underlying engine context.
    pub fn context(&mut self) -> std::cell::RefMut<'_, Context> {
        self.context.borrow_mut()
    }

    pub fn position_changed(&mut self) -> Result<(), String> {
        rt::position_changed(&mut self.context()).map_err(|e| e.to_string())
    }

    /// Change both Date and Intl through the same bundled IANA rules.
    pub fn set_time_zone(&mut self, zone: Option<&str>) -> Result<(), String> {
        let named = if let Some(name) = zone {
            let provider = ZeroCompiledTzdbProvider::default();
            let id = provider
                .get(name.as_bytes())
                .map_err(|_| "Invalid timezone ID".to_owned())?;
            Some((provider, id))
        } else {
            None
        };
        let offset = offset_time_zone(self.runtime.page.config.timezone_offset_minutes);
        self.context
            .borrow_mut()
            .set_default_time_zone(zone.or(offset.as_deref()))
            .map_err(|error| error.to_string())?;
        self.hooks.zone.replace(named);
        Ok(())
    }

    /// Runs `f` with the page context: the entry point for everything the
    /// embedder does to the page (loading, running the event loop, ...).
    pub fn with_cx<R>(&mut self, f: impl FnOnce(&mut Cx<'_>) -> R) -> R {
        rt::with_cx(&mut self.context.borrow_mut(), f)
    }

    /// Evaluates `source` as a classic script and returns its completion
    /// value, or a description of the exception it threw.
    pub fn eval(&mut self, source: &str) -> Result<Value, String> {
        let url = self.runtime.page.url.borrow().to_string();
        self.with_cx(|cx| match cx.script.eval_script(source, &url, 1) {
            Ok(value) => Ok(value),
            Err(e) => Err(cx.script.describe_exception(&e)),
        })
    }

    /// Pass source as an argument to the realm's indirect-eval bridge.
    /// Using the normal callback path retains interruption and script budgets.
    pub fn eval_json(&mut self, source: &str) -> Result<Value, String> {
        self.eval_bridge(&[Value::String(source.to_owned())])
    }

    /// Supply native node handles directly as Classic command arguments.
    pub fn run_driver_script(
        &mut self,
        source: &str,
        args: Vec<Value>,
        asynchronous: bool,
    ) -> Result<Value, String> {
        self.eval_bridge(&[
            Value::String(source.to_owned()),
            Value::Array(args),
            Value::Bool(asynchronous),
            Value::String(include_str!("extensions/driver_values.js").to_owned()),
        ])
    }

    fn eval_bridge(&mut self, args: &[Value]) -> Result<Value, String> {
        let evaluate = self
            .runtime
            .prelude
            .borrow()
            .as_ref()
            .ok_or("Missing page prelude")?
            .evaluate_json
            .clone();
        let callback = catpaw_js::Callback {
            root: rt::root(evaluate.into()),
            kind: catpaw_js::CallbackKind::Function,
        };
        // This bridge evaluates a host command. Restore the page policy
        // before a queued task, timer or promise continuation can run.
        let previous = self.runtime.inspector_turn.replace(true);
        let result = self.with_cx(|cx| {
            cx.script
                .call(&callback, &Value::Undefined, args)
                .map_err(|e| cx.script.describe_exception(&e))
        });
        self.runtime.inspector_turn.set(previous);
        result
    }

    /// Evaluates `source` and renders the result the way a console would.
    pub fn eval_to_string(&mut self, source: &str) -> Result<String, String> {
        let value = self.eval(source)?;
        Ok(self.with_cx(|cx| cx.script.display(std::slice::from_ref(&value))))
    }

    /// Fast-path serialization for plain ordinary arrays and objects under
    /// CDP `returnByValue: true` without invoking the JS remote mapper.
    pub fn try_serialize_plain_json(&mut self, value: &Value) -> Option<String> {
        let Value::Opaque(root) = value else {
            return None;
        };
        let js_val = rt::rooted(root);
        let obj = js_val.as_object()?;
        let ctx = self.context.borrow();
        let arr_proto = ctx.intrinsics().constructors().array().prototype();
        let obj_proto = ctx.intrinsics().constructors().object().prototype();
        let to_json_key = boa_engine::property::PropertyKey::String(js_string!("toJSON"));
        if arr_proto.borrow().properties().contains_key(&to_json_key)
            || obj_proto.borrow().properties().contains_key(&to_json_key)
        {
            return None;
        }
        fn push_json_str(out: &mut String, s: &str) {
            out.push('"');
            for ch in s.chars() {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\x08' => out.push_str("\\b"),
                    '\x0c' => out.push_str("\\f"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => {
                        use std::fmt::Write;
                        let _ = write!(out, "\\u{:04x}", c as u32);
                    }
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        fn write_val(
            val: &JsValue,
            arr_proto: &JsObject,
            obj_proto: &JsObject,
            to_json_key: &boa_engine::property::PropertyKey,
            out: &mut String,
            depth: u8,
            budget: &mut usize,
            in_array: bool,
        ) -> bool {
            if *budget == 0 || depth > 8 {
                return false;
            }
            *budget -= 1;
            if val.is_undefined() {
                if in_array {
                    out.push_str("null");
                    return true;
                }
                return false;
            }
            if val.is_null() {
                out.push_str("null");
                return true;
            }
            if let Some(b) = val.as_boolean() {
                out.push_str(if b { "true" } else { "false" });
                return true;
            }
            if let Some(i) = val.as_i32() {
                use std::fmt::Write;
                let _ = write!(out, "{i}");
                return true;
            }
            if let Some(n) = val.as_number() {
                if !n.is_finite() {
                    out.push_str("null");
                    return true;
                }
                if n == 0.0 {
                    out.push('0');
                    return true;
                }
                use std::fmt::Write;
                if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0 {
                    let _ = write!(out, "{}", n as i64);
                } else {
                    // Keep ECMAScript's shortest representation for floats.
                    return false;
                }
                return true;
            }
            if let Some(s) = val.as_string() {
                let Ok(text) = s.to_std_string() else {
                    return false;
                };
                push_json_str(out, &text);
                return true;
            }
            let Some(obj) = val.as_object() else {
                return false;
            };
            // Boa uses distinct native data for arrays. Checking OrdinaryObject
            // first would make the dense array branch below unreachable.
            let is_arr = obj.is_array();
            if !is_arr && !obj.is_ordinary() {
                return false;
            }
            let proto = obj.prototype();
            let proto_ok = if is_arr {
                proto
                    .as_ref()
                    .is_some_and(|p| JsObject::equals(p, arr_proto))
                    && arr_proto
                        .prototype()
                        .is_some_and(|p| JsObject::equals(&p, obj_proto))
            } else {
                proto.is_none() || proto.as_ref().is_some_and(|p| JsObject::equals(p, obj_proto))
            };
            if !proto_ok {
                return false;
            }
            let borrowed = obj.borrow();
            let props = borrowed.properties();
            if props.contains_key(to_json_key) {
                return false;
            }
            if is_arr {
                let Some(len_desc) = props.get(&boa_engine::property::PropertyKey::String(
                    js_string!("length"),
                )) else {
                    return false;
                };
                let Some(len_f) = len_desc.value().and_then(JsValue::as_number) else {
                    return false;
                };
                let len = len_f as usize;
                if len > 256 || len > *budget {
                    return false;
                }
                out.push('[');
                for i in 0..len {
                    if i > 0 {
                        out.push(',');
                    }
                    let Some(desc) = props.get(&boa_engine::property::PropertyKey::from(i as u32))
                    else {
                        // Holes use Get, which may find an inherited accessor.
                        return false;
                    };
                    let Some(elem) = desc.value() else {
                        return false;
                    };
                    if !write_val(
                        elem,
                        arr_proto,
                        obj_proto,
                        to_json_key,
                        out,
                        depth + 1,
                        budget,
                        true,
                    ) {
                        return false;
                    }
                }
                out.push(']');
                true
            } else {
                if props.index_property_keys().next().is_some() {
                    return false;
                }
                out.push('{');
                let mut first = true;
                for key in borrowed.shape().keys() {
                    let boa_engine::property::PropertyKey::String(ref name) = key else {
                        continue;
                    };
                    let Some(desc) = props.get(&key) else {
                        continue;
                    };
                    if desc.enumerable() != Some(true) {
                        continue;
                    }
                    let Some(val) = desc.value() else {
                        return false;
                    };
                    if val.is_undefined() || val.is_callable() || val.is_symbol() {
                        continue;
                    }
                    let Ok(kstr) = name.to_std_string() else {
                        return false;
                    };
                    if !first {
                        out.push(',');
                    }
                    first = false;
                    push_json_str(out, &kstr);
                    out.push(':');
                    if !write_val(
                        val,
                        arr_proto,
                        obj_proto,
                        to_json_key,
                        out,
                        depth + 1,
                        budget,
                        false,
                    ) {
                        return false;
                    }
                }
                out.push('}');
                true
            }
        }
        let mut out = String::with_capacity(128);
        out.push_str("{\"type\":\"object\",\"value\":");
        let mut budget = 512usize;
        if write_val(
            &JsValue::from(obj),
            &arr_proto,
            &obj_proto,
            &to_json_key,
            &mut out,
            0,
            &mut budget,
            false,
        ) {
            out.push('}');
            Some(out)
        } else {
            None
        }
    }

    /// Renders a script value the way a console would.
    pub fn display(&mut self, value: &JsValue) -> String {
        inspect::display(
            std::slice::from_ref(value),
            &mut self.context.borrow_mut(),
            &rt::describe_native,
        )
    }
}

impl Drop for BoaPage {
    fn drop(&mut self) {
        self.inspector_mapper.take();
        // Roots released by the page's teardown are dropped with it.
        rt::release_roots();
        if !self.isolated {
            catpaw_web::crypto::forget_realm(&self.runtime.page);
        }
    }
}
