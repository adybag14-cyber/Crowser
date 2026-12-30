//! Explicit resource management built-ins. The stack holds each method at
//! registration time. A user getter or callback can reenter any stack method.

use super::{
    BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject, Promise,
    error::{Error, ErrorKind},
    promise::PromiseCapability,
};
use crate::{
    Context, JsArgs, JsData, JsError, JsExpect, JsResult, JsString, JsValue,
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_error, js_string,
    native_function::NativeFunction,
    object::{FunctionObjectBuilder, JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
    symbol::JsSymbol,
};
use boa_gc::{Finalize, Gc, GcRefCell, Trace};

pub(crate) struct SuppressedError;

impl IntrinsicObject for SuppressedError {
    fn init(realm: &Realm) {
        let error = realm.intrinsics().constructors().error();
        let attrs = Attribute::WRITABLE | Attribute::CONFIGURABLE;
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .prototype(error.constructor())
            .inherits(Some(error.prototype()))
            .property(js_string!("name"), Self::NAME, attrs)
            .property(js_string!("message"), js_string!(), attrs)
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics.constructors().suppressed_error().constructor()
    }
}

impl BuiltInObject for SuppressedError {
    const NAME: JsString = StaticJsStrings::SUPPRESSED_ERROR;
}

impl BuiltInConstructor for SuppressedError {
    const CONSTRUCTOR_ARGUMENTS: usize = 3;
    const PROTOTYPE_STORAGE_SLOTS: usize = 2;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;
    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::suppressed_error;

    fn constructor(target: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let target = if target.is_undefined() {
            Self::get(context.intrinsics()).into()
        } else {
            target.clone()
        };
        let prototype =
            get_prototype_from_constructor(&target, Self::STANDARD_CONSTRUCTOR, context)?;
        let object = new_error(prototype, context);
        let message = args.get_or_undefined(2);
        if !message.is_undefined() {
            let msg = message.to_string(context)?;
            object.create_non_enumerable_data_property_or_throw(
                js_string!("message"),
                msg,
                context,
            );
        }
        Ok(with_errors(
            object,
            args.get_or_undefined(0).clone(),
            args.get_or_undefined(1).clone(),
            context,
        ))
    }
}

fn new_error(prototype: JsObject, context: &Context) -> JsObject {
    JsObject::from_proto_and_data_with_shared_shape(
        context.root_shape(),
        prototype,
        Error::with_caller_position(ErrorKind::Error, context),
    )
    .upcast()
}

fn with_errors(
    object: JsObject,
    error: JsValue,
    suppressed: JsValue,
    context: &mut Context,
) -> JsValue {
    object.create_non_enumerable_data_property_or_throw(js_string!("error"), error, context);
    object.create_non_enumerable_data_property_or_throw(
        js_string!("suppressed"),
        suppressed,
        context,
    );
    object.into()
}

fn record_failure(previous: &mut Option<JsValue>, error: JsValue, context: &mut Context) {
    *previous = Some(match previous.take() {
        Some(prior) => {
            let prototype = context
                .intrinsics()
                .constructors()
                .suppressed_error()
                .prototype();
            with_errors(new_error(prototype, context), error, prior, context)
        }
        None => error,
    });
}

#[derive(Debug, Trace, Finalize)]
struct Resource {
    method: Option<JsObject>,
    receiver: JsValue,
    argument: Option<JsValue>,
    sync_fallback: bool,
}

impl Resource {
    fn invoke(&self, context: &mut Context) -> JsResult<JsValue> {
        let Some(method) = &self.method else {
            return Ok(JsValue::undefined());
        };
        let result = method.call(&self.receiver, self.argument.as_slice(), context);
        if !self.sync_fallback {
            return result;
        }
        // An async stack wrapping a synchronous disposer deliberately ignores its return value.
        let cap = new_capability(context)?;
        match result {
            Ok(_) => cap
                .functions
                .resolve
                .call(&JsValue::undefined(), &[], context)?,
            Err(error) if error.is_catchable() => {
                let value = error.into_opaque(context)?;
                cap.functions
                    .reject
                    .call(&JsValue::undefined(), &[value], context)?
            }
            Err(error) => return Err(error),
        };
        Ok(cap.promise.into())
    }
}

type List = Gc<GcRefCell<Vec<Resource>>>;

#[derive(Debug, Trace, Finalize, JsData)]
struct NativeStack {
    asynchronous: bool,
    list: Option<List>,
}

pub(crate) struct Stack<const ASYNC: bool>;
pub(crate) type DisposableStack = Stack<false>;
pub(crate) type AsyncDisposableStack = Stack<true>;

impl<const ASYNC: bool> IntrinsicObject for Stack<ASYNC> {
    fn init(realm: &Realm) {
        let (key, symbol) = if ASYNC {
            (js_string!("disposeAsync"), JsSymbol::async_dispose())
        } else {
            (js_string!("dispose"), JsSymbol::dispose())
        };
        let dispose = BuiltInBuilder::callable(realm, Self::dispose)
            .name(key.clone())
            .build();
        let disposed = BuiltInBuilder::callable(realm, Self::disposed)
            .name(js_string!("get disposed"))
            .build();
        let attrs = Attribute::WRITABLE | Attribute::CONFIGURABLE;
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .method(Self::adopt, js_string!("adopt"), 2)
            .method(Self::defer, js_string!("defer"), 1)
            .property(key, dispose.clone(), attrs)
            .accessor(
                js_string!("disposed"),
                Some(disposed),
                None,
                Attribute::CONFIGURABLE,
            )
            .method(Self::transfer, js_string!("move"), 0)
            .method(Self::use_value, js_string!("use"), 1)
            .property(symbol, dispose, attrs)
            .property(
                JsSymbol::to_string_tag(),
                Self::NAME,
                Attribute::CONFIGURABLE,
            )
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        (Self::STANDARD_CONSTRUCTOR)(intrinsics.constructors()).constructor()
    }
}

impl<const ASYNC: bool> BuiltInObject for Stack<ASYNC> {
    const NAME: JsString = if ASYNC {
        StaticJsStrings::ASYNC_DISPOSABLE_STACK
    } else {
        StaticJsStrings::DISPOSABLE_STACK
    };
}

impl<const ASYNC: bool> BuiltInConstructor for Stack<ASYNC> {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 9;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;
    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor = if ASYNC {
        StandardConstructors::async_disposable_stack
    } else {
        StandardConstructors::disposable_stack
    };

    fn constructor(target: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        if target.is_undefined() {
            return Err(js_error!(TypeError: "A disposable stack requires new"));
        }
        let prototype =
            get_prototype_from_constructor(target, Self::STANDARD_CONSTRUCTOR, context)?;
        Ok(Self::create(
            prototype,
            Gc::new(GcRefCell::new(Vec::new())),
            context,
        ))
    }
}

impl<const ASYNC: bool> Stack<ASYNC> {
    fn create(prototype: JsObject, list: List, context: &Context) -> JsValue {
        JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            NativeStack {
                asynchronous: ASYNC,
                list: Some(list),
            },
        )
        .upcast()
        .into()
    }

    fn list(this: &JsValue, take: bool) -> JsResult<Option<List>> {
        let object = this.as_object();
        let mut stack = object
            .as_ref()
            .and_then(JsObject::downcast_mut::<NativeStack>)
            .filter(|s| s.asynchronous == ASYNC)
            .ok_or_else(|| js_error!(TypeError: "Incompatible disposable stack receiver"))?;
        Ok(if take {
            stack.list.take()
        } else {
            stack.list.clone()
        })
    }

    fn pending(this: &JsValue, take: bool) -> JsResult<List> {
        Self::list(this, take)?
            .ok_or_else(|| js_error!(ReferenceError: "This stack has been disposed"))
    }

    fn disposed(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        Ok(Self::list(this, false)?.is_none().into())
    }

    fn transfer(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let list = Self::pending(this, true)?;
        let proto = (Self::STANDARD_CONSTRUCTOR)(context.intrinsics().constructors()).prototype();
        Ok(Self::create(proto, list, context))
    }

    fn adopt(this: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        let value = args.get_or_undefined(0).clone();
        Self::register(this, args.get_or_undefined(1), Some(value.clone()))?;
        Ok(value)
    }

    fn defer(this: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        Self::register(this, args.get_or_undefined(0), None)?;
        Ok(JsValue::undefined())
    }

    fn register(this: &JsValue, method: &JsValue, argument: Option<JsValue>) -> JsResult<()> {
        let list = Self::pending(this, false)?;
        let method = method
            .as_callable()
            .ok_or_else(|| js_error!(TypeError: "Expected a disposal callback"))?;
        list.borrow_mut().push(Resource {
            method: Some(method),
            receiver: JsValue::undefined(),
            argument,
            sync_fallback: false,
        });
        Ok(())
    }

    fn use_value(this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let list = Self::pending(this, false)?;
        let value = args.get_or_undefined(0);
        if let Some(resource) = lookup_resource(value, ASYNC, context)? {
            list.borrow_mut().push(resource);
        }
        Ok(value.clone())
    }

    fn dispose(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        if ASYNC {
            let cap = new_capability(context)?;
            let promise = cap.promise.clone();
            match Self::list(this, true) {
                Ok(Some(list)) => {
                    let resources = std::mem::take(&mut *list.borrow_mut());
                    let state = Gc::new(GcRefCell::new(AsyncDisposal {
                        resources,
                        cap,
                        failure: None,
                        needs_await: false,
                        awaited: false,
                    }));
                    AsyncDisposal::resume(&state, None, context)?;
                }
                Ok(None) => {
                    cap.functions
                        .resolve
                        .call(&JsValue::undefined(), &[], context)?;
                }
                Err(error) => {
                    let error = error.into_opaque(context)?;
                    cap.functions
                        .reject
                        .call(&JsValue::undefined(), &[error], context)?;
                }
            }
            return Ok(promise.into());
        }
        let mut failure = None;
        if let Some(list) = Self::list(this, true)? {
            let resources = std::mem::take(&mut *list.borrow_mut());
            for resource in resources.iter().rev() {
                if let Err(error) = resource.invoke(context) {
                    if !error.is_catchable() {
                        return Err(error);
                    }
                    record_failure(&mut failure, error.into_opaque(context)?, context);
                }
            }
        }
        match failure {
            Some(error) => Err(JsError::from_opaque(error)),
            None => Ok(JsValue::undefined()),
        }
    }
}

fn new_capability(context: &mut Context) -> JsResult<PromiseCapability> {
    PromiseCapability::new(
        &context.intrinsics().constructors().promise().constructor(),
        context,
    )
}

#[derive(Debug, Trace, Finalize)]
struct AsyncDisposal {
    resources: Vec<Resource>,
    cap: PromiseCapability,
    failure: Option<JsValue>,
    needs_await: bool,
    awaited: bool,
}

impl AsyncDisposal {
    // Invoke the first method synchronously, then await each successful call in turn.
    // A synchronous throw from an async disposer is combined before the next call.
    fn resume(
        state: &Gc<GcRefCell<Self>>,
        rejected: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        if let Some(reason) = rejected {
            record_failure(&mut state.borrow_mut().failure, reason, context);
        }
        loop {
            let next = state.borrow_mut().resources.pop();
            let result = if let Some(resource) = next {
                if resource.method.is_none() {
                    state.borrow_mut().needs_await = true;
                    continue;
                }
                resource.invoke(context)
            } else {
                let pending = state.borrow();
                if pending.needs_await && !pending.awaited {
                    Ok(JsValue::undefined())
                } else {
                    let cap = pending.cap.clone();
                    let failure = pending.failure.clone();
                    drop(pending);
                    return match failure {
                        Some(reason) => {
                            cap.functions
                                .reject
                                .call(&JsValue::undefined(), &[reason], context)
                        }
                        None => cap
                            .functions
                            .resolve
                            .call(&JsValue::undefined(), &[], context),
                    };
                }
            };
            let promise = result.and_then(|value| {
                state.borrow_mut().awaited = true;
                Promise::promise_resolve(
                    &context.intrinsics().constructors().promise().constructor(),
                    value,
                    context,
                )
            });
            match promise {
                Err(error) if error.is_catchable() => {
                    let error = error.into_opaque(context)?;
                    record_failure(&mut state.borrow_mut().failure, error, context);
                }
                Err(error) => return Err(error),
                Ok(promise) => {
                    let promise = promise
                        .downcast::<Promise>()
                        .ok()
                        .js_expect("The intrinsic constructor always returns a promise")?;
                    let reaction = |reject: bool| {
                        FunctionObjectBuilder::new(
                            context.realm(),
                            NativeFunction::from_copy_closure_with_captures(
                                move |_, args, state, context| {
                                    let rejected = reject.then(|| args.get_or_undefined(0).clone());
                                    Self::resume(state, rejected, context)
                                },
                                state.clone(),
                            ),
                        )
                        .length(1)
                        .build()
                    };
                    Promise::perform_promise_then(
                        &promise,
                        Some(reaction(false)),
                        Some(reaction(true)),
                        None,
                        context,
                    );
                    return Ok(JsValue::undefined());
                }
            }
        }
    }
}

pub(super) fn iterator_dispose(
    this: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    if let Some(method) = this.get_method(js_string!("return"), context)? {
        method.call(this, &[], context)?;
    }
    Ok(JsValue::undefined())
}

pub(super) fn async_iterator_dispose(
    this: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let cap = new_capability(context)?;
    let result = cap.promise.clone();
    let inner = this
        .get_method(js_string!("return"), context)
        .and_then(|method| {
            let Some(method) = method else {
                return Ok(None);
            };
            let value = method.call(this, &[], context)?;
            Promise::promise_resolve(
                &context.intrinsics().constructors().promise().constructor(),
                value,
                context,
            )
            .map(Some)
        });
    match inner {
        Err(error) if error.is_catchable() => {
            let reason = error.into_opaque(context)?;
            cap.functions
                .reject
                .call(&JsValue::undefined(), &[reason], context)?;
        }
        Err(error) => return Err(error),
        Ok(None) => {
            cap.functions
                .resolve
                .call(&JsValue::undefined(), &[], context)?;
        }
        Ok(Some(promise)) => {
            let promise = promise
                .downcast::<Promise>()
                .ok()
                .js_expect("The intrinsic constructor always returns a promise")?;
            let ignore =
                BuiltInBuilder::callable(context.realm(), |_, _, _| Ok(JsValue::undefined()))
                    .name(js_string!())
                    .length(1)
                    .build();
            Promise::perform_promise_then(&promise, Some(ignore), None, Some(cap), context);
        }
    }
    Ok(result.into())
}

/// Internal records for a lexical scope. The register containing this
/// object is owned by the compiler, so user code cannot replace the
/// cleanup methods or mutate the pending list.
#[derive(Debug, Default, Trace, Finalize, JsData)]
struct ScopeResources {
    entries: Vec<(bool, Resource)>,
    failure: Option<JsValue>,
    pending_turn: bool,
    awaited: bool,
}

pub(crate) fn open_scope(context: &Context) -> JsValue {
    JsObject::from_proto_and_data_with_shared_shape(
        context.root_shape(),
        None,
        ScopeResources::default(),
    )
    .upcast()
    .into()
}

fn lookup_resource(
    value: &JsValue,
    asynchronous: bool,
    context: &mut Context,
) -> JsResult<Option<Resource>> {
    let mut sync_fallback = false;
    let method = if value.is_null_or_undefined() {
        if !asynchronous {
            return Ok(None);
        }
        None
    } else {
        let object = value
            .as_object()
            .ok_or_else(|| js_error!(TypeError:"Expected a disposable object"))?;
        let mut method = if asynchronous {
            object.get_method(JsSymbol::async_dispose(), context)?
        } else {
            None
        };
        if method.is_none() {
            method = object.get_method(JsSymbol::dispose(), context)?;
            sync_fallback = asynchronous;
        }
        if method.is_none() {
            return Err(js_error!(TypeError:"Missing disposal method"));
        }
        method
    };
    Ok(Some(Resource {
        method,
        receiver: value.clone(),
        argument: None,
        sync_fallback,
    }))
}

fn scope_object(value: &JsValue) -> JsResult<JsObject> {
    value
        .as_object()
        .filter(|obj| obj.is::<ScopeResources>())
        .ok_or_else(|| js_error!(TypeError:"Missing internal resource scope"))
}

pub(crate) fn add_to_scope(
    stack: &JsValue,
    value: &JsValue,
    asynchronous: bool,
    context: &mut Context,
) -> JsResult<()> {
    let stack = scope_object(stack)?;
    if let Some(entry) = lookup_resource(value, asynchronous, context)? {
        stack
            .downcast_mut::<ScopeResources>()
            .expect("internal stack")
            .entries
            .push((asynchronous, entry));
    }
    Ok(())
}
pub(crate) fn scope_error(stack: &JsValue, error: JsValue, context: &mut Context) -> JsResult<()> {
    let stack = scope_object(stack)?;
    let mut scope = stack
        .downcast_mut::<ScopeResources>()
        .expect("internal stack");
    record_failure(&mut scope.failure, error, context);
    Ok(())
}

/// Run until the next required await. No borrow is held over a callback.
/// The compiler uses the normal async function resume path for that await.
pub(crate) fn drain_scope(value: &JsValue, context: &mut Context) -> JsResult<Option<JsValue>> {
    let stack = scope_object(value)?;
    loop {
        let (asynchronous, resource) = {
            let mut scope = stack
                .downcast_mut::<ScopeResources>()
                .expect("internal stack");
            if scope.pending_turn
                && !scope.awaited
                && scope
                    .entries
                    .last()
                    .is_none_or(|(asynchronous, _)| !*asynchronous)
            {
                scope.pending_turn = false;
                return Ok(Some(JsValue::undefined()));
            }
            let Some((asynchronous, resource)) = scope.entries.pop() else {
                return match scope.failure.take() {
                    Some(err) => Err(JsError::from_opaque(err)),
                    None => Ok(None),
                };
            };
            if resource.method.is_none() {
                scope.pending_turn = true;
                continue;
            }
            (asynchronous, resource)
        };
        match resource.invoke(context) {
            Ok(result) if asynchronous => {
                stack
                    .downcast_mut::<ScopeResources>()
                    .expect("internal stack")
                    .awaited = true;
                return Ok(Some(result));
            }
            Ok(_) => {}
            Err(err) if err.is_catchable() => {
                let error = err.into_opaque(context)?;
                let mut scope = stack
                    .downcast_mut::<ScopeResources>()
                    .expect("internal stack");
                record_failure(&mut scope.failure, error, context);
            }
            Err(err) => return Err(err),
        }
    }
}
