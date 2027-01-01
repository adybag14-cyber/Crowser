//! `ScriptHost` on top of a Boa context: what the web platform
//! implementation can ask of the engine.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use boa_engine::builtins::promise::PromiseState;
use boa_engine::job::PromiseJob;
use boa_engine::module::Module;
use boa_engine::object::builtins::JsPromise;
use boa_engine::{Context, JsError, JsString, JsValue, NativeFunction, Script, Source};
use catpaw_js::{
    Callback, CallbackKind, Exception, Fallible, ObjectId, PromiseRef, ScriptHost, Value,
};
use catpaw_js_boa::inspect;
use catpaw_web::ConsoleLevel;
use catpaw_web::profile;

use crate::modules::PageModuleLoader;
use crate::rt::{self, IntoJs, Runtime};

fn module_principal(page: &catpaw_web::PageState) -> String {
    if let Some(origin) = page.storage_origin() {
        return origin.to_owned();
    }
    if page.workers.role().is_some() {
        let origin = page.url.borrow().origin();
        if origin.is_tuple() {
            return origin.ascii_serialization();
        }
    }
    format!("opaque:{}", page.epoch)
}

pub struct BoaHost<'a> {
    ctx: &'a mut Context,
    rt: Rc<Runtime>,
}

/// Performs a microtask checkpoint and the housekeeping that follows a task.
/// Does nothing if script is still on the stack or a checkpoint is already
/// running.
pub(crate) fn checkpoint(ctx: &mut Context, rt: &Runtime) {
    if rt.depth.get() > 0 || rt.in_checkpoint.replace(true) {
        return;
    }
    rt.jobs.checkpoint(ctx);

    // HTML queues a task for this checkpoint's rejected promises. A later
    // handler (even one installed between tasks) can make an entry obsolete.
    let rejected = std::mem::take(&mut *rt.rejections.borrow_mut());
    if !rejected.is_empty() {
        let mut pending = Vec::with_capacity(rejected.len());
        for obj in rejected {
            let Ok(promise) = JsPromise::from_object(obj.clone()) else {
                continue;
            };
            if let PromiseState::Rejected(reason) = promise.state() {
                let text = inspect::describe_thrown(&reason, ctx, &rt::describe_native);
                let object = obj
                    .downcast::<boa_engine::builtins::promise::Promise>()
                    .expect("checked promise");
                pending.push((object, reason, text));
            }
        }
        if !pending.is_empty() {
            catpaw_web::event_loop::queue_task(&rt.page, "report promise rejections", move |cx| {
                for (promise, reason, text) in pending {
                    if promise.borrow().data().has_rejection_handler() {
                        continue;
                    }
                    let value = Value::Opaque(rt::root(promise.clone().upcast().into()));
                    let reason = Value::Opaque(rt::root(reason));
                    let report = catpaw_web::events::report_unhandled_rejection(cx, value, reason);
                    if report {
                        let text = format!("Uncaught (in promise) {text}");
                        cx.page.errors.borrow_mut().push(text.clone());
                        cx.page.log(ConsoleLevel::Error, text);
                    }
                    // The promise itself is the weak-set membership bit.
                    // No browser-owned strong handle survives dispatch.
                    promise.borrow_mut().data_mut().note_unhandled_rejection();
                }
            });
        }
    }
    rt.between_tasks(ctx);
    rt.in_checkpoint.set(false);
}

impl<'a> BoaHost<'a> {
    pub fn new(ctx: &'a mut Context, rt: Rc<Runtime>) -> Self {
        Self { ctx, rt }
    }

    /// Enters script. The outermost entry starts the script budget, which
    /// the microtasks run on leaving spend from as well.
    fn enter(&mut self) {
        let depth = self.rt.depth.get();
        if depth == 0 {
            let budget = self
                .rt
                .page
                .config
                .script_budget
                .into_iter()
                .chain(self.rt.inspection_timeout.get())
                .min();
            if let Some(value) = budget {
                self.ctx.set_deadline(Some(Instant::now() + value));
            }
        }
        self.rt.depth.set(depth + 1);
    }

    /// Leaves script; when the outermost call returns, microtasks run.
    fn leave(&mut self) {
        self.rt.depth.set(self.rt.depth.get().saturating_sub(1));
        checkpoint(self.ctx, &self.rt);
        if self.rt.depth.get() == 0 {
            self.ctx.set_deadline(None);
        }
    }

    /// `Context::eval`, with parsing and compiling timed apart from running
    /// for the profile.
    fn eval_timed(&mut self, source: &str, url: &str) -> Result<JsValue, JsError> {
        let page_script = self
            .rt
            .page
            .document_state
            .borrow()
            .current_script
            .is_some();
        let cacheable = self.rt.inspector_turn.get() && self.rt.depth.get()==1 && !page_script
            && source.len()<=16*1024 && url.len()<=2048 && !url.starts_with("crowser:")
            // Tagged templates have per-script object identity.
            && !source.as_bytes().contains(&b'`');
        let cached = if cacheable {
            self.rt
                .inspector_expressions
                .borrow()
                .iter()
                .rev()
                .find(|(code, path, _)| code == source && path == url)
                .map(|(_, _, script)| script.clone())
        } else {
            None
        };
        let script = if let Some(script) = cached {
            script
        } else {
            let _span = profile::span_bytes("compile", || url.to_string(), source.len());
            let script = if !page_script && url == "crowser:inspector" {
                Script::parse_host_expression(source, Some(url), self.ctx)
            } else {
                Script::parse(
                    Source::from_bytes(source).with_path(Path::new(url)),
                    None,
                    self.ctx,
                )
            }
            .inspect_err(|_| {
                if self.rt.depth.get() == 1 {
                    self.rt.page.workers.startup_parse_error();
                }
            })?;
            if page_script
                && let Some(element) = self.rt.page.document_state.borrow().current_script
                && catpaw_web::scripting::classic_errors_muted(&self.rt.page, element, url)
            {
                script.mute_errors();
            }
            let expression = cacheable && script.is_single_expression();
            // Global lexical declarations can shadow bindings used by an
            // earlier expression. Invalidate before executing such a script.
            if !expression && !url.starts_with("crowser:") {
                self.rt.inspector_expressions.borrow_mut().clear();
            }
            let block = script.codeblock(self.ctx)?;
            if page_script {
                self.ctx.record_script(&block, source, url);
            }
            if expression {
                let mut entries = self.rt.inspector_expressions.borrow_mut();
                if entries.len() == 8 {
                    entries.pop_front();
                }
                entries.push_back((source.to_owned(), url.to_owned(), script.clone()));
            }
            script
        };
        let _span = profile::span("run", || url.to_string());
        script.evaluate(self.ctx)
    }

    fn js_value(&mut self, value: &Value) -> JsValue {
        match value {
            Value::Node(node) => self.rt.wrap_node(*node, self.ctx),
            Value::Object(id) => self.rt.wrap_object(*id, self.ctx).unwrap_or_default(),
            _ => value.clone().into_js(self.ctx).unwrap_or_default(),
        }
    }

    fn value_of(&mut self, value: &JsValue) -> Value {
        rt::value_from_js(value, self.ctx).unwrap_or_default()
    }

    fn finish(&mut self, result: Result<JsValue, JsError>) -> Fallible<Value> {
        match result {
            Ok(value) => Ok(self.value_of(&value)),
            Err(e) => Err(rt::exception_from_js(e, self.ctx)),
        }
    }

    pub(crate) fn clone_js(&mut self, args: &[JsValue]) -> Result<JsValue, JsError> {
        // No realm state crosses page boundaries. Resolve the algorithm once
        // with the original error constructors captured during bootstrap.

        let cached = self
            .rt
            .prelude
            .borrow()
            .as_ref()
            .and_then(|p| p.structured_clone.clone());
        let function = if let Some(function) = cached {
            function
        } else {
            let source = Source::from_bytes(include_str!("extensions/clone.js"));
            let factory = self.ctx.eval(source)?;
            let port = NativeFunction::from_copy_closure(|_, args, ctx| {
                use catpaw_web::{channels, generated::InterfaceId};
                let Ok(id) = rt::object_from_js(rt::arg(args, 0), InterfaceId::MessagePort, ctx)
                else {
                    return Ok(false.into());
                };
                let to = rt::arg(args, 1);
                if to.is_undefined() {
                    return Ok(channels::transferable(&rt::runtime(ctx).page, id).into());
                }
                if to.is_null() {
                    let prepared = rt::with_cx(ctx, |cx| channels::prepare_transfer(cx));
                    return rt::runtime(ctx).wrap_object(prepared, ctx);
                }
                let dest = rt::object_from_js(to, InterfaceId::MessagePort, ctx)?;
                let result = rt::with_cx(ctx, |cx| channels::commit_transfer(cx, id, dest));
                rt::ret(result, ctx)
            })
            .to_js_function(self.ctx.realm());
            let pipes = self.ctx.eval(Source::from_bytes(include_str!(
                "extensions/stream-transfer.js"
            )))?;
            let wasm = rt::wasm::clone_helper(self.ctx);
            let canvas = rt::canvas_codec(self.ctx);
            let files = rt::files_codec(self.ctx);
            let geometry = rt::geometry_codec(self.ctx);
            let media = rt::media_data::bridge(self.ctx);
            // Check internal detach keys during preflight. A rejected memory
            // transfer must not detach earlier items in the same list.
            let transferable = NativeFunction::from_copy_closure(|_, args, _| {
                Ok(rt::arg(args, 0)
                    .as_object()
                    .and_then(|o| boa_engine::object::builtins::JsArrayBuffer::from_object(o).ok())
                    .is_some_and(|b| b.can_transfer_to_message())
                    .into())
            })
            .to_js_function(self.ctx.realm());
            let function = self
                .prelude_call(
                    |p| &p.make_cloner,
                    &[
                        factory,
                        port.into(),
                        pipes,
                        wasm,
                        canvas,
                        files,
                        geometry,
                        transferable.into(),
                        media,
                    ],
                )?
                .as_object()
                .ok_or_else(|| rt::type_error("Missing clone algorithm"))?;
            if let Some(prelude) = self.rt.prelude.borrow_mut().as_mut() {
                prelude.structured_clone = Some(function.clone());
            }
            function
        };
        function.call(&JsValue::undefined(), args, self.ctx)
    }

    pub(crate) fn clone_message(
        &mut self,
        data: JsValue,
        options: JsValue,
    ) -> Result<(JsValue, Vec<ObjectId>), JsError> {
        let output = self
            .clone_js(&[data, options, true.into()])?
            .as_object()
            .ok_or_else(|| rt::type_error("Missing message data"))?;
        let data = output.get(0u32, self.ctx)?;
        let ports = output.get(1u32, self.ctx)?;
        let ports = rt::sequence_from_js(&ports, self.ctx, |v, ctx| {
            rt::object_from_js(v, catpaw_web::generated::InterfaceId::MessagePort, ctx)
        })?;
        Ok((data, ports))
    }

    fn message_codec(&mut self) -> Result<boa_engine::JsObject, JsError> {
        let existing = self
            .rt
            .prelude
            .borrow()
            .as_ref()
            .and_then(|p| p.message_codec.clone());
        if let Some(codec) = existing {
            return Ok(codec);
        }
        let factory = self.ctx.eval(Source::from_bytes(include_str!(
            "extensions/message-codec.js"
        )))?;
        let pipes = self.ctx.eval(Source::from_bytes(include_str!(
            "extensions/stream-transfer.js"
        )))?;
        let wasm = rt::wasm::clone_helper(self.ctx);
        let canvas = rt::canvas_codec(self.ctx);
        let files = rt::files_codec(self.ctx);
        let geometry = rt::geometry_codec(self.ctx);
        let media = rt::media_data::bridge(self.ctx);
        let codec = self
            .prelude_call(
                |p| &p.make_cloner,
                &[
                    factory,
                    JsValue::undefined(),
                    pipes,
                    wasm,
                    canvas,
                    files,
                    geometry,
                    JsValue::undefined(),
                    media,
                ],
            )?
            .as_object()
            .ok_or_else(|| rt::type_error("Message codec unavailable"))?;
        if let Some(prelude) = self.rt.prelude.borrow_mut().as_mut() {
            prelude.message_codec = Some(codec.clone());
        }
        Ok(codec)
    }

    fn prelude_call(
        &mut self,
        pick: fn(&rt::Prelude) -> &boa_engine::JsObject,
        args: &[JsValue],
    ) -> Result<JsValue, JsError> {
        self.rt.ensure_prelude(self.ctx)?;
        let function = self
            .rt
            .prelude
            .borrow()
            .as_ref()
            .map(|p| pick(p).clone())
            .ok_or_else(|| rt::type_error("The realm is not initialised"))?;
        function.call(&JsValue::undefined(), args, self.ctx)
    }
}

impl ScriptHost for BoaHost<'_> {
    fn notify_before_unload(&mut self, target: catpaw_js::ObjectId) {
        rt::peer::notify_before_unload(self.ctx, target);
    }

    fn track_update(&mut self, action: &str, args: &[Value]) -> Fallible<()> {
        let mut values = vec![JsString::from(action).into()];
        for value in args {
            values.push(self.js_value(value));
        }
        rt::track_call(self.ctx, "update", &values)
            .map(|_| ())
            .map_err(|e| rt::exception_from_js(e, self.ctx))
    }

    fn call(&mut self, callback: &Callback, this: &Value, args: &[Value]) -> Fallible<Value> {
        // Input enters the document through its main realm. A listener
        // registered in an isolated world must receive the same wrappers
        // that world uses for this, event.target and the composed path.
        if self.rt.page.config.inspector_console
            && let Some(weak) = rt::callback_owner(&callback.root)
        {
            let Some(owner) = weak.upgrade() else {
                return Ok(Value::Undefined);
            };
            if !std::rc::Rc::ptr_eq(&owner, &self.rt)
                && std::rc::Rc::ptr_eq(&owner.page, &self.rt.page)
                && let Some(context) = owner.context.borrow().upgrade()
                && let Ok(mut ctx) = context.try_borrow_mut()
            {
                return rt::with_cx(&mut ctx, |cx| cx.script.call(callback, this, args));
            }
        }
        let target = rt::rooted(&callback.root);
        let mut this_js = self.js_value(this);
        // Preserve conversion order before resolving handleEvent. Most
        // listeners receive one argument and need no heap buffer.
        let single;
        let many;
        let args_js: &[JsValue] = match args {
            [] => &[],
            [arg] => {
                single = self.js_value(arg);
                std::slice::from_ref(&single)
            }
            _ => {
                many = args.iter().map(|a| self.js_value(a)).collect::<Vec<_>>();
                &many
            }
        };

        let function = if let CallbackKind::Interface(method) = callback.kind
            && !target.is_callable()
        {
            // A callback interface object: call its method.
            let Some(object) = target.as_object() else {
                return Ok(Value::Undefined);
            };
            this_js = target;
            object
                .get(JsString::from(method), self.ctx)
                .map_err(|e| rt::exception_from_js(e, self.ctx))?
        } else {
            target
        };
        let Some(function) = function.as_callable() else {
            // Web IDL callback interfaces must supply a callable operation.
            // An IDL event-handler property can instead hold a non-function
            // object that should simply be ignored.
            if let CallbackKind::Interface(method) = callback.kind {
                return Err(Exception::type_error(format!(
                    "The callback's {method} method is not callable"
                )));
            }
            return Ok(Value::Undefined);
        };

        self.enter();
        let result = function.call(&this_js, args_js, self.ctx);
        let out = self.finish(result);
        self.leave();
        // The IndexedDB request task is a host implementation running in
        // JS. Between author callbacks, drain promise reactions as for a
        // native task. A nested event dispatched by an author stays sync.
        if let Some(event) = self.rt.indexed_dispatch.get()
            && matches!(args,[Value::Object(id)] if *id==event)
            && self.rt.depth.get() == 1
            && !self.rt.in_checkpoint.replace(true)
        {
            self.rt.jobs.checkpoint(self.ctx);
            self.rt
                .indexed_turn
                .set(self.rt.indexed_turn.get().wrapping_add(1));
            self.rt.in_checkpoint.set(false);
        }
        out
    }

    fn has_navigation_api(&self) -> bool {
        rt::navigation_ready(&self.rt)
    }

    fn navigation_lifecycle(&mut self, step: &str, args: &[Value]) -> Fallible<Value> {
        let params = args.iter().map(|v| self.js_value(v)).collect::<Vec<_>>();
        self.enter();
        let result = rt::view_call(self.ctx, step, &params);
        let value = self.finish(result);
        self.leave();
        value
    }

    fn same_callback(&mut self, a: &Callback, b: &Callback) -> bool {
        rt::rooted(&a.root).strict_equals(&rt::rooted(&b.root))
    }

    fn is_constructor(&mut self, callback: &Callback) -> bool {
        rt::rooted(&callback.root)
            .as_object()
            .is_some_and(|object| object.is_constructor())
    }

    fn construct(&mut self, callback: &Callback, args: &[Value]) -> Fallible<Value> {
        let target = rt::rooted(&callback.root);
        let Some(constructor) = target.as_object().filter(|o| o.is_constructor()) else {
            return Err(Exception::type_error("The value is not a constructor"));
        };
        let args_js: Vec<JsValue> = args.iter().map(|a| self.js_value(a)).collect();
        self.enter();
        let result = constructor
            .construct(&args_js, None, self.ctx)
            .map(JsValue::from);
        let out = self.finish(result);
        self.leave();
        out
    }

    fn get_property(&mut self, object: &Value, name: &str) -> Fallible<Value> {
        let target = self.js_value(object);
        let Some(object) = target.as_object() else {
            return Ok(Value::Undefined);
        };
        self.enter();
        let result = object.get(JsString::from(name), self.ctx);
        let out = self.finish(result);
        self.leave();
        out
    }

    fn buffer_bytes(&mut self, value: &Value) -> Option<Vec<u8>> {
        let js = self.js_value(value);
        rt::buffer_from_js(&js, self.ctx).ok()
    }

    fn as_callback(&mut self, value: &Value) -> Option<Callback> {
        let target = self.js_value(value);
        target.is_callable().then(|| Callback {
            root: rt::callback_root(target, self.ctx),
            kind: CallbackKind::Function,
        })
    }

    fn to_string_sequence(&mut self, value: &Value) -> Fallible<Vec<String>> {
        let target = self.js_value(value);
        let result = rt::sequence_from_js(&target, self.ctx, rt::string_from_js);
        result.map_err(|e| rt::exception_from_js(e, self.ctx))
    }

    fn react(&mut self, value: &Value, token: u64) {
        let value = self.js_value(value);
        let Ok(promise) = JsPromise::resolve(value, self.ctx) else {
            return;
        };
        // Each reaction tells the page which closure to run, and with what.
        let reaction = |fulfilled: bool, ctx: &mut Context| {
            NativeFunction::from_copy_closure_with_captures(
                |_this, args, (token, fulfilled), ctx| {
                    let settlement = rt::value_from_js(rt::arg(args, 0), ctx)?;
                    let outcome = if *fulfilled {
                        Ok(settlement)
                    } else {
                        Err(settlement)
                    };
                    let token = *token;
                    rt::with_cx(ctx, |cx| catpaw_web::promises::settled(cx, token, outcome));
                    Ok(JsValue::undefined())
                },
                (token, fulfilled),
            )
            .to_js_function(ctx.realm())
        };
        let on_fulfilled = reaction(true, self.ctx);
        let on_rejected = reaction(false, self.ctx);
        let _ = promise.then(Some(on_fulfilled), Some(on_rejected), self.ctx);
    }

    fn eval_script(&mut self, source: &str, url: &str, line: u32) -> Fallible<Value> {
        // Script elements execute in the document's main world, even
        // when a debugger world created or appended the element.
        if self
            .rt
            .page
            .document_state
            .borrow()
            .current_script
            .is_some()
            && let Some(owner) = self.rt.main_world.borrow().upgrade()
            && let Ok(mut ctx) = owner.try_borrow_mut()
        {
            return rt::with_cx(&mut ctx, |cx| cx.script.eval_script(source, url, line));
        }
        self.enter();
        // Boa numbers lines from the start of the source: a script that
        // starts further down its document (an inline one) is padded so
        // that positions in stacks and timer sites are the document's.
        let padded;
        let source = if line > 1 {
            padded = format!("{}{source}", "\n".repeat(line as usize - 1));
            padded.as_str()
        } else {
            source
        };
        let result = self.eval_timed(source, url);
        if let Err(error) = &result
            && self
                .rt
                .page
                .document_state
                .borrow()
                .current_script
                .is_some()
        {
            let (line, column) = error.script_position().unwrap_or((line.max(1), 1));
            catpaw_web::scripting::set_error_location(
                &self.rt.page,
                catpaw_js::SourceSite {
                    url: url.into(),
                    line,
                    column,
                    function: String::new(),
                },
            );
        }
        let out = self.finish(result);
        self.leave();
        out
    }

    fn eval_module(&mut self, source: &str, url: &str) -> Fallible<()> {
        if let Some(owner) = self.rt.main_world.borrow().upgrade()
            && let Ok(mut ctx) = owner.try_borrow_mut()
        {
            return rt::with_cx(&mut ctx, |cx| cx.script.eval_module(source, url));
        }
        self.enter();
        let cached = self
            .ctx
            .downcast_module_loader::<PageModuleLoader>()
            .and_then(|loader| loader.cached_root(url));
        let parsed = if let Some(cached) = cached {
            cached
        } else {
            let _span = profile::span_bytes("compile", || url.to_string(), source.len());
            Module::parse(
                Source::from_bytes(source).with_path(Path::new(url)),
                None,
                self.ctx,
            )
            .map_err(|error| {
                if self.rt.depth.get() == 1 {
                    self.rt.page.workers.startup_parse_error();
                }
                let converted = error
                    .clone()
                    .into_opaque(self.ctx)
                    .map(boa_engine::JsError::from_opaque)
                    .unwrap_or(error);
                if let Some(loader) = self.ctx.downcast_module_loader::<PageModuleLoader>() {
                    loader.remember_parse_error(url, converted.clone());
                }
                converted
            })
        };
        let out = match parsed {
            Ok(module) => {
                let _span = profile::span("run", || url.to_string());
                if let Some(loader) = self.ctx.downcast_module_loader::<PageModuleLoader>() {
                    loader.register(url, module.clone());
                    if let Ok(base) = url::Url::parse(url) {
                        loader.prefetch_imports(&base, source);
                    }
                }
                let promise = module.load_link_evaluate(self.ctx);
                // Loading, linking and evaluation all advance through jobs.
                let nested = self.rt.in_checkpoint.replace(true);
                self.rt.jobs.checkpoint(self.ctx);
                self.rt.in_checkpoint.set(nested);
                match promise.state() {
                    PromiseState::Rejected(reason) => {
                        // Reported by the caller, not as an unhandled rejection.
                        let promise: boa_engine::JsObject = promise.into();
                        self.rt
                            .rejections
                            .borrow_mut()
                            .retain(|p| !boa_engine::JsObject::equals(p, &promise));
                        if self
                            .ctx
                            .downcast_module_loader::<PageModuleLoader>()
                            .is_some_and(|loader| loader.fetch_failed(&reason))
                        {
                            Err(Exception::network(
                                "A module dependency could not be fetched",
                            ))
                        } else {
                            Err(Exception::Thrown(rt::root(reason)))
                        }
                    }
                    // Still pending means top-level await on something the
                    // event loop has yet to deliver.
                    PromiseState::Fulfilled(_) | PromiseState::Pending => Ok(()),
                }
            }
            Err(e) => Err(rt::exception_from_js(e, self.ctx)),
        };
        self.leave();
        out
    }

    fn compile_event_handler(
        &mut self,
        name: &str,
        params: &[&str],
        body: &str,
        url: &str,
        scope: &[Value],
    ) -> Fallible<Callback> {
        let _span = profile::span_bytes("compile", || url.to_string(), body.len());
        // Parse the attribute as a standalone FunctionBody before putting
        // it in an expression. The handler can return but cannot terminate
        // the surrounding factory or run code at registration time.
        self.ctx
            .validate_event_body(body)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let name = if name.starts_with("on")
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            name
        } else {
            "onhandler"
        };
        let mut source = format!("function {name}({}) {{\n{body}\n}}", params.join(", "));
        // The lexical environment is captured at compilation. The actual
        // this value still comes from dispatch (or Function.prototype.call).
        for _ in scope {
            source = format!("function(){{with(this){{return {source}\n}}}}");
        }
        let source = format!("({source})");
        let mut function = self
            .ctx
            .eval(Source::from_bytes(&source).with_path(Path::new(url)))
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        for object in scope {
            let this = self.js_value(object);
            function = function
                .as_callable()
                .ok_or_else(|| catpaw_js::Exception::type_error("Invalid event handler"))?
                .call(&this, &[], self.ctx)
                .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        }
        Ok(Callback {
            root: rt::root(function),
            kind: CallbackKind::Function,
        })
    }

    fn compile_function(&mut self, params: &[&str], body: &str, url: &str) -> Fallible<Callback> {
        // Event handler content attributes see the element's and the
        // document's properties as variables.
        let source = if params.len() == 5 {
            // The five Window.onerror arguments, including "event", are
            // lexical parameters. A Window named property cannot shadow them.
            format!("(function({}) {{\n{body}\n}})", params.join(", "))
        } else {
            format!(
                "(function({}) {{\nwith (this && this.ownerDocument ? this.ownerDocument : document) {{ with (this || {{}}) {{\n{body}\n}} }}\n}})",
                params.join(", ")
            )
        };
        let result = {
            let _span = profile::span_bytes("compile", || url.to_string(), source.len());
            self.ctx
                .eval(Source::from_bytes(&source).with_path(Path::new(url)))
        };
        match result {
            Ok(function) => Ok(Callback {
                root: rt::root(function),
                kind: CallbackKind::Function,
            }),
            Err(e) => Err(rt::exception_from_js(e, self.ctx)),
        }
    }

    fn run_microtasks(&mut self) {
        checkpoint(self.ctx, &self.rt);
    }

    fn queue_microtask(&mut self, callback: Callback) {
        let job = PromiseJob::new(move |ctx| {
            let Some(function) = rt::rooted(&callback.root).as_callable() else {
                return Ok(JsValue::undefined());
            };
            if let Err(e) = function.call(&JsValue::undefined(), &[], ctx) {
                // A queueMicrotask callback reports to the event target,
                // unlike an unhandled promise rejection. Retain the thrown
                // value so event.error is the original object.
                let exception = rt::exception_from_js(e, ctx);
                rt::with_cx(ctx, |cx| cx.report_exception(&exception));
            }
            Ok(JsValue::undefined())
        });
        self.rt.jobs.enqueue_microtask(job);
    }

    fn new_promise(&mut self) -> PromiseRef {
        let (promise, functions) = JsPromise::new_pending(self.ctx);
        let promise = PromiseRef(rt::root(promise.into()));
        rt::store_resolvers(&promise, functions);
        promise
    }

    fn resolve_promise(&mut self, promise: &PromiseRef, value: Value) {
        if let Some(functions) = rt::take_resolvers(promise) {
            let value = self.js_value(&value);
            let _ = functions
                .resolve
                .call(&JsValue::undefined(), &[value], self.ctx);
        }
    }

    fn resolve_stream_read(&mut self, promise: &PromiseRef, value: Value, done: bool) {
        use boa_engine::{JsObject, js_string};
        // The private reader must never assimilate Object.prototype.then.
        let record = JsObject::with_null_proto();
        let chunk = self.js_value(&value);
        if record
            .create_data_property_or_throw(js_string!("value"), chunk, self.ctx)
            .is_err()
            || record
                .create_data_property_or_throw(js_string!("done"), done, self.ctx)
                .is_err()
        {
            self.reject_promise(
                promise,
                Exception::type_error("Cannot create stream result"),
            );
            return;
        }
        self.resolve_promise(promise, Value::Opaque(rt::root(record.into())));
    }

    fn reject_promise(&mut self, promise: &PromiseRef, error: Exception) {
        if let Some(functions) = rt::take_resolvers(promise) {
            let reason = rt::exception_to_js(error, self.ctx)
                .into_opaque(self.ctx)
                .unwrap_or_default();
            let _ = functions
                .reject
                .call(&JsValue::undefined(), &[reason], self.ctx);
        }
    }

    fn exception_value(&mut self, exception: &Exception) -> Value {
        match exception {
            Exception::Thrown(root) => Value::Opaque(root.clone()),
            Exception::Value(value) => value.clone(),
            other => {
                let thrown = rt::exception_to_js(other.clone(), self.ctx)
                    .into_opaque(self.ctx)
                    .unwrap_or_default();
                self.value_of(&thrown)
            }
        }
    }

    fn remember_exception_site(&mut self, value: &Value, site: catpaw_js::SourceSite) {
        let value = self.js_value(value);
        self.rt.remember_site(&value, site, self.ctx);
    }

    fn exception_site(&mut self, exception: &Exception) -> Option<catpaw_js::SourceSite> {
        let value = match exception {
            Exception::Thrown(root) => rt::rooted(root),
            Exception::Value(value) => self.js_value(value),
            _ => return None,
        };
        self.rt.error_site(&value, self.ctx)
    }

    fn describe_exception(&mut self, exception: &Exception) -> String {
        match exception {
            Exception::Value(value) => {
                let value = self.js_value(value);
                inspect::describe_thrown(&value, self.ctx, &rt::describe_native)
            }
            Exception::Thrown(root) => {
                inspect::describe_thrown(&rt::rooted(root), self.ctx, &rt::describe_native)
            }
            other => other.to_string(),
        }
    }

    fn display(&mut self, values: &[Value]) -> String {
        let values: Vec<JsValue> = values.iter().map(|v| self.js_value(v)).collect();
        inspect::display(&values, self.ctx, &rt::describe_native)
    }

    fn to_dom_string(&mut self, value: &Value) -> Fallible<String> {
        let value = self.js_value(value);
        rt::string_from_js(&value, self.ctx).map_err(|e| rt::exception_from_js(e, self.ctx))
    }

    fn parse_json(&mut self, text: &str) -> Fallible<Value> {
        let result = self.prelude_call(|p| &p.json_parse, &[JsString::from(text).into()]);
        self.finish(result)
    }

    fn stringify_json(&mut self, value: &Value) -> Fallible<Option<String>> {
        let value = self.js_value(value);
        match self.prelude_call(|p| &p.json_stringify, &[value]) {
            Ok(result) => Ok(result.as_string().map(|s| s.to_std_string_lossy())),
            Err(e) => Err(rt::exception_from_js(e, self.ctx)),
        }
    }

    fn structured_clone(&mut self, value: &Value) -> Fallible<Value> {
        let value = self.js_value(value);
        let result = self.clone_js(&[value]);
        self.finish(result)
    }

    fn clone_for_storage(&mut self, value: &Value) -> Fallible<Value> {
        let input = self.js_value(value);
        let result = self.clone_js(&[input, JsValue::undefined(), false.into(), true.into()]);
        self.finish(result)
    }

    fn clone_with_transfer(
        &mut self,
        value: &Value,
        transfer: Vec<Value>,
    ) -> Fallible<(Value, Vec<ObjectId>)> {
        let data = self.js_value(value);
        let options = self.js_value(&Value::Record(vec![(
            "transfer".to_owned(),
            Value::Array(transfer),
        )]));
        let (value, ports) = self
            .clone_message(data, options)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        Ok((self.value_of(&value), ports))
    }

    fn encode_message(
        &mut self,
        value: &Value,
        transfer: Vec<Value>,
    ) -> Fallible<(catpaw_js::MessagePacket, Vec<ObjectId>)> {
        use boa_engine::object::builtins::{JsArray, JsArrayBuffer};
        use boa_engine::{JsObject, js_string};
        let invalid = || Exception::data_clone("Invalid, duplicate or detached transferable");
        let mut buffers = Vec::with_capacity(transfer.len());
        let mut streams = Vec::new();
        let mut ports = Vec::new();
        let mut seen = std::collections::HashSet::<JsObject>::new();
        for item in &transfer {
            let object = self
                .js_value(item)
                .as_object()
                .ok_or_else(|| Exception::type_error("A transferable must be an object"))?;
            if !seen.insert(object.clone()) {
                return Err(invalid());
            }
            if let Value::Object(id) = item
                && catpaw_web::channels::transferable(&self.rt.page, *id)
            {
                ports.push(*id);
                continue;
            }
            let Ok(buffer) = JsArrayBuffer::from_object(object) else {
                streams.push(item.clone());
                continue;
            };
            if !buffer.can_transfer_to_message() {
                return Err(invalid());
            }
            buffers.push(buffer);
        }
        let message = self.js_value(value);
        let codec = self
            .message_codec()
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let encoder = codec
            .get(js_string!("encode"), self.ctx)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?
            .as_callable()
            .ok_or_else(invalid)?;
        let transferred = self.js_value(&Value::Array(
            ports.iter().copied().map(Value::Object).collect(),
        ));
        let has_streams = !streams.is_empty();
        let streams = self.js_value(&Value::Array(streams));
        let encoded = encoder
            .call(
                &JsValue::undefined(),
                &[message, transferred, streams],
                self.ctx,
            )
            .map_err(|e| rt::exception_from_js(e, self.ctx))?
            .as_object()
            .ok_or_else(invalid)?;
        let records = encoded
            .get(0u32, self.ctx)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let payload = encoded
            .get(1u32, self.ctx)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?
            .as_object()
            .ok_or_else(invalid)?;
        let payload = JsArray::from_object(payload).map_err(|_| invalid())?;
        let text = self
            .prelude_call(|p| &p.json_stringify, &[records])
            .map_err(|e| rt::exception_from_js(e, self.ctx))?
            .as_string()
            .ok_or_else(invalid)?
            .to_std_string_lossy();
        let mut attachments = Vec::new();
        let mut total = text.len();
        let len = payload.length(self.ctx).map_err(|_| invalid())?;
        for i in 0..len {
            let data = payload
                .get(i, self.ctx)
                .map_err(|e| rt::exception_from_js(e, self.ctx))?;
            let object = data.as_object().ok_or_else(invalid)?;
            let bytes = if let Ok(buffer) = JsArrayBuffer::from_object(object) {
                buffer.data().ok_or_else(invalid)?.to_vec()
            } else {
                let id =
                    rt::object_from_js(&data, catpaw_web::generated::InterfaceId::Blob, self.ctx)
                        .map_err(|_| invalid())?;
                catpaw_web::message_blob_bytes(&self.rt.page, id)?
                    .as_ref()
                    .clone()
            };
            total = total.saturating_add(bytes.len());
            if total > 128 * 1024 * 1024 {
                return Err(Exception::data_clone("Message exceeds the byte budget"));
            }
            attachments.push(bytes);
        }
        // Getters invoked while serializing could have detached a buffer.
        // Revalidate the entire list before committing any transfer.
        if buffers.iter().any(|v| !v.can_transfer_to_message())
            || ports
                .iter()
                .any(|&id| !catpaw_web::channels::transferable(&self.rt.page, id))
        {
            return Err(invalid());
        }
        let hidden = if has_streams {
            let commit = encoded
                .get(2u32, self.ctx)
                .map_err(|_| invalid())?
                .as_callable()
                .ok_or_else(invalid)?;
            let hidden = commit
                .call(&JsValue::undefined(), &[], self.ctx)
                .map_err(|e| rt::exception_from_js(e, self.ctx))?;
            rt::sequence_from_js(&hidden, self.ctx, |v, ctx| {
                rt::object_from_js(v, catpaw_web::generated::InterfaceId::MessagePort, ctx)
            })
            .map_err(|_| invalid())?
        } else {
            Vec::new()
        };
        for buffer in buffers {
            buffer
                .detach(&JsValue::undefined())
                .map_err(|_| invalid())?;
        }
        let has_module = encoded
            .get(3u32, self.ctx)
            .map_err(|_| invalid())?
            .to_boolean();
        let module_origin = has_module.then(|| module_principal(&self.rt.page));
        let canvas_cluster = encoded
            .get(4u32, self.ctx)
            .map_err(|_| invalid())?
            .to_boolean()
            .then(|| self.rt.page.agent_cluster.get());
        Ok((
            catpaw_js::MessagePacket {
                text,
                attachments,
                module_origin,
                canvas_cluster,
            },
            hidden,
        ))
    }

    fn decode_message(
        &mut self,
        packet: catpaw_js::MessagePacket,
        ports: &[ObjectId],
    ) -> Fallible<Value> {
        if packet
            .canvas_cluster
            .is_some_and(|cluster| cluster != self.rt.page.agent_cluster.get())
        {
            return Err(Exception::data_clone(
                "Canvas or video resource belongs to another agent cluster",
            ));
        }
        if packet
            .module_origin
            .is_some_and(|origin| origin != module_principal(&self.rt.page))
        {
            return Err(Exception::data_clone(
                "WebAssembly modules cannot cross origins",
            ));
        }
        let parsed = self
            .prelude_call(|p| &p.json_parse, &[JsString::from(packet.text).into()])
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let data = Value::Array(
            packet
                .attachments
                .into_iter()
                .map(Value::ArrayBuffer)
                .collect(),
        )
        .into_js(self.ctx)
        .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let codec = self
            .message_codec()
            .map_err(|e| rt::exception_from_js(e, self.ctx))?;
        let decoder = codec
            .get(boa_engine::js_string!("decode"), self.ctx)
            .map_err(|e| rt::exception_from_js(e, self.ctx))?
            .as_callable()
            .ok_or_else(|| Exception::data_clone("Message decoder unavailable"))?;
        let received = self.js_value(&Value::Array(
            ports.iter().copied().map(Value::Object).collect(),
        ));
        let result = decoder.call(&JsValue::undefined(), &[parsed, data, received], self.ctx);
        self.finish(result)
    }
    fn root_object(&mut self, id: ObjectId) {
        self.rt.root_object(id, self.ctx);
    }

    fn unroot_object(&mut self, id: ObjectId) {
        self.rt.unroot_object(id, self.ctx);
    }

    fn collect_garbage(&mut self) {
        boa_gc::force_collect();
        self.rt.sweep(self.ctx);
    }

    fn caller_site(&mut self) -> Option<catpaw_js::SourceSite> {
        // Native functions push no frame: the innermost frame is the
        // script that called into the platform.
        let frame = self.ctx.stack_trace().next()?;
        let location = frame.position();
        let position = location.position?;
        let url = match &location.path {
            boa_engine::vm::SourcePath::Path(path) => path.to_string_lossy().into_owned(),
            boa_engine::vm::SourcePath::Eval => "eval".to_string(),
            _ => String::new(),
        };
        Some(catpaw_js::SourceSite {
            url,
            line: position.line_number(),
            column: position.column_number(),
            function: location.function_name.to_std_string_escaped(),
        })
    }
}

// The destination is available only during a synchronous call through a
// checked lease. No arena indices or cross-realm JS values enter script.
struct FrameImport {
    page: Rc<catpaw_web::PageState>,
    document: catpaw_dom::NodeId,
    result: std::cell::Cell<Option<catpaw_dom::NodeId>>,
}
scoped_tls_hkt::scoped_thread_local!(static FRAME_IMPORT: FrameImport);

pub(crate) fn import_frame_element(
    ctx: &mut Context,
    document: catpaw_dom::NodeId,
    api: &boa_engine::JsObject,
    node: &JsValue,
) -> boa_engine::JsResult<Option<catpaw_dom::NodeId>> {
    let target = FrameImport {
        page: rt::runtime(ctx).page.clone(),
        document,
        result: Default::default(),
    };
    let Some(copy) = api
        .get(boa_engine::js_string!("copyElement"), ctx)?
        .as_callable()
    else {
        return Ok(None);
    };
    FRAME_IMPORT.set(&target, || {
        copy.call(&JsValue::undefined(), std::slice::from_ref(node), ctx)
    })?;
    Ok(target.result.get())
}

/// A child exports its active document as the embedding page's document
/// view. Its children, however, may already have live peer wrappers (e.g.
/// a Range boundary). Route list reads through the same window membrane.
pub(crate) fn frame_document_api(
    ctx: &mut Context,
    doc: catpaw_dom::NodeId,
    read: boa_engine::native_function::NativeFunctionPointer,
) -> boa_engine::JsResult<Option<JsValue>> {
    use boa_engine::{JsObject, property::PropertyDescriptor};
    use catpaw_js::WindowRef;
    use catpaw_web::{
        Web, frames,
        generated::{DocumentImpl, InterfaceId, NodeImpl},
    };

    let local = rt::runtime(ctx);
    let frames = &local.page.frames;
    let Some(element) = frames.document_owner(doc) else {
        return Ok(None);
    };
    let Some(frame) = frames.child_of(element) else {
        return Ok(None);
    };
    let Some((_, cell)) = frames
        .tree()
        .borrow()
        .same_origin_realm::<Context>(&local.page, frame)
    else {
        return Ok(None);
    };
    let WindowRef::Remote(id) = rt::with_cx(ctx, |cx| frames::window_of(cx, frame)) else {
        return Ok(None);
    };
    // Use a temporary, non-enumerable own data slot for the WindowProxy
    // read. Never overwrite a page property or evaluate an author getter.
    let key = JsString::from("\0document.children");
    {
        let Ok(mut child) = cell.try_borrow_mut() else {
            return Ok(None);
        };
        let source = rt::runtime(&child);
        if !frames.viewing_source(element, &source.page.dom) {
            return Ok(None);
        }
        let global = child.global_object();
        if global.has_own_property(key.clone(), &mut child)? {
            return Ok(None);
        }
        let root = source.page.document();
        let owner = source.wrap_node(root, &mut child);
        let list = if let Some(list) = rt::cached(&owner, "childNodes", &mut child) {
            list
        } else {
            let list = rt::with_cx(&mut child, |cx| Web::child_nodes(cx, root));
            let list = rt::ret(list, &mut child)?;
            rt::cache(&owner, "childNodes", &list, &mut child);
            list
        };
        let api = rt::new_plain_object(&mut child);
        api.create_data_property_or_throw(boa_engine::js_string!("childNodes"), list, &mut child)?;
        source.ensure_prelude(&mut child)?;
        let ctor = source
            .prelude
            .borrow()
            .as_ref()
            .unwrap()
            .dom_exception
            .clone();
        api.create_data_property_or_throw(
            boa_engine::js_string!("DOMException"),
            ctor,
            &mut child,
        )?;
        for name in [
            "createDocumentFragment",
            "createRange",
            "removeChild",
            "insertBefore",
            "compareDocumentPosition",
            "bindView",
            "copyElement",
            "documentElement",
            "doctype",
        ] {
            let native = NativeFunction::from_copy_closure(move |_, args, ctx| {
                if name == "documentElement" {
                    return rt::ret(rt::with_cx(ctx, |cx| Web::document_element(cx, root)), ctx);
                }
                if name == "doctype" {
                    return rt::ret(rt::with_cx(ctx, |cx| Web::doctype(cx, root)), ctx);
                }
                if name == "copyElement" {
                    let node = rt::node_from_js(rt::arg(args, 0), InterfaceId::Element, ctx)?;
                    if FRAME_IMPORT.is_set() {
                        FRAME_IMPORT.with(|target| {
                            target.result.set(frames::import_detached_element(
                                &target.page,
                                target.document,
                                &rt::runtime(ctx).page,
                                node,
                            ));
                        });
                    }
                    return Ok(JsValue::undefined());
                }
                if name == "bindView" {
                    let doc = rt::runtime(ctx).wrap_node(root, ctx);
                    rt::cache(&doc, "[[EmbeddingView]]", rt::arg(args, 0), ctx);
                    return Ok(JsValue::undefined());
                }
                if name == "compareDocumentPosition" {
                    let node = rt::node_from_js(rt::arg(args, 0), InterfaceId::Node, ctx)?;
                    return rt::ret(
                        rt::with_cx(ctx, |cx| Web::compare_document_position(cx, root, node)),
                        ctx,
                    );
                }
                if name == "insertBefore" {
                    let node = rt::node_from_js(rt::arg(args, 0), InterfaceId::Node, ctx)?;
                    let before = args
                        .get(1)
                        .filter(|v| !v.is_null_or_undefined())
                        .map(|v| rt::node_from_js(v, InterfaceId::Node, ctx))
                        .transpose()?;
                    return rt::ret(
                        rt::with_cx(ctx, |cx| Web::insert_before(cx, root, node, before)),
                        ctx,
                    );
                }
                if name == "removeChild" {
                    let node = rt::node_from_js(rt::arg(args, 0), InterfaceId::Node, ctx)?;
                    return rt::ret(
                        rt::with_cx(ctx, |cx| Web::remove_child(cx, root, node)),
                        ctx,
                    );
                }
                if name == "createRange" {
                    rt::ret(rt::with_cx(ctx, |cx| Web::create_range(cx, root)), ctx)
                } else {
                    rt::ret(
                        rt::with_cx(ctx, |cx| Web::create_document_fragment(cx, root)),
                        ctx,
                    )
                }
            });
            let factory =
                boa_engine::object::FunctionObjectBuilder::new(child.realm(), native).build();
            api.create_data_property_or_throw(JsString::from(name), factory, &mut child)?;
        }
        global.insert_property(
            key.clone(),
            PropertyDescriptor::builder()
                .value(api)
                .writable(false)
                .enumerable(false)
                .configurable(true)
                .build(),
        );
    }
    let target = JsObject::from_proto_and_data(
        None,
        rt::ObjectWrapper {
            id,
            iface: InterfaceId::CatPawRemoteWindow,
        },
    );
    let result = read(
        &JsValue::undefined(),
        &[target.into(), key.clone().into()],
        ctx,
    );
    let mut child = cell.borrow_mut();
    child
        .global_object()
        .delete_property_or_throw(key, &mut child)?;
    result.map(Some)
}

pub(crate) fn extension(ctx: &mut Context, source: &'static str) -> boa_engine::JsResult<JsValue> {
    Script::register_host_expression(None, source);
    Script::parse_host_expression(source, None, ctx)?.evaluate(ctx)
}

pub(crate) fn install_math_events(ctx: &mut Context, class: JsValue) -> boa_engine::JsResult<()> {
    use boa_engine::object::FunctionObjectBuilder;
    use catpaw_web::generated::InterfaceId as I;
    let handler = NativeFunction::from_copy_closure(|this, args, ctx| {
        let node = rt::this_node(this, I::Element, ctx)?;
        let target = catpaw_js::EventTargetRef::Node(node);
        let ty = rt::string_from_js(rt::arg(args, 0), ctx)?;
        if let Some(v) = args.get(1) {
            let cb = rt::event_handler_from_js(v, ctx)?;
            rt::ret(
                rt::with_cx(ctx, |cx| {
                    catpaw_web::events::set_event_handler(cx, target, &ty, cb)
                }),
                ctx,
            )
        } else {
            rt::ret(
                rt::with_cx(ctx, |cx| catpaw_web::events::event_handler(cx, target, &ty)),
                ctx,
            )
        }
    });
    let handler = FunctionObjectBuilder::new(ctx.realm(), handler).build();
    extension(
        ctx,
        concat!(
            "((MathMLElement, handler) => (",
            include_str!("extensions/math-events.js"),
            ")(handler))"
        ),
    )?
    .as_callable()
    .unwrap()
    .call(&JsValue::undefined(), &[class, handler.into()], ctx)?;
    Ok(())
}

pub(crate) fn window_events(
    ctx: &mut Context,
    cue: JsValue,
    list: JsValue,
    track: JsValue,
    validity: JsValue,
) -> boa_engine::JsResult<JsValue> {
    use boa_engine::object::FunctionObjectBuilder;
    let activation = NativeFunction::from_copy_closure(|_, args, ctx| {
        let page = &rt::runtime(ctx).page;
        Ok(if rt::arg(args, 0).to_boolean() {
            catpaw_web::frames::has_been_active(page)
        } else {
            page.has_transient_activation()
        }
        .into())
    });
    let activation = FunctionObjectBuilder::new(ctx.realm(), activation).build();
    // Keep the exports private. Resolving a sibling must not resurrect
    // deleted globals, overwrite author properties or trigger the resolver
    // recursively via Object.defineProperty on the real global.
    extension(ctx, concat!(
        "((activation, TextTrackCue, TextTrackCueList, TextTrack, ValidityState) => { const globalThis = {}; class Navigator {} (",
        include_str!("extensions/window-events.js"),
        ")(activation); globalThis.active = new Navigator().userActivation; return globalThis; })"
    ))?
    .as_callable()
    .unwrap()
    .call(&JsValue::undefined(), &[activation.into(), cue, list, track, validity], ctx)
}

pub(crate) fn positional(
    ctx: &mut Context,
    [sinks, element, shadow, data, template_element, stream]: [JsValue; 6],
) -> boa_engine::JsResult<JsValue> {
    use boa_engine::object::FunctionObjectBuilder;
    use catpaw_web::generated::InterfaceId as I;
    let template = NativeFunction::from_copy_closure(|_, args, ctx| {
        let node = rt::node_from_js(rt::arg(args, 0), I::DocumentFragment, ctx)?;
        let rt = rt::runtime(ctx);
        let host = match rt.page.dom.borrow().kind(node) {
            catpaw_dom::NodeKind::DocumentFragment(
                catpaw_dom::FragmentKind::TemplateContents { host },
            ) => *host,
            _ => return Ok(JsValue::null()),
        };
        Ok(rt.wrap_node(host, ctx))
    });
    let template = FunctionObjectBuilder::new(ctx.realm(), template).build();
    // Install against private native sinks. Public methods keep stable
    // identity, including a detached method called after a prototype edit.
    extension(ctx, concat!(
        r#"((templateHost, sinks, Element, ShadowRoot, CharacterData, HTMLTemplateElement, getStream) => {
            function WritableStream(sink) { return new (getStream())(sink); }
            function holder(name, ctor) {
                const prototype = sinks[name];
                prototype.isPrototypeOf = Object.prototype.isPrototypeOf.bind(ctor.prototype);
                return {prototype, [Symbol.hasInstance](v) { return v instanceof ctor; }};
            }
            ((Element, ShadowRoot, CharacterData) => ("#,
        include_str!("extensions/positional.js"),
        r#")(templateHost))(holder("Element", Element), holder("ShadowRoot", ShadowRoot),
                holder("CharacterData", CharacterData));
            return sinks;
        })"#
    ))?
    .as_callable()
    .unwrap()
    .call(&JsValue::undefined(), &[template.into(), sinks, element, shadow, data, template_element, stream], ctx)
}
