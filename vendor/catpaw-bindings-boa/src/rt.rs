//! The runtime the generated glue is written against: script wrappers for
//! nodes and platform objects, conversions between Boa values and the
//! engine-neutral types of `catpaw-js`, and the installation of interface
//! objects and prototypes into a realm.
//!
//! Wrapper lifetime (milestone 1):
//! - A node has at most one wrapper, kept alive for the life of the page.
//! - A platform object has at most one live wrapper. The runtime holds it
//!   weakly; once script drops it and nothing pins the object
//!   (`Cx::pin`), a sweep frees the object from the page's arena.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use boa_engine::builtins::promise::ResolvingFunctions;
use boa_engine::native_function::NativeFunctionPointer;
use boa_engine::object::builtins::{
    AlignedVec, JsArray, JsArrayBuffer, JsDataView, JsPromise, JsProxy, JsTypedArray, JsUint8Array,
};
use boa_engine::object::{FunctionObjectBuilder, WeakJsObject};
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::{
    Context, Finalize, JsData, JsError, JsNativeError, JsObject, JsResult, JsString, JsSymbol,
    JsValue, NativeFunction, Trace, js_string,
};
use catpaw_dom::NodeId;
use catpaw_js::{
    ArrayBufferData, Callback, CallbackKind, EventTargetRef, Exception, Fallible, ObjectId,
    PromiseRef, Rooted, Uint8ArrayData, Value, WindowRef, drain_released, next_root_id,
};
use catpaw_js_boa::Jobs;
use catpaw_web::generated::InterfaceId as I;
use catpaw_web::{Cx, PageState};

use crate::host::BoaHost;
#[path = "cookie_store.rs"]
mod cookie_api;
#[path = "extensions/sanitizer.rs"]
mod sanitizer;
pub(crate) use cookie_api::changed as cookie_change;
#[path = "attribute_node.rs"]
mod attribute_node;
#[path = "compression.rs"]
mod compression;
#[path = "indexed_db.rs"]
mod indexed_db;
#[path = "internals.rs"]
mod internals_api;
#[path = "media_data.rs"]
pub(crate) mod media_data;
#[path = "navigation.rs"]
mod navigation;
#[path = "offline_audio.rs"]
mod offline_audio;
#[path = "overlays.rs"]
mod overlay_api;
#[path = "svg_values.rs"]
mod svg_values;
#[path = "trusted_types.rs"]
pub(crate) mod trusted_types;
#[path = "video_frame.rs"]
mod video_frame;
#[path = "wasm.rs"]
pub(crate) mod wasm;
#[path = "web_locks.rs"]
mod web_locks;
#[path = "webnn.rs"]
mod webnn;

// ---------------------------------------------------------------- tables

/// A proxy trap target: which node or platform object it stands for.
#[derive(Clone, Copy, Debug)]
pub enum Handle {
    Node(NodeId),
    Object(ObjectId),
}

impl Handle {
    pub fn node(self) -> NodeId {
        match self {
            Handle::Node(id) => id,
            Handle::Object(_) => NodeId::default(),
        }
    }

    pub fn object(self) -> ObjectId {
        match self {
            Handle::Object(id) => id,
            Handle::Node(_) => ObjectId::default(),
        }
    }
}

pub type LengthFn = fn(Handle, &mut Context) -> JsResult<u32>;
pub type IndexedGetFn = fn(Handle, u32, &mut Context) -> JsResult<Option<JsValue>>;
pub type NamedGetFn = fn(Handle, &str, &mut Context) -> JsResult<Option<JsValue>>;
pub type NamedPropertiesFn = fn(Handle, &mut Context) -> JsResult<Vec<String>>;
pub type NamedSetFn = fn(Handle, &str, &JsValue, &mut Context) -> JsResult<()>;
pub type NamedDeleteFn = fn(Handle, &str, &mut Context) -> JsResult<bool>;

/// The indexed and named property access of a legacy platform object.
#[derive(Clone, Copy)]
pub struct ExoticDef {
    pub length: Option<LengthFn>,
    pub indexed_get: Option<IndexedGetFn>,
    pub named_get: Option<NamedGetFn>,
    pub named_properties: Option<NamedPropertiesFn>,
    pub named_set: Option<NamedSetFn>,
    pub named_delete: Option<NamedDeleteFn>,
    /// `[LegacyOverrideBuiltIns]`: named properties shadow the prototype chain.
    pub override_builtins: bool,
    /// The named properties stand in for attributes the interface would
    /// otherwise define one by one: members on the prototype chain take
    /// precedence when setting, too.
    pub attribute_like: bool,
    /// `[LegacyUnenumerableNamedProperties]`: named properties do not show
    /// up when the object is enumerated.
    pub unenumerable_names: bool,
}

pub enum Iterable {
    None,
    /// `iterable<V>`: the Array.prototype iteration methods over indices.
    Values,
    /// `iterable<K, V>`: the function returns an array of `[key, value]` pairs.
    Pairs(NativeFunctionPointer),
    /// `setlike<V>`: the function returns an array of the set's values.
    Set(NativeFunctionPointer),
}

pub struct AttrDef {
    pub name: &'static str,
    pub getter: NativeFunctionPointer,
    pub setter: Option<NativeFunctionPointer>,
}

pub struct OpDef {
    pub name: &'static str,
    pub func: NativeFunctionPointer,
    pub length: usize,
}

/// A kind of global scope a realm can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Realm {
    /// A document's window.
    Window,
    /// A dedicated worker's global scope.
    Worker,
}

/// The realms an interface is installed in (`[Exposed]`).
#[derive(Clone, Copy, Debug)]
pub struct Exposure {
    pub window: bool,
    pub worker: bool,
}

impl Exposure {
    pub fn includes(&self, realm: Realm) -> bool {
        match realm {
            Realm::Window => self.window,
            Realm::Worker => self.worker,
        }
    }
}

pub struct InterfaceDef {
    pub id: I,
    pub name: &'static str,
    pub parent: Option<I>,
    /// The global object implements this interface (`Window`,
    /// `DedicatedWorkerGlobalScope`).
    pub global: bool,
    pub exposed: Exposure,
    pub constructor: Option<NativeFunctionPointer>,
    pub constructor_length: usize,
    pub attrs: &'static [AttrDef],
    pub ops: &'static [OpDef],
    pub static_attrs: &'static [AttrDef],
    pub static_ops: &'static [OpDef],
    pub consts: &'static [(&'static str, f64)],
    pub iterable: Iterable,
    pub exotic: Option<ExoticDef>,
}

pub struct NamespaceDef {
    pub name: &'static str,
    pub exposed: Exposure,
    pub ops: &'static [OpDef],
}

// ---------------------------------------------------------------- runtime

/// Native data of a node's wrapper.
#[derive(Trace, Finalize, JsData)]
pub struct NodeWrapper {
    #[unsafe_ignore_trace]
    pub id: NodeId,
    #[unsafe_ignore_trace]
    pub iface: I,
}

/// Native data of a platform object's wrapper.
#[derive(Trace, Finalize, JsData)]
pub struct ObjectWrapper {
    #[unsafe_ignore_trace]
    pub id: ObjectId,
    #[unsafe_ignore_trace]
    pub iface: I,
}

type SameObjectCache = Vec<(&'static str, JsValue)>;

struct NodeSlot {
    wrapper: JsObject,
    cache: SameObjectCache,
}

/// Bounded, realm-local pool of prototype-bound wrappers. Only the task
/// boundary, after Boa proves there are no other handles or weak observers,
/// can put a wrapper here. Never use a script-visible object as a template.
#[derive(Default)]
struct NodeTemplates {
    by_interface: Vec<Vec<JsObject>>,
    count: usize,
}

impl NodeTemplates {
    // Old, unused interfaces must not monopolize the budget on a page
    // that moves on to building a different kind of subtree.
    fn start_batch(&mut self) {
        if self.count != 0 {
            for pool in &mut self.by_interface {
                pool.clear();
            }
            self.count = 0;
        }
    }

    fn save(&mut self, iface: I, wrapper: &JsObject) {
        if self.count == 2048 {
            return;
        }
        if self.by_interface.is_empty() {
            self.by_interface.resize_with(I::COUNT, Vec::new);
        }
        self.by_interface[iface as usize].push(wrapper.clone());
        self.count += 1;
    }

    #[inline]
    fn take(&mut self, iface: I, id: NodeId) -> Option<JsObject> {
        let object = self.by_interface.get_mut(iface as usize)?.pop()?;
        self.count -= 1;
        object.downcast_mut::<NodeWrapper>()?.id = id;
        Some(object)
    }
}

struct ObjectSlot {
    /// A GC weak reference, private to this page.
    weak: WeakJsObject,
    /// The wrapper itself, while the object is pinned.
    strong: Option<JsObject>,
    cache: SameObjectCache,
}

/// Functions captured from the prelude.
pub(crate) struct Prelude {
    pub dom_exception: JsObject,
    pub is_dom_exception: JsObject,
    pub quota_error: JsObject,
    pub make_cloner: JsObject,
    pub make_editor: JsObject,
    pub editor: Option<JsObject>,
    pub structured_clone: Option<JsObject>,
    pub message_codec: Option<JsObject>,
    pub descriptors: JsObject,
    pub json_parse: JsObject,
    pub json_stringify: JsObject,
}

// Keep the original realm references even if the first exception, clone or
// driver command comes after author script. Each factory takes its own
// inputs so evaluating a script does not create either exception class.
fn capture_inputs(ctx: &mut Context, names: &[&'static str]) -> JsResult<Vec<JsValue>> {
    let global = ctx.global_object();
    let mut args = Vec::with_capacity(names.len() + 1);
    args.push(global.clone().into());
    for &name in names {
        let mut object = global.clone();
        for key in name.split('.') {
            object = object
                .get(intern_str(key), ctx)?
                .as_object()
                .ok_or_else(illegal_invocation)?;
        }
        args.push(object.into());
    }
    Ok(args)
}

fn prelude_inputs(ctx: &mut Context) -> JsResult<Vec<JsValue>> {
    capture_inputs(
        ctx,
        &[
            "Error",
            "TypeError",
            "WeakMap",
            "WeakSet",
            "String",
            "EvalError",
            "RangeError",
            "ReferenceError",
            "SyntaxError",
            "URIError",
            "JSON.stringify",
            "JSON.parse",
            "Reflect.apply",
            "Object.hasOwn",
            "Object.prototype.toString",
            "Object.defineProperty",
            "Object.getOwnPropertyDescriptor",
            "Number.isFinite",
            "WeakMap.prototype.get",
            "WeakMap.prototype.set",
            "WeakMap.prototype.has",
        ],
    )
}

const EVALUATOR_INPUTS: &[&str] = &[
    "String",
    "eval",
    "JSON.stringify",
    "Promise.resolve",
    "Reflect.apply",
    "Promise.prototype.then",
    "Promise",
    "Array.isArray",
    "Object.create",
    "Object.setPrototypeOf",
    "Object.prototype.isPrototypeOf",
    "Object.hasOwn",
    "Object.keys",
    "Set",
    "Set.prototype.has",
    "Set.prototype.add",
    "Set.prototype.delete",
    "Object.prototype.toString",
];

const EVALUATOR: &str = r#"
(function (global, intrinsicString, indirect, encode, resolvePromise, apply,
           then, promise, array, create, setProto, proto, own, keys, set,
           has, add, remove, objectToString) {
  "use strict";
  const resolve = value => apply(resolvePromise, promise, [value]);
  let driver;
  const encodeResult = value => encode(value, (_,v) => typeof v === "bigint" ? intrinsicString(v) : v) ?? "null";
  return (source,args,asynchronous,codec)=>{
    if(args===undefined)return apply(then,resolve(indirect(source)),[encodeResult]);
    // This codec lives in the host closure. It is never a property of Window.
    if(!driver)driver=indirect(codec)({global,indirect,resolve,apply,then,encode,promise,
      array,create,proto,setProto,own,keys,tag:objectToString,text:intrinsicString,
      set,has,add,remove});
    return driver(source,args,asynchronous);
  };
})
"#;

fn call_factory(ctx: &mut Context, source: &'static str, args: &[JsValue]) -> JsResult<JsObject> {
    boa_engine::Script::parse_host_expression(source, None, ctx)?
        .evaluate(ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), args, ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)
}

fn build_prelude(ctx: &mut Context, args: &[JsValue]) -> JsResult<Prelude> {
    let exports = call_factory(ctx, crate::PRELUDE, args)?;
    let mut get = |key| {
        exports
            .get(intern_str(key), ctx)?
            .as_object()
            .ok_or_else(illegal_invocation)
    };
    let prelude = Prelude {
        dom_exception: get("DOMException")?,
        is_dom_exception: get("isDOMException")?,
        quota_error: get("QuotaExceededError")?,
        make_cloner: get("makeCloner")?,
        make_editor: get("makeEditor")?,
        editor: None,
        structured_clone: None,
        message_codec: None,
        descriptors: get("descriptors")?,
        json_parse: get("jsonParse")?,
        json_stringify: get("jsonStringify")?,
    };
    install_exceptions(ctx, &prelude.dom_exception, &prelude.quota_error)?;
    Ok(prelude)
}

impl Runtime {
    pub(crate) fn capture_prelude(&self, ctx: &mut Context) -> JsResult<()> {
        boa_engine::Script::register_host_expression(None, crate::PRELUDE);
        boa_engine::Script::register_host_expression(None, EVALUATOR);
        self.prelude_args.replace(prelude_inputs(ctx)?);
        self.evaluator_args
            .replace(capture_inputs(ctx, EVALUATOR_INPUTS)?);
        Ok(())
    }

    pub(crate) fn evaluator(&self, ctx: &mut Context) -> JsResult<JsObject> {
        if let Some(evaluator) = self.evaluator.borrow().as_ref() {
            return Ok(evaluator.clone());
        }
        let args = self.evaluator_args.take();
        match call_factory(ctx, EVALUATOR, &args) {
            Ok(evaluator) => {
                self.evaluator.replace(Some(evaluator.clone()));
                Ok(evaluator)
            }
            Err(err) => {
                self.evaluator_args.replace(args);
                Err(err)
            }
        }
    }

    pub(crate) fn ensure_prelude(&self, ctx: &mut Context) -> JsResult<()> {
        if self.prelude.borrow().is_none() {
            let args = self.prelude_args.take();
            if args.is_empty() {
                return Err(type_error("Missing realm intrinsics"));
            }
            match build_prelude(ctx, &args) {
                Ok(value) => self.prelude.replace(Some(value)),
                Err(err) => {
                    self.prelude_args.replace(args);
                    return Err(err);
                }
            };
        }
        Ok(())
    }
}

fn install_exceptions(ctx: &mut Context, ctor: &JsObject, quota: &JsObject) -> JsResult<()> {
    let proto = ctor
        .get(js_string!("prototype"), ctx)?
        .as_object()
        .ok_or_else(|| type_error("Missing DOMException prototype"))?;
    // These are pristine class prototypes, before any author code can run.
    // Retain the actual JS getters (and their brands), changing only the
    // enumerability mandated by Web IDL.
    let quota_proto = quota
        .get(js_string!("prototype"), ctx)?
        .as_object()
        .ok_or_else(|| type_error("Missing QuotaExceededError prototype"))?;
    for (name, prototype, keys) in [
        ("DOMException", &proto, &["name", "message", "code"][..]),
        (
            "QuotaExceededError",
            &quota_proto,
            &["quota", "requested"][..],
        ),
    ] {
        for &key in keys {
            let key = intern_str(key);
            let desc = prototype
                .borrow()
                .properties()
                .get(&key.clone().into())
                .ok_or_else(|| type_error("Missing exception accessor"))?;
            let getter = desc
                .get()
                .ok_or_else(|| type_error("Invalid exception accessor"))?;
            prototype.insert_property(
                key,
                PropertyDescriptor::builder()
                    .get(getter.clone())
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
        prototype.insert_property(
            JsSymbol::to_string_tag(),
            PropertyDescriptor::builder()
                .value(intern_str(name))
                .writable(false)
                .enumerable(false)
                .configurable(true)
                .build(),
        );
    }
    for (i, key) in [
        "INDEX_SIZE_ERR",
        "DOMSTRING_SIZE_ERR",
        "HIERARCHY_REQUEST_ERR",
        "WRONG_DOCUMENT_ERR",
        "INVALID_CHARACTER_ERR",
        "NO_DATA_ALLOWED_ERR",
        "NO_MODIFICATION_ALLOWED_ERR",
        "NOT_FOUND_ERR",
        "NOT_SUPPORTED_ERR",
        "INUSE_ATTRIBUTE_ERR",
        "INVALID_STATE_ERR",
        "SYNTAX_ERR",
        "INVALID_MODIFICATION_ERR",
        "NAMESPACE_ERR",
        "INVALID_ACCESS_ERR",
        "VALIDATION_ERR",
        "TYPE_MISMATCH_ERR",
        "SECURITY_ERR",
        "NETWORK_ERR",
        "ABORT_ERR",
        "URL_MISMATCH_ERR",
        "QUOTA_EXCEEDED_ERR",
        "TIMEOUT_ERR",
        "INVALID_NODE_TYPE_ERR",
        "DATA_CLONE_ERR",
    ]
    .iter()
    .enumerate()
    {
        let desc = PropertyDescriptor::builder()
            .value((i + 1) as i32)
            .enumerable(true)
            .writable(false)
            .configurable(false)
            .build();
        let key = intern_str(key);
        ctor.insert_property(key.clone(), desc.clone());
        proto.insert_property(key, desc);
    }
    Ok(())
}

/// Small primitive results can be read repeatedly during a script turn.
/// Numeric keys include their arena generation. A DOM write invalidates
/// the whole stamp, including descendant text and namespace changes.
#[derive(Default)]
struct DomReads {
    version: u64,
    records: rustc_hash::FxHashMap<NodeId, NodeReads>,
}

#[derive(Default)]
struct NodeReads {
    attribute: Option<(JsString, JsValue)>,
    text: Option<JsValue>,
}

/// Read directly from borrowed DOM strings on a cache miss. Lowercase,
/// unprefixed ASCII names need no HTML case folding or prefix assembly.
/// A prefixless namespaced attribute is visible to getAttribute too.
fn borrowed_dom_read(
    dom: &catpaw_dom::Dom,
    id: NodeId,
    name: Option<&JsString>,
) -> Option<JsValue> {
    use catpaw_dom::NodeKind;
    if let Some(name) = name {
        let key = name.as_str();
        let bytes = key.as_latin1()?;
        if !bytes.is_ascii() || bytes.iter().any(|b| b.is_ascii_uppercase() || *b == b':') {
            return None;
        }
        let attr = dom
            .element(id)?
            .attrs
            .iter()
            .find(|attr| attr.name.prefix.is_none() && attr.name.local.as_bytes() == bytes);
        return Some(attr.map_or_else(JsValue::null, |a| JsString::from(a.value.as_str()).into()));
    }
    let node = dom.get(id)?;
    let data = match &node.kind {
        NodeKind::Text(s) | NodeKind::Comment(s) => s.as_str(),
        NodeKind::ProcessingInstruction { data, .. } => data.as_str(),
        NodeKind::Element(_) | NodeKind::DocumentFragment(_) => match node.first_child() {
            None => "",
            Some(child) if node.last_child() == Some(child) => dom.node(child).as_text()?,
            _ => return None,
        },
        NodeKind::Document(_) | NodeKind::Doctype(_) => return Some(JsValue::null()),
    };
    Some(JsString::from(data).into())
}

fn dom_read(original: NativeFunctionPointer, attribute: bool) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        let Some((id, iface)) = this
            .with_object(|o| o.downcast_ref::<NodeWrapper>().map(|n| (n.id, n.iface)))
            .flatten()
        else {
            return original(this, args, ctx);
        };
        // Only already primitive names qualify. The general operation
        // performs any conversion, which could itself mutate the DOM.
        if attribute && !args.first().is_some_and(JsValue::is_string) {
            return original(this, args, ctx);
        }
        let (version, cached_val) = {
            let Some(handle) = ctx.get_data::<RuntimeHandle>() else {
                return original(this, args, ctx);
            };
            let rt = &handle.0;
            if attribute && !rt.element_flags[iface as usize] {
                return original(this, args, ctx);
            }
            let version = rt.page.dom.borrow().version();
            let cache = rt.dom_reads.borrow();
            let found = if cache.version == version
                && let Some(record) = cache.records.get(&id)
            {
                if attribute {
                    record
                        .attribute
                        .as_ref()
                        .filter(|(key, _)| args[0].with_string(|name| name == key) == Some(true))
                        .map(|(_, v)| v.clone())
                } else {
                    record.text.clone()
                }
            } else {
                None
            };
            (version, found)
        };
        if let Some(value) = cached_val {
            return Ok(value);
        }
        let rt = runtime(ctx);
        // Acquire ownership only when recording a cache miss.
        let name = if attribute {
            let Some(name) = args[0]
                .with_string(|name| (name.len() <= 64).then(|| name.clone()))
                .flatten()
            else {
                return original(this, args, ctx);
            };
            Some(name)
        } else {
            None
        };
        let direct = borrowed_dom_read(&rt.page.dom.borrow(), id, name.as_ref());
        let value = match direct {
            Some(value) => value,
            None => original(this, args, ctx)?,
        };
        if (value.is_null() || value.with_string(|s| s.len() <= 256) == Some(true))
            && version == rt.page.dom.borrow().version()
        {
            let mut cache = rt.dom_reads.borrow_mut();
            if cache.version != version {
                cache.records.clear();
                cache.version = version;
            }
            // Bound both memory and the cost of dropping invalid entries.
            if cache.records.len() < 4096 {
                let record = cache.records.entry(id).or_default();
                if let Some(name) = name {
                    record.attribute = Some((name, value.clone()));
                } else {
                    record.text = Some(value.clone());
                }
            }
        }
        Ok(value)
    })
}

/// Per-page binding state, shared by everything that runs in the page's
/// context.
pub struct Runtime {
    pub page: Rc<PageState>,
    print_function: RefCell<Option<JsObject>>,
    trusted_descriptor: RefCell<Option<PropertyDescriptor>>,
    is_trusted_key: JsString,
    exotic_flags: &'static [bool],
    element_flags: &'static [bool],
    list_lengths: [std::cell::OnceCell<(JsObject, JsObject)>; 2],
    dom_reads: RefCell<DomReads>,
    // The Window's document proxy is permanent in its runtime. Unlike
    // other nodes it cannot be evicted or recycled between tasks.
    document: std::cell::OnceCell<JsValue>,
    last_attribute: RefCell<Option<catpaw_dom::LocalName>>,
    pub jobs: Rc<Jobs>,
    pub(crate) context: RefCell<std::rc::Weak<RefCell<Context>>>,
    pub(crate) main_world: RefCell<std::rc::Weak<RefCell<Context>>>,
    defs: &'static [Option<&'static InterfaceDef>],
    protos: RefCell<Vec<Option<JsObject>>>,
    constructors: RefCell<Vec<Option<JsObject>>>,
    realm: Cell<Realm>,
    allows_service: Cell<bool>,
    storage_api: Cell<bool>,
    deleted_globals: RefCell<rustc_hash::FxHashSet<JsString>>,
    resolving_globals: RefCell<Vec<JsString>>,
    // Engine-assigned numeric IDs. Keep the randomized maps for
    // arbitrary names and other strings supplied by page scripts.
    nodes: RefCell<catpaw_dom::NodeTable<NodeSlot>>,
    node_templates: RefCell<NodeTemplates>,
    objects: RefCell<rustc_hash::FxHashMap<ObjectId, ObjectSlot>>,
    window_cache: RefCell<SameObjectCache>,
    /// `WeakRef` and `WeakRef.prototype.deref`, captured at startup.
    weak_ref: RefCell<Option<(JsObject, JsObject)>>,
    error_locations: RefCell<Vec<(JsObject, catpaw_js::SourceSite)>>,
    pub(crate) prelude: RefCell<Option<Prelude>>,
    prelude_args: RefCell<Vec<JsValue>>,
    evaluator_args: RefCell<Vec<JsValue>>,
    evaluator: RefCell<Option<JsObject>>,
    typed: RefCell<[Option<JsObject>; 4]>,
    builtins: RefCell<HashMap<&'static str, JsValue>>,
    service: RefCell<Option<JsObject>>,
    storage_manager: RefCell<Option<JsObject>>,
    stream_api: RefCell<Option<JsObject>>,
    reference_targets: RefCell<rustc_hash::FxHashMap<NodeId, Option<String>>>,
    motion_api: RefCell<Option<JsObject>>,
    view_api: RefCell<Option<JsObject>>,
    highlight_api: RefCell<Option<JsObject>>,
    caret_api: RefCell<Option<JsObject>>,
    tracks_api: RefCell<Option<JsObject>>,
    frame_intrinsics: RefCell<HashMap<NodeId, FrameBindings>>,
    frame_methods: RefCell<HashMap<(NodeId, &'static str), JsObject>>,
    string_lists: RefCell<Option<JsObject>>,
    peers: peer::Registry,
    validation: RefCell<Option<JsObject>>,
    html_all: RefCell<Option<JsObject>>,
    indexed_api: RefCell<Option<JsObject>>,
    indexed_methods: RefCell<Option<indexed_db::Methods>>,
    pub(crate) indexed_turn: Cell<u64>,
    pub(crate) indexed_dispatch: Cell<Option<ObjectId>>,
    /// The key under which a proxy's `get` trap hands out its target.
    target_symbol: JsSymbol,
    /// How deeply Rust is nested inside calls into script.
    pub(crate) depth: Cell<u32>,
    /// Additional time limit for the current debugger expression.
    pub inspection_timeout: Cell<Option<std::time::Duration>>,
    pub inspector_turn: Cell<bool>,
    /// Only bytecode is retained. Every inspector request executes in the
    /// realm that owns this cache and reads live globals and DOM state.
    pub(crate) inspector_expressions:
        RefCell<std::collections::VecDeque<(String, String, boa_engine::Script)>>,
    /// A microtask checkpoint is running (they do not nest).
    pub(crate) in_checkpoint: Cell<bool>,
    /// Number of wrapped objects at which the next sweep happens.
    sweep_at: Cell<usize>,
    /// Reconsider wrappers after another batch of allocations.
    node_sweep_at: Cell<usize>,
    /// Rejected promises nobody has handled yet.
    pub(crate) rejections: RefCell<Vec<JsObject>>,
}

struct RuntimeHandle(Rc<Runtime>);

thread_local! {
    /// Script values rooted on behalf of Rust (`catpaw_js::Rooted`). Shared
    /// by the pages of a thread, like the id counter that keys it.
    static ROOTS: RefCell<rustc_hash::FxHashMap<u64, JsValue>> = RefCell::default();
    static CALLBACK_REALMS:RefCell<rustc_hash::FxHashMap<u64,std::rc::Weak<Runtime>>>=RefCell::default();
    static RESOLVERS: RefCell<rustc_hash::FxHashMap<u64, ResolvingFunctions>> = RefCell::default();
    static UNDEFINED: &'static JsValue = Box::leak(Box::new(JsValue::undefined()));
    static STR_CACHE: RefCell<rustc_hash::FxHashMap<&'static str, JsString>> = RefCell::default();
    static ATTR_NAMES: RefCell<rustc_hash::FxHashMap<&'static str, AccessorNames>> = RefCell::default();
    static GET_STR_CACHE: RefCell<rustc_hash::FxHashMap<&'static str, JsString>> = RefCell::default();
    static SET_STR_CACHE: RefCell<rustc_hash::FxHashMap<&'static str, JsString>> = RefCell::default();
}

#[inline]
pub(crate) fn intern_str(s: &'static str) -> JsString {
    STR_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(existing) = map.get(s) {
            return existing.clone();
        }
        let val = JsString::from(s);
        map.insert(s, val.clone());
        val
    })
}

#[inline]
fn intern_get(s: &'static str) -> JsString {
    GET_STR_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(existing) = map.get(s) {
            return existing.clone();
        }
        let val = JsString::from(format!("get {s}"));
        map.insert(s, val.clone());
        val
    })
}

#[inline]
fn intern_set(s: &'static str) -> JsString {
    SET_STR_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(existing) = map.get(s) {
            return existing.clone();
        }
        let val = JsString::from(format!("set {s}"));
        map.insert(s, val.clone());
        val
    })
}

/// The runtime of the page `ctx` belongs to, if it has been attached yet.
#[inline]
pub fn try_runtime(ctx: &Context) -> Option<Rc<Runtime>> {
    ctx.get_data::<RuntimeHandle>().map(|h| h.0.clone())
}

/// The runtime of the page `ctx` belongs to.
#[inline]
pub fn runtime(ctx: &Context) -> Rc<Runtime> {
    ctx.get_data::<RuntimeHandle>()
        .expect("the context was not set up by catpaw-bindings-boa")
        .0
        .clone()
}

/// Roots `value` until the returned handle (and its clones) are dropped.
pub fn root(value: JsValue) -> Rooted {
    let id = next_root_id();
    ROOTS.with(|r| r.borrow_mut().insert(id, value));
    Rooted::new(id)
}

/// Bind the callback to its registering realm when several debugger
/// worlds can observe the same native object. Never retain a closed realm.
pub(crate) fn callback_root(v: JsValue, ctx: &Context) -> Rooted {
    let key = root(v);
    if let Some(rt) = try_runtime(ctx)
        && rt.page.config.inspector_console
    {
        CALLBACK_REALMS.with(|m| m.borrow_mut().insert(key.id(), Rc::downgrade(&rt)));
    }
    key
}
pub(crate) fn callback_owner(key: &Rooted) -> Option<std::rc::Weak<Runtime>> {
    CALLBACK_REALMS.with(|m| m.borrow().get(&key.id()).cloned())
}

/// The value behind a root.
pub fn rooted(root: &Rooted) -> JsValue {
    ROOTS.with(|r| r.borrow().get(&root.id()).cloned().unwrap_or_default())
}

/// Drops the roots whose handles have all been dropped.
pub fn release_roots() {
    let released = drain_released();
    if released.is_empty() {
        return;
    }
    ROOTS.with(|r| {
        let mut roots = r.borrow_mut();
        for id in &released {
            roots.remove(id);
        }
    });
    CALLBACK_REALMS.with(|m| {
        let mut map = m.borrow_mut();
        if !map.is_empty() {
            for id in &released {
                map.remove(id);
            }
        }
    });
    RESOLVERS.with(|r| {
        let mut resolvers = r.borrow_mut();
        for id in &released {
            resolvers.remove(id);
        }
    });
}

pub(crate) fn store_resolvers(promise: &PromiseRef, functions: ResolvingFunctions) {
    RESOLVERS.with(|r| r.borrow_mut().insert(promise.0.id(), functions));
}

pub(crate) fn take_resolvers(promise: &PromiseRef) -> Option<ResolvingFunctions> {
    RESOLVERS.with(|r| r.borrow_mut().remove(&promise.0.id()))
}

/// Runs `f` with the page context of `ctx`.
pub fn with_cx<R>(ctx: &mut Context, f: impl FnOnce(&mut Cx<'_>) -> R) -> R {
    let rt = runtime(ctx);
    // Randomness drawn meanwhile is the page's realm's.
    let _realm = catpaw_web::crypto::enter_realm(&rt.page);
    let mut host = BoaHost::new(ctx, rt.clone());
    let mut cx = Cx::new(&rt.page, &mut host);
    f(&mut cx)
}

/// What a script object is, from the bindings' point of view.
#[derive(Clone, Copy)]
enum Native {
    Node(NodeId, I),
    Object(ObjectId, I),
    Window,
}

impl Runtime {
    pub(crate) fn new(page: Rc<PageState>, jobs: Rc<Jobs>) -> Rc<Self> {
        type InterfaceTables = (Vec<Option<&'static InterfaceDef>>, Vec<bool>, Vec<bool>);
        static TABLES: std::sync::OnceLock<InterfaceTables> = std::sync::OnceLock::new();
        let (defs, exotic_flags, element_flags) = TABLES.get_or_init(|| {
            let mut defs: Vec<Option<&'static InterfaceDef>> = vec![None; I::COUNT];
            for def in crate::generated::INTERFACES {
                defs[def.id as usize] = Some(def);
            }
            let mut exotic_flags = vec![false; I::COUNT];
            for def in crate::generated::INTERFACES {
                let mut cur = Some(def.id);
                let mut is_exotic = def.id == I::HTMLSelectElement;
                while !is_exotic && let Some(i) = cur {
                    if defs[i as usize].is_some_and(|d| d.exotic.is_some()) {
                        is_exotic = true;
                    }
                    cur = i.parent();
                }
                exotic_flags[def.id as usize] = is_exotic;
            }
            let mut element_flags = vec![false; I::COUNT];
            for def in crate::generated::INTERFACES {
                element_flags[def.id as usize] = def.id.is_a(I::Element);
            }
            (defs, exotic_flags, element_flags)
        });
        Rc::new(Self {
            print_function: Default::default(),
            trusted_descriptor: RefCell::new(None),
            is_trusted_key: js_string!("isTrusted"),
            exotic_flags: exotic_flags.as_slice(),
            element_flags: element_flags.as_slice(),
            list_lengths: Default::default(),
            dom_reads: Default::default(),
            document: Default::default(),
            last_attribute: Default::default(),
            page,
            jobs,
            context: Default::default(),
            main_world: Default::default(),
            defs: defs.as_slice(),
            protos: RefCell::new(vec![None; I::COUNT]),
            constructors: RefCell::new(vec![None; I::COUNT]),
            realm: Cell::new(Realm::Window),
            allows_service: Cell::new(false),
            storage_api: Cell::new(false),
            deleted_globals: RefCell::default(),
            resolving_globals: RefCell::default(),
            nodes: RefCell::default(),
            node_templates: Default::default(),
            objects: RefCell::default(),
            window_cache: RefCell::new(Vec::new()),
            weak_ref: RefCell::new(None),
            error_locations: RefCell::new(Vec::new()),
            prelude: RefCell::new(None),
            prelude_args: RefCell::new(Vec::new()),
            evaluator_args: RefCell::new(Vec::new()),
            evaluator: RefCell::new(None),
            typed: RefCell::new([None, None, None, None]),
            builtins: RefCell::new(HashMap::new()),
            service: RefCell::new(None),
            storage_manager: RefCell::new(None),
            stream_api: RefCell::new(None),
            reference_targets: RefCell::new(Default::default()),
            motion_api: RefCell::new(None),
            view_api: RefCell::new(None),
            highlight_api: RefCell::new(None),
            caret_api: RefCell::new(None),
            tracks_api: RefCell::new(None),
            frame_intrinsics: RefCell::new(HashMap::new()),
            frame_methods: Default::default(),
            string_lists: Default::default(),
            peers: peer::Registry::default(),
            validation: RefCell::new(None),
            html_all: RefCell::new(None),
            indexed_api: RefCell::new(None),
            indexed_methods: RefCell::new(None),
            indexed_turn: Cell::new(0),
            indexed_dispatch: Cell::new(None),
            target_symbol: JsSymbol::new(Some(js_string!("catpaw.target")))
                .expect("symbol allocation cannot fail this early"),
            depth: Cell::new(0),
            inspection_timeout: Cell::new(None),
            inspector_turn: Cell::new(false),
            inspector_expressions: Default::default(),
            in_checkpoint: Cell::new(false),
            sweep_at: Cell::new(4096),
            node_sweep_at: Cell::new(1536),
            rejections: RefCell::new(Vec::new()),
        })
    }

    pub(crate) fn attach(self: &Rc<Self>, ctx: &mut Context) {
        ctx.insert_data(RuntimeHandle(self.clone()));
    }

    fn proto(&self, iface: I) -> Option<JsObject> {
        self.protos.borrow()[iface as usize].clone()
    }

    // Generate each interface's method and attribute descriptors only if the page
    // uses the interface. Wrapper creation and direct JS access share the same
    // canonical prototype, even when script has overwritten a global constructor.
    fn ensure(&self, iface: I, ctx: &mut Context) -> JsResult<()> {
        if self.protos.borrow()[iface as usize].is_some() {
            return Ok(());
        }
        let Some(def) = self.defs[iface as usize] else {
            return Ok(());
        };
        if !def.exposed.includes(self.realm.get())
            && !worker_canvas(def.name)
            && def.id != I::HTMLCanvasElement
        {
            return Ok(());
        }
        if let Some(parent) = def.parent {
            self.ensure(parent, ctx)?;
        }
        install_interface(ctx, self, def)
    }

    fn wrapper_proto(&self, iface: I, ctx: &mut Context) -> Option<JsObject> {
        if let Some(proto) = self.proto(iface) {
            return Some(proto);
        }
        self.ensure(iface, ctx).ok()?;
        self.proto(iface)
    }

    /// The exotic behavior of `iface`, its own or inherited.
    fn exotic(&self, iface: I) -> Option<&'static ExoticDef> {
        if iface == I::CSSStyleProperties {
            static STYLE: std::sync::OnceLock<ExoticDef> = std::sync::OnceLock::new();
            let original = self.defs[iface as usize]?.exotic.as_ref()?;
            return Some(STYLE.get_or_init(|| ExoticDef {
                length: Some(style_length),
                indexed_get: Some(style_index),
                ..*original
            }));
        }
        if iface == I::HTMLSelectElement {
            use catpaw_web::{Web, generated::HTMLSelectElementImpl};
            static OPTIONS: ExoticDef = ExoticDef {
                length: Some(|h, ctx| {
                    with_cx(ctx, |cx| Web::length(cx, h.node()))
                        .map_err(|e| exception_to_js(e, ctx))
                }),
                indexed_get: Some(|h, index, ctx| {
                    let result = with_cx(ctx, |cx| Web::item(cx, h.node(), index));
                    ret_opt(result, ctx)
                }),
                named_get: None,
                named_properties: None,
                named_set: None,
                named_delete: None,
                override_builtins: false,
                attribute_like: false,
                unenumerable_names: false,
            };
            return Some(&OPTIONS);
        }
        let mut current = Some(iface);
        while let Some(i) = current {
            if let Some(def) = self.defs[i as usize]
                && let Some(exotic) = &def.exotic
            {
                return Some(exotic);
            }
            current = i.parent();
        }
        None
    }

    fn native_of(&self, obj: &JsObject, ctx: &mut Context) -> Option<Native> {
        direct_native(obj).or_else(|| self.indirect_native(obj, ctx))
    }

    fn indirect_native(&self, obj: &JsObject, ctx: &mut Context) -> Option<Native> {
        if JsObject::equals(obj, &ctx.global_object()) {
            return Some(Native::Window);
        }
        // A legacy platform object: the wrapper script sees is a proxy
        // whose `get` trap hands out the real wrapper for our symbol.
        if let Ok(proxy) = JsProxy::from_object(obj.clone()) {
            if let Some(target) = proxy.host_target(ctx) {
                return direct_native(&target);
            }
            let target = obj.get(self.target_symbol.clone(), ctx).ok()?.as_object()?;
            return direct_native(&target);
        }
        None
    }

    /// The wrapper of a node, created on first use.
    pub fn wrap_node(&self, id: NodeId, ctx: &mut Context) -> JsValue {
        if let Some(slot) = self.nodes.borrow().get(id) {
            return slot.wrapper.clone().into();
        }
        let iface = {
            let dom = self.page.dom.borrow();
            if !dom.contains(id) {
                return JsValue::null();
            }
            catpaw_web::interface_for_node(&dom, id)
        };
        self.ordinary_node(id, iface, ctx)
            .unwrap_or_else(|| self.wrap_fresh_node(id, iface, ctx))
    }

    #[inline]
    fn cache_node(&self, id: NodeId, wrapper: JsObject) -> JsValue {
        self.nodes.borrow_mut().insert(
            id,
            NodeSlot {
                wrapper: wrapper.clone(),
                cache: Vec::new(),
            },
        );
        wrapper.into()
    }

    /// A hit already has the canonical prototype and empty shared shape.
    /// On a miss use Boa's context root transition, which also shares shapes.
    #[inline]
    fn ordinary_node(&self, id: NodeId, iface: I, ctx: &Context) -> Option<JsValue> {
        if iface == I::Element || self.exotic_flags[iface as usize] {
            return None;
        }
        let wrapper = if let Some(obj) = self.node_templates.borrow_mut().take(iface, id) {
            obj
        } else {
            JsObject::from_proto_and_data_in_context(
                ctx,
                self.proto(iface)?,
                NodeWrapper { id, iface },
            )
        };
        Some(self.cache_node(id, wrapper))
    }

    /// Caller has already classified an unwrapped node. Keep the same
    /// lazy prototypes, legacy proxies and wrapper identity as wrap_node.
    fn wrap_fresh_node(&self, id: NodeId, iface: I, ctx: &mut Context) -> JsValue {
        let mut proto = self.wrapper_proto(iface, ctx);
        if iface == I::Element
            && is_math_element(self, id)
            && let Ok(class) = (if is_math_link(self, id) {
                math_link_class(ctx)
            } else {
                math_element_class(ctx)
            })
            && let Some(class) = class.as_object()
            && let Ok(value) = class.get(js_string!("prototype"), ctx)
        {
            proto = value.as_object().or(proto);
        }
        let target =
            JsObject::from_proto_and_data_in_context(ctx, proto, NodeWrapper { id, iface });
        // A document is a legacy platform object: its named elements are
        // its properties (`document.forms`, `document.myForm`).
        let wrapper = if self.exotic_flags[iface as usize] {
            self.proxy_around(target.clone(), ctx).unwrap_or(target)
        } else {
            target
        };
        self.cache_node(id, wrapper)
    }

    /// Keep only weak handles. A retained Error can be rethrown by an
    /// imported script even after its initial microtask checkpoint.
    pub(crate) fn remember_site(
        &self,
        value: &JsValue,
        site: catpaw_js::SourceSite,
        ctx: &mut Context,
    ) {
        if !value.is_object() {
            return;
        }
        let Some(constructor) = self.weak_ref.borrow().as_ref().map(|(c, _)| c.clone()) else {
            return;
        };
        let Ok(weak) = constructor.construct(std::slice::from_ref(value), None, ctx) else {
            return;
        };
        let mut locations = self.error_locations.borrow_mut();
        if locations.len() >= 64 {
            locations.remove(0);
        }
        locations.push((weak, site));
    }

    pub(crate) fn error_site(
        &self,
        value: &JsValue,
        ctx: &mut Context,
    ) -> Option<catpaw_js::SourceSite> {
        if !value.is_object() {
            return None;
        }
        let locations = self.error_locations.borrow();
        for (weak, site) in locations.iter().rev() {
            if let Some(object) = self.weak_deref(weak, ctx)
                && value.strict_equals(&object.into())
            {
                return Some(site.clone());
            }
        }
        None
    }

    fn weak_deref(&self, weak: &JsObject, ctx: &mut Context) -> Option<JsObject> {
        let deref = self.weak_ref.borrow().as_ref().map(|(_, d)| d.clone())?;
        deref.call(&weak.clone().into(), &[], ctx).ok()?.as_object()
    }

    fn create_object_wrapper(
        &self,
        id: ObjectId,
        iface: I,
        proto: Option<JsObject>,
        ctx: &mut Context,
    ) -> JsResult<JsObject> {
        let mut proto = proto.or_else(|| self.wrapper_proto(iface, ctx));
        if matches!(iface, I::CSSGroupingRule | I::CSSRule)
            && let Some(name) = catpaw_web::cssom::rule_name(&self.page, id)
        {
            let ctor = group_class(ctx, name)?
                .as_object()
                .ok_or_else(illegal_invocation)?;
            proto = ctor
                .get(js_string!("prototype"), ctx)?
                .as_object()
                .or(proto);
        }
        if iface == I::Event {
            use catpaw_web::events::{Event, EventData};
            let key = self
                .page
                .try_with(id, |e: &mut Event| match e.data {
                    EventData::ContentVisibility(_) => {
                        Some("ContentVisibilityAutoStateChangeEvent")
                    }
                    EventData::BeforeUnload(_) => Some("BeforeUnloadEvent"),
                    EventData::PageTransition { .. } => Some("PageTransitionEvent"),
                    EventData::Toggle { .. } => Some("ToggleEvent"),
                    EventData::Command { .. } => Some("CommandEvent"),
                    EventData::Motion {
                        transition: true, ..
                    } => Some("TransitionEvent"),
                    EventData::Motion {
                        transition: false, ..
                    } => Some("AnimationEvent"),
                    _ => None,
                })
                .flatten();
            if let Some(key) = key {
                let ctor = if matches!(key, "TransitionEvent" | "AnimationEvent") {
                    motion_api(ctx)?.get(JsString::from(key), ctx)?
                } else if matches!(
                    key,
                    "BeforeUnloadEvent"
                        | "PageTransitionEvent"
                        | "ContentVisibilityAutoStateChangeEvent"
                ) {
                    lifecycle_class(ctx, key)?
                } else {
                    overlay_api::event_class(ctx, key)?
                }
                .as_object()
                .ok_or_else(illegal_invocation)?;
                proto = ctor
                    .get(js_string!("prototype"), ctx)?
                    .as_object()
                    .or(proto);
            }
        }
        if matches!(iface, I::Event | I::UIEvent)
            && let Some(Some(class)) = self
                .page
                .try_with::<catpaw_web::events::Event, _>(id, |e| e.legacy_class)
        {
            let ctor = extra_event_class(ctx, class)?
                .as_object()
                .ok_or_else(illegal_invocation)?;
            proto = ctor
                .get(js_string!("prototype"), ctx)?
                .as_object()
                .or(proto);
        }
        let target =
            JsObject::from_proto_and_data_in_context(ctx, proto, ObjectWrapper { id, iface });
        if iface.is_a(I::Event)
            && let Some(desc) = self.trusted_descriptor.borrow().as_ref()
        {
            target.insert_property(self.is_trusted_key.clone(), desc.clone());
        }
        if iface == I::Location {
            let read = NativeFunction::from_copy_closure(|this, _, ctx| {
                let id = this_object(this, I::Location, ctx)?;
                let locations = catpaw_web::frames::location_ancestors(&runtime(ctx).page, id)
                    .map_err(|err| exception_to_js(err, ctx))?;
                let list = locations.into_js(ctx)?;
                let api = string_list_api(ctx)?;
                let getter = api
                    .get(js_string!("get"), ctx)?
                    .as_object()
                    .ok_or_else(illegal_invocation)?;
                getter.call(&JsValue::undefined(), &[this.clone(), list], ctx)
            });
            target.insert_property(
                js_string!("ancestorOrigins"),
                PropertyDescriptor::builder()
                    .get(function(ctx, read, "get ancestorOrigins", 0, false))
                    .enumerable(true)
                    .configurable(false)
                    .build(),
            );
            // The Location conversion methods are unforgeable own properties.
            for name in ["valueOf", "toString"] {
                let key = JsString::from(name);
                let value = target.get(key.clone(), ctx)?;
                target.insert_property(
                    key,
                    PropertyDescriptor::builder()
                        .value(value)
                        .writable(false)
                        .configurable(false)
                        .enumerable(name == "toString")
                        .build(),
                );
            }
            if catpaw_web::frames::location_is_remote(&self.page, id) {
                return peer::location_proxy(target, ctx);
            }
        }
        if iface == I::CSSRule
            && catpaw_web::cssom::rule_name(&self.page, id) == Some("CSSKeyframesRule")
        {
            return Ok(JsProxy::builder(target)
                .get(|_, args, ctx| {
                    let obj = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
                    let key = arg(args, 1);
                    if key
                        .as_symbol()
                        .is_some_and(|s| s == runtime(ctx).target_symbol)
                    {
                        return Ok(obj.into());
                    }
                    if let Some(i) = trap_key(key).and_then(|key| array_index(&key)) {
                        let id = obj
                            .downcast_ref::<ObjectWrapper>()
                            .ok_or_else(illegal_invocation)?
                            .id;
                        let result =
                            with_cx(ctx, |cx| catpaw_web::cssom::keyframe_at(cx, id, i as usize));
                        return match result {
                            Ok(None) => Ok(JsValue::undefined()),
                            _ => ret(result, ctx),
                        };
                    }
                    let name = property_key(key, ctx)?;
                    obj.get(name, ctx)
                })
                .build(ctx)?
                .into());
        }
        if iface == I::CatPawRemoteWindow {
            return Ok(JsProxy::builder(target)
                .get(peer::read)
                .set(peer::write)
                .build(ctx)?
                .into());
        }
        if !self.exotic_flags[iface as usize] {
            return Ok(target);
        }
        self.proxy_around(target, ctx)
    }

    /// The proxy that gives a legacy platform object its indexed and named
    /// properties; `target` is the wrapper it stands in front of.
    fn proxy_around(&self, target: JsObject, ctx: &mut Context) -> JsResult<JsObject> {
        let proxy = JsProxy::builder(target)
            .get(trap_get)
            .host_lookup(legacy_lookup)
            .host_next(collection_next)
            .host_probe(probe_data)
            .set(trap_set)
            .has(trap_has)
            .delete_property(trap_delete)
            .own_keys(trap_own_keys)
            .get_own_property_descriptor(trap_get_own_property_descriptor)
            .define_property(trap_define_property)
            .build(ctx)?;
        Ok(proxy.into())
    }

    fn register_object(&self, id: ObjectId, wrapper: &JsObject, ctx: &mut Context) {
        // During startup some platform objects exist before realm installation.
        let pinned = self.page.is_pinned(id) || self.weak_ref.borrow().is_none();
        let weak = WeakJsObject::new(wrapper, ctx);
        self.objects.borrow_mut().insert(
            id,
            ObjectSlot {
                weak,
                strong: pinned.then(|| wrapper.clone()),
                cache: Vec::new(),
            },
        );
    }

    fn live_wrapper(&self, id: ObjectId, ctx: &mut Context) -> Option<JsObject> {
        let objects = self.objects.borrow();
        let slot = objects.get(&id)?;
        slot.strong.clone().or_else(|| slot.weak.deref(ctx))
    }

    /// The wrapper of a platform object, created on first use.
    pub fn wrap_object(&self, id: ObjectId, ctx: &mut Context) -> JsResult<JsValue> {
        if let Some(wrapper) = self.live_wrapper(id, ctx) {
            return Ok(wrapper.into());
        }
        let Some(iface) = self.page.interface_of(id) else {
            return Ok(JsValue::null());
        };
        let wrapper = self.create_object_wrapper(id, iface, None, ctx)?;
        self.register_object(id, &wrapper, ctx);
        Ok(wrapper.into())
    }

    /// `Cx::pin` reached one: keep the wrapper (if any) alive.
    pub(crate) fn root_object(&self, id: ObjectId, ctx: &mut Context) {
        if let Some(slot) = self.objects.borrow_mut().get_mut(&id) {
            if slot.strong.is_none() {
                slot.strong = slot.weak.deref(ctx);
            }
            if slot.strong.is_some() {
                return;
            }
        }
        // Trusted input can be the first use of the touch API. Install
        // compatibility listeners before capture even on pages which
        // never read any Touch constructor.
        if self.page.interface_of(id) == Some(I::PointerEvent)
            && self.page.try_with::<catpaw_web::events::Event, _>(id, |e| {
                e.trusted
                    && matches!(&e.data, catpaw_web::events::EventData::Ui(ui)
                    if ui.pointer.pointer_type == "touch")
            }) == Some(true)
        {
            let _ = touch_api(ctx);
        }
    }

    /// `Cx::unpin` reached zero: the wrapper decides the object's fate
    /// again. An object script never saw is freed right away.
    pub(crate) fn unroot_object(&self, id: ObjectId, ctx: &mut Context) {
        let alive = self.objects.borrow_mut().get_mut(&id).is_some_and(|slot| {
            // No JS value escapes this check. Upgrading the weak handle
            // here would needlessly retain the object through another job.
            slot.strong = None;
            !slot.weak.is_cleared()
        });
        if !alive {
            self.objects.borrow_mut().remove(&id);
            self.free(id, ctx);
        }
    }

    /// Frees a platform object, and lets go of what it alone kept alive
    /// (a `FormData`'s files, a `FileList`'s).
    fn free(&self, id: ObjectId, ctx: &mut Context) {
        for released in self.page.free_object(id) {
            self.unroot_object(released, ctx);
        }
    }

    /// Frees the platform objects whose wrappers have been collected.
    pub(crate) fn sweep(&self, ctx: &mut Context) {
        self.peers.sweep();
        // A script-visible dereference would keep every survivor alive
        // through the checkpoint. Only collect already-cleared handles,
        // releasing the table borrow before processing dependent roots.
        let candidates: Vec<ObjectId> = self
            .objects
            .borrow()
            .iter()
            .filter_map(|(&id, slot)| {
                (slot.strong.is_none() && slot.weak.is_cleared()).then_some(id)
            })
            .collect();
        for id in candidates {
            if !self.page.is_pinned(id) && self.objects.borrow_mut().remove(&id).is_some() {
                self.free(id, ctx);
            }
        }
        let live = self.objects.borrow().len();
        self.sweep_at.set((live * 2).max(4096));
    }

    /// Evict only identity-neutral wrappers. Native node IDs remain valid
    /// for lists, ranges, mutation records, pending events and inspectors.
    /// A script retaining a handle, a WeakMap entry, custom state, or a
    /// SameObject value prevents eviction.
    fn trim_node_wrappers(&self) {
        let Ok(mut nodes) = self.nodes.try_borrow_mut() else {
            return;
        };
        if nodes.len() < self.node_sweep_at.get() {
            return;
        }
        let Ok(mut dom) = self.page.dom.try_borrow_mut() else {
            return;
        };
        let protos = self.protos.borrow();
        let before = nodes.len();
        let mut templates = self.node_templates.borrow_mut();
        let mut new_batch = true;
        // Keep a bounded working set for live collections. Otherwise a
        // sweep between building a list and reading it recreates every
        // connected wrapper, including its GC registration.
        let mut live_budget = 2048;
        let light_tree = !dom.has_shadow_roots();
        let document = dom.document();
        nodes.retain(|id, slot| {
            // A later wrapper sweep can reach an entire batch of packed
            // subtrees. Inspect their element data in place. Recreating every
            // page simply to discard a wrapper defeats the storage savings.
            if !slot.cache.is_empty() || !dom.contains(id) {
                return true;
            }
            let packed = dom.is_packed_detached(id);
            // Reserve the working set before inspecting the JS object. A
            // retained live node needs no GC, prototype or attribute checks.
            if live_budget > 0 && !packed && light_tree && dom.root_of(id) == document {
                live_budget -= 1;
                return true;
            }
            // Connectivity keeps the native node alive. A pure wrapper
            // can be made again only if no script, private slot, weak
            // observer, callback cache or author property can distinguish it.
            // Check the handle before traversing ancestors on large trees.
            let Some(iface) = slot.wrapper.downcast_ref::<NodeWrapper>().map(|w| w.iface) else {
                return true;
            };
            if !protos[iface as usize]
                .as_ref()
                .is_some_and(|proto| slot.wrapper.is_disposable_host_wrapper(proto))
            {
                return true;
            }
            let mut has_attrs = false;
            if let Some(el) = dom.element(id) {
                has_attrs = !el.attrs.is_empty();
                if !el.is_html()
                    || el.custom_element_state != catpaw_dom::CustomElementState::Undefined
                    || el.local_name().contains('-')
                    || el.is_value.is_some()
                    || el.has_attr("is")
                    || el.shadow_root.is_some()
                {
                    return true;
                }
            } else if !packed
                && !matches!(
                    dom.kind(id),
                    catpaw_dom::NodeKind::Text(_) | catpaw_dom::NodeKind::Comment(_)
                )
            {
                return true;
            }
            if !packed && (live_budget > 0 || has_attrs) {
                // In a light tree the root test above has already ruled
                // out connected wrappers while there is room in the cache.
                if (!light_tree || live_budget == 0) && dom.is_connected(id) {
                    if live_budget > 0 {
                        live_budget -= 1;
                        return true;
                    }
                } else if has_attrs {
                    dom.share_detached_attributes(id);
                }
            }
            if new_batch {
                templates.start_batch();
                new_batch = false;
            }
            templates.save(iface, &slot.wrapper);
            false
        });
        if std::env::var_os("CATPAW_RENDER_STATS").is_some_and(|v| v != "0") {
            eprintln!(
                "[render] node wrappers {} retained of {before}, {} arena nodes",
                nodes.len(),
                dom.len()
            );
        }
        // Amortize scans over insertions on pages that keep many live nodes.
        self.node_sweep_at
            .set(nodes.len().saturating_add((nodes.len() / 2).max(1536)));
    }

    /// Housekeeping between tasks, with no script on the stack.
    pub(crate) fn between_tasks(&self, ctx: &mut Context) {
        // Transactions stay active until the outermost microtask checkpoint.
        self.indexed_turn
            .set(self.indexed_turn.get().wrapping_add(1));
        release_roots();
        ctx.clear_kept_objects();
        self.trim_node_wrappers();
        if let Ok(mut dom) = self.page.dom.try_borrow_mut() {
            let count = dom.compact_detached();
            if count > 0 && std::env::var_os("CATPAW_RENDER_STATS").is_some_and(|v| v != "0") {
                let (active, packed, expanded, entries) = dom.storage_counts();
                eprintln!(
                    "[render] {count} detached nodes packed, {} arena nodes",
                    dom.len()
                );
                eprintln!(
                    "[storage] active={active} packed={packed} expanded={expanded} pooled={entries}"
                );
            }
        }
        if self.objects.borrow().len() >= self.sweep_at.get() {
            self.sweep(ctx);
        }
    }

    /// Number of platform objects that currently have (or had) a wrapper.
    pub fn wrapped_object_count(&self) -> usize {
        self.objects.borrow().len()
    }

    fn cache_of<R>(
        &self,
        this: &JsValue,
        ctx: &mut Context,
        f: impl FnOnce(&mut SameObjectCache) -> R,
    ) -> Option<R> {
        let native = match this.as_object() {
            Some(obj) => self.native_of(&obj, ctx)?,
            None => Native::Window,
        };
        match native {
            Native::Node(id, _) => self.nodes.borrow_mut().get_mut(id).map(|s| f(&mut s.cache)),
            Native::Object(id, _) => self
                .objects
                .borrow_mut()
                .get_mut(&id)
                .map(|s| f(&mut s.cache)),
            Native::Window => Some(f(&mut self.window_cache.borrow_mut())),
        }
    }
}

// ---------------------------------------------------------------- errors

pub fn type_error(message: &str) -> JsError {
    JsNativeError::typ()
        .with_message(message.to_string())
        .into()
}

fn illegal_invocation() -> JsError {
    type_error("Illegal invocation")
}

fn construct_dom_exception(
    constructor: JsObject,
    name: &str,
    message: &str,
    ctx: &mut Context,
) -> JsError {
    let args = [JsString::from(message).into(), JsString::from(name).into()];
    let parameters = if name == "QuotaExceededError" {
        &args[..1]
    } else {
        &args[..]
    };
    match constructor.construct(parameters, None, ctx) {
        Ok(object) => JsError::from_opaque(object.into()),
        Err(e) => e,
    }
}

/// Only DOM failures need a realm-specific native constructor. Do not
/// translate exceptions thrown by callbacks or inspect a detached frame.
pub fn ret_document<T: IntoJs>(
    result: Fallible<T>,
    doc: NodeId,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Err(Exception::Dom { name, message }) = &result {
        let rt = runtime(ctx);
        if rt.page.frames.document_owner(doc).is_some() {
            let target = with_cx(ctx, |cx| {
                let Some(WindowRef::Remote(id)) =
                    <catpaw_web::Web as catpaw_web::generated::DocumentImpl>::default_view(cx, doc)
                        .ok()?
                else {
                    return None;
                };
                (catpaw_web::frames::window_document(cx, id).ok()? == Some(doc)).then_some(id)
            });
            if let Some(id) = target {
                let window = rt.wrap_object(id, ctx)?;
                let view = frame_bindings(ctx, &rt, doc, &window)?;
                let constructor = if *name == "QuotaExceededError" {
                    view.quota_error
                } else {
                    view.dom_exception
                };
                return Err(construct_dom_exception(constructor, name, message, ctx));
            }
        }
    }
    ret(result, ctx)
}

/// Converts an engine-neutral exception into a throwable error.
pub fn exception_to_js(exception: Exception, ctx: &mut Context) -> JsError {
    match exception {
        Exception::Dom { name, message } => {
            let rt = runtime(ctx);
            if let Err(err) = rt.ensure_prelude(ctx) {
                return err;
            }
            let constructor = rt.prelude.borrow().as_ref().map(|p| {
                if name == "QuotaExceededError" {
                    p.quota_error.clone()
                } else {
                    p.dom_exception.clone()
                }
            });
            let Some(constructor) = constructor else {
                return JsNativeError::error()
                    .with_message(format!("{name}: {message}"))
                    .into();
            };
            construct_dom_exception(constructor, name, &message, ctx)
        }
        Exception::Type(message) => JsNativeError::typ().with_message(message).into(),
        Exception::Range(message) => JsNativeError::range().with_message(message).into(),
        Exception::Thrown(root) => JsError::from_opaque(rooted(&root)),
        Exception::Value(value) => match value.into_js(ctx) {
            Ok(value) => JsError::from_opaque(value),
            Err(e) => e,
        },
    }
}

/// Captures a thrown error so that Rust can carry it around.
pub fn exception_from_js(error: JsError, ctx: &mut Context) -> Exception {
    match error.into_opaque(ctx) {
        Ok(value) => Exception::Thrown(root(value)),
        // An engine error (a passed deadline, say) has no script value; it
        // is reported by its message and cannot be caught.
        Err(e) => Exception::type_error(e.to_string()),
    }
}

// ------------------------------------------------------------ conversions

/// Conversion from a script value to an IDL type.
pub trait FromJs: Sized {
    fn from_js(v: &JsValue, ctx: &mut Context) -> JsResult<Self>;
}

/// Conversion from an IDL type to a script value.
pub trait IntoJs {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue>;
}

impl IntoJs for () {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsValue::undefined())
    }
}

impl IntoJs for bool {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsValue::new(self))
    }
}

macro_rules! number_into_js {
    ($($ty:ty),*) => {
        $(
            impl IntoJs for $ty {
                fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
                    Ok(JsValue::new(self as f64))
                }
            }
        )*
    };
}
number_into_js!(i8, u8, i16, u16, u32, i64, u64, f64);

impl IntoJs for i32 {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsValue::new(self))
    }
}

impl IntoJs for String {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsString::from(self.as_str()).into())
    }
}

impl IntoJs for &str {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsString::from(self).into())
    }
}

impl IntoJs for JsValue {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(self)
    }
}

impl IntoJs for NodeId {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        Ok(runtime(ctx).wrap_node(self, ctx))
    }
}

impl IntoJs for ObjectId {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        runtime(ctx).wrap_object(self, ctx)
    }
}

impl IntoJs for WindowRef {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        match self {
            WindowRef::Local => Ok(ctx.global_object().into()),
            WindowRef::Remote(id) => id.into_js(ctx),
        }
    }
}

impl IntoJs for EventTargetRef {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        match self {
            EventTargetRef::Window => WindowRef::Local.into_js(ctx),
            EventTargetRef::Node(id) => id.into_js(ctx),
            EventTargetRef::Object(id) => id.into_js(ctx),
        }
    }
}

impl IntoJs for Callback {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(rooted(&self.root))
    }
}

impl IntoJs for PromiseRef {
    fn into_js(self, _ctx: &mut Context) -> JsResult<JsValue> {
        Ok(rooted(&self.0))
    }
}

impl IntoJs for ArrayBufferData {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        let block = AlignedVec::from_iter(0, self.0);
        Ok(JsArrayBuffer::from_byte_block(block, ctx)?.into())
    }
}

impl IntoJs for Uint8ArrayData {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        Ok(JsUint8Array::from_iter(self.0, ctx)?.into())
    }
}

impl<T: IntoJs> IntoJs for Option<T> {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        match self {
            Some(v) => v.into_js(ctx),
            None => Ok(JsValue::null()),
        }
    }
}

impl<T: IntoJs> IntoJs for Vec<T> {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        let mut items = Vec::with_capacity(self.len());
        for item in self {
            items.push(item.into_js(ctx)?);
        }
        Ok(JsArray::from_iter(items, ctx).into())
    }
}

/// A key/value pair becomes a two-element array (an iterator entry).
impl<A: IntoJs, B: IntoJs> IntoJs for (A, B) {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        let items = [self.0.into_js(ctx)?, self.1.into_js(ctx)?];
        Ok(JsArray::from_iter(items, ctx).into())
    }
}

impl IntoJs for Value {
    fn into_js(self, ctx: &mut Context) -> JsResult<JsValue> {
        Ok(match self {
            Value::Undefined => JsValue::undefined(),
            Value::Null => JsValue::null(),
            Value::Bool(b) => JsValue::new(b),
            Value::Number(n) => JsValue::new(n),
            Value::String(s) => JsString::from(s.as_str()).into(),
            Value::Node(id) => id.into_js(ctx)?,
            Value::Object(id) => id.into_js(ctx)?,
            Value::Window => ctx.global_object().into(),
            Value::Array(items) => items.into_js(ctx)?,
            Value::Record(entries) => {
                let object = new_plain_object(ctx);
                for (key, value) in entries {
                    set_member(&object, &key, value, ctx)?;
                }
                object.into()
            }
            Value::ArrayBuffer(bytes) => ArrayBufferData(bytes).into_js(ctx)?,
            Value::Uint8Array(bytes) => Uint8ArrayData(bytes).into_js(ctx)?,
            Value::Promise(promise) => rooted(&promise.0),
            Value::Callback(callback) => rooted(&callback.root),
            Value::Opaque(root) => rooted(&root),
        })
    }
}

/// Converts a script value to a [`Value`]: primitives and platform objects
/// by meaning, everything else as an opaque rooted handle.
pub fn value_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<Value> {
    if v.is_undefined() {
        return Ok(Value::Undefined);
    }
    if v.is_null() {
        return Ok(Value::Null);
    }
    if let Some(b) = v.as_boolean() {
        return Ok(Value::Bool(b));
    }
    if let Some(n) = v.as_number() {
        return Ok(Value::Number(n));
    }
    if let Some(s) = v.as_string() {
        return Ok(Value::String(s.to_std_string_lossy()));
    }
    if let Some(obj) = v.as_object() {
        match runtime(ctx).native_of(&obj, ctx) {
            Some(Native::Node(id, _)) => return Ok(Value::Node(id)),
            Some(Native::Object(id, _)) => return Ok(Value::Object(id)),
            Some(Native::Window) => return Ok(Value::Window),
            None => {}
        }
    }
    Ok(Value::Opaque(root(v.clone())))
}

pub fn ret<T: IntoJs>(result: Fallible<T>, ctx: &mut Context) -> JsResult<JsValue> {
    match result {
        Ok(value) => value.into_js(ctx),
        Err(e) => Err(exception_to_js(e, ctx)),
    }
}

pub fn ret_opt<T: IntoJs>(
    result: Fallible<Option<T>>,
    ctx: &mut Context,
) -> JsResult<Option<JsValue>> {
    match result {
        Ok(Some(value)) => value.into_js(ctx).map(Some),
        Ok(None) => Ok(None),
        Err(e) => Err(exception_to_js(e, ctx)),
    }
}

pub fn ret_pairs<K: IntoJs, V: IntoJs>(
    result: Fallible<Vec<(K, V)>>,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    ret(result, ctx)
}

/// The argument at `index`, or `undefined` if it was not passed.
pub fn arg(args: &[JsValue], index: usize) -> &JsValue {
    match args.get(index) {
        Some(v) => v,
        None => UNDEFINED.with(|u| *u),
    }
}

pub fn require_args(args: &[JsValue], count: usize, label: &str) -> JsResult<()> {
    if args.len() >= count {
        return Ok(());
    }
    Err(type_error(&format!(
        "Failed to execute '{label}': {count} argument{} required, but only {} present.",
        if count == 1 { "" } else { "s" },
        args.len()
    )))
}

pub fn require_new(new_target: &JsValue, name: &str) -> JsResult<()> {
    if new_target.is_undefined() {
        return Err(type_error(&format!(
            "Failed to construct '{name}': Please use the 'new' operator."
        )));
    }
    Ok(())
}

pub fn string_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<String> {
    if let Some(s) = v.as_string() {
        return Ok(s.to_std_string_lossy());
    }
    Ok(v.to_string(ctx)?.to_std_string_lossy())
}

pub fn string_from_js_null_empty(v: &JsValue, ctx: &mut Context) -> JsResult<String> {
    if v.is_null() {
        return Ok(String::new());
    }
    string_from_js(v, ctx)
}

/// WebIDL `double` and `float`: a number that is neither NaN nor infinite.
pub fn to_finite(v: &JsValue, ctx: &mut Context) -> JsResult<f64> {
    let n = v.to_number(ctx)?;
    if n.is_finite() {
        Ok(n)
    } else {
        Err(type_error("The provided value is not a finite number"))
    }
}

const TWO_POW_64: f64 = 18_446_744_073_709_551_616.0;

pub fn to_u64(v: &JsValue, ctx: &mut Context) -> JsResult<u64> {
    let n = v.to_number(ctx)?;
    if !n.is_finite() {
        return Ok(0);
    }
    Ok(n.trunc().rem_euclid(TWO_POW_64) as u64)
}

pub fn to_i64(v: &JsValue, ctx: &mut Context) -> JsResult<i64> {
    // Adding 2^64 to a small negative number in floating point loses
    // its low bits. Reduce the magnitude before negating as an integer.
    let n = v.to_number(ctx)?;
    if !n.is_finite() {
        return Ok(0);
    }
    let magnitude = (n.abs().trunc() % TWO_POW_64) as u64;
    Ok(if n.is_sign_negative() {
        magnitude.wrapping_neg()
    } else {
        magnitude
    } as i64)
}

pub fn clamp_i64(v: &JsValue, ctx: &mut Context) -> JsResult<i64> {
    Ok(v.to_number(ctx)?.round_ties_even() as i64)
}

pub fn blob_buffer_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<Vec<u8>> {
    if let Some(obj) = v.as_object() {
        let buffer = if let Ok(view) = JsTypedArray::from_object(obj.clone()) {
            view.buffer(ctx)?
        } else if let Ok(view) = JsDataView::from_object(obj) {
            view.buffer(ctx)?
        } else {
            v.clone()
        };
        if let Some(obj) = buffer.as_object()
            && let Ok(buffer) = JsArrayBuffer::from_object(obj)
            && buffer.data().is_none()
        {
            return Ok(Vec::new());
        }
    }
    buffer_from_js(v, ctx)
}

/// A cached response belongs to one XMLHttpRequest generation, including
/// across a reentrant open() from an event handler.
pub fn xhr_result(this: &JsValue, generation: Option<u32>, ctx: &mut Context) -> Option<JsValue> {
    runtime(ctx)
        .cache_of(this, ctx, |cache| {
            if let Some(id) = generation
                && cache.iter().any(|(name, v)| {
                    *name == "xhrGeneration" && v.as_number() == Some(f64::from(id))
                })
            {
                return cache
                    .iter()
                    .find(|(name, _)| *name == "xhrResponse")
                    .map(|(_, v)| v.clone());
            }
            cache.retain(|(name, _)| !matches!(*name, "xhrGeneration" | "xhrResponse"));
            None
        })
        .flatten()
}

pub fn clear_file_result(this: &JsValue, ctx: &mut Context) {
    runtime(ctx).cache_of(this, ctx, |cache| {
        cache.retain(|(name, _)| *name != "fileResult")
    });
}

fn array_buffer_bytes(buffer: &JsValue) -> Option<Vec<u8>> {
    let buffer = JsArrayBuffer::from_object(buffer.as_object()?).ok()?;
    buffer.data().map(|d| d.to_vec())
}

fn view_bytes<const DECODER: bool>(
    buffer: &JsValue,
    offset: usize,
    length: usize,
) -> JsResult<Vec<u8>> {
    let range = offset..offset.saturating_add(length);
    let obj = buffer
        .as_object()
        .ok_or_else(|| type_error("Expected a buffer"))?;
    let bounds = || type_error("The view is out of bounds");
    if DECODER
        && let Ok(shared) =
            boa_engine::object::builtins::JsSharedArrayBuffer::from_object(obj.clone())
    {
        return shared.copy_range(range).ok_or_else(bounds);
    }
    // Avoid copying an entire backing store to extract a small subarray.
    let buffer = JsArrayBuffer::from_object(obj)?;
    let Some(bytes) = buffer.data() else {
        return if DECODER {
            Ok(Vec::new())
        } else {
            Err(type_error("Detached buffer"))
        };
    };
    bytes.get(range).map(<[u8]>::to_vec).ok_or_else(bounds)
}

pub fn is_buffer(v: &JsValue) -> bool {
    v.as_object().is_some_and(|obj| {
        JsArrayBuffer::from_object(obj.clone()).is_ok()
            || JsTypedArray::from_object(obj.clone()).is_ok()
            || JsDataView::from_object(obj).is_ok()
    })
}

/// The bytes of an `ArrayBuffer` or of the part of one a view covers.
pub fn buffer_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<Vec<u8>> {
    read_buffer::<false>(v, ctx)
}

/// TextDecoder accepts shared backing stores. Ordinary BufferSource
/// bindings retain their non-shared conversion behavior.
pub fn decoder_input(v: &JsValue, ctx: &mut Context) -> JsResult<Vec<u8>> {
    read_buffer::<true>(v, ctx)
}

fn read_buffer<const DECODER: bool>(v: &JsValue, ctx: &mut Context) -> JsResult<Vec<u8>> {
    let not_a_buffer = || type_error("The value is not an ArrayBuffer or an ArrayBufferView");
    let obj = v.as_object().ok_or_else(not_a_buffer)?;
    if DECODER
        && let Ok(shared) =
            boa_engine::object::builtins::JsSharedArrayBuffer::from_object(obj.clone())
    {
        return Ok(shared.to_vec());
    }
    if JsArrayBuffer::from_object(obj.clone()).is_ok() {
        let bytes = array_buffer_bytes(v);
        if DECODER {
            return Ok(bytes.unwrap_or_default());
        }
        return bytes.ok_or_else(|| type_error("The ArrayBuffer is detached"));
    }
    if let Ok(view) = JsTypedArray::from_object(obj.clone()) {
        let buffer = view.buffer(ctx)?;
        let offset = view.byte_offset(ctx)?;
        let length = view.byte_length(ctx)?;
        return view_bytes::<DECODER>(&buffer, offset, length);
    }
    if let Ok(view) = JsDataView::from_object(obj) {
        let buffer = view.buffer(ctx)?;
        let offset = view.byte_offset(ctx)? as usize;
        let length = view.byte_length(ctx)? as usize;
        return view_bytes::<DECODER>(&buffer, offset, length);
    }
    Err(not_a_buffer())
}

fn wrong_type(iface: I) -> JsError {
    type_error(&format!("The value is not of type '{}'.", iface.name()))
}

#[inline]
fn direct_native(object: &JsObject) -> Option<Native> {
    if let Some(w) = object.downcast_ref::<NodeWrapper>() {
        return Some(Native::Node(w.id, w.iface));
    }
    let w = object.downcast_ref::<ObjectWrapper>()?;
    Some(Native::Object(w.id, w.iface))
}

// Plain wrappers carry the complete receiver. Resolve the current realm
// only for the global object and legacy platform object proxies.
#[inline]
fn native_value(value: &JsValue, ctx: &mut Context) -> Option<Native> {
    // The direct path reads only the wrapper's IDs. On a miss, retain
    // the owned object across the proxy or global-object lookup.
    if let Some(direct) = value.with_object(direct_native)? {
        return Some(direct);
    }
    runtime(ctx).indirect_native(&value.as_object()?, ctx)
}

pub fn node_from_js(v: &JsValue, iface: I, ctx: &mut Context) -> JsResult<NodeId> {
    let native = native_value(v, ctx);
    match native {
        Some(Native::Node(id, actual)) if actual.is_a(iface) => Ok(id),
        _ => Err(wrong_type(iface)),
    }
}

pub fn object_from_js(v: &JsValue, iface: I, ctx: &mut Context) -> JsResult<ObjectId> {
    let native = native_value(v, ctx);
    match native {
        Some(Native::Object(id, actual)) if actual.is_a(iface) => Ok(id),
        _ => Err(wrong_type(iface)),
    }
}

pub fn window_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<WindowRef> {
    if is_window(v, ctx) {
        return Ok(WindowRef::Local);
    }
    let native = native_value(v, ctx);
    match native {
        Some(Native::Object(id, actual)) if actual.is_a(I::CatPawRemoteWindow) => {
            Ok(WindowRef::Remote(id))
        }
        _ => Err(type_error("The value is not of type 'Window'.")),
    }
}

pub fn event_target_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<EventTargetRef> {
    let native = native_value(v, ctx);
    match native {
        Some(Native::Window) => Ok(EventTargetRef::Window),
        Some(Native::Node(id, _)) => Ok(EventTargetRef::Node(id)),
        Some(Native::Object(id, actual)) if actual.is_a(I::EventTarget) => {
            Ok(EventTargetRef::Object(id))
        }
        _ => Err(wrong_type(I::EventTarget)),
    }
}

pub fn is_instance(v: &JsValue, iface: I, ctx: &mut Context) -> bool {
    let native = native_value(v, ctx);
    match native {
        Some(Native::Node(_, actual) | Native::Object(_, actual)) => actual.is_a(iface),
        _ => false,
    }
}

pub fn is_window(v: &JsValue, ctx: &mut Context) -> bool {
    v.with_object(|obj| JsObject::equals(obj, &ctx.global_object())) == Some(true)
}

pub fn callback_from_js(v: &JsValue, kind: CallbackKind, _ctx: &mut Context) -> JsResult<Callback> {
    match kind {
        CallbackKind::Function if !v.is_callable() => {
            return Err(type_error(
                "The callback provided as parameter is not a function.",
            ));
        }
        CallbackKind::Interface(_) if !v.is_object() => {
            return Err(type_error(
                "The callback provided as parameter is not an object.",
            ));
        }
        _ => {}
    }
    Ok(Callback {
        root: callback_root(v.clone(), _ctx),
        kind,
    })
}

/// An event handler attribute value: any object is kept, anything else
/// means "no handler".
pub fn event_handler_from_js(v: &JsValue, _ctx: &mut Context) -> JsResult<Option<Callback>> {
    Ok(v.is_object().then(|| Callback {
        root: callback_root(v.clone(), _ctx),
        kind: CallbackKind::Function,
    }))
}

pub fn promise_from_js(v: &JsValue, ctx: &mut Context) -> JsResult<PromiseRef> {
    let promise = JsPromise::resolve(v.clone(), ctx)?;
    Ok(PromiseRef(root(promise.into())))
}

/// Runs `f` for every value the iterable `v` yields.
fn for_each_iterated(
    v: &JsValue,
    ctx: &mut Context,
    mut f: impl FnMut(&JsValue, &mut Context) -> JsResult<()>,
) -> JsResult<()> {
    let not_iterable = || type_error("The provided value is not iterable.");
    let obj = v.as_object().ok_or_else(not_iterable)?;
    let method = obj
        .get(JsSymbol::iterator(), ctx)?
        .as_callable()
        .ok_or_else(not_iterable)?;
    let iterator = method.call(v, &[], ctx)?;
    let next = iterator
        .as_object()
        .ok_or_else(not_iterable)?
        .get(js_string!("next"), ctx)?
        .as_callable()
        .ok_or_else(not_iterable)?;
    loop {
        let result = next.call(&iterator, &[], ctx)?;
        let result = result
            .as_object()
            .ok_or_else(|| type_error("The iterator result is not an object."))?;
        if result.get(js_string!("done"), ctx)?.to_boolean() {
            return Ok(());
        }
        let value = result.get(js_string!("value"), ctx)?;
        f(&value, ctx)?;
    }
}

pub fn sequence_from_js<T>(
    v: &JsValue,
    ctx: &mut Context,
    mut f: impl FnMut(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<T>> {
    let mut out = Vec::new();
    for_each_iterated(v, ctx, |item, ctx| {
        out.push(f(item, ctx)?);
        Ok(())
    })?;
    Ok(out)
}

pub fn is_iterable(v: &JsValue, ctx: &mut Context) -> JsResult<bool> {
    let Some(obj) = v.as_object() else {
        return Ok(false);
    };
    Ok(obj.get(JsSymbol::iterator(), ctx)?.is_callable())
}

fn key_to_string(key: &PropertyKey) -> Option<String> {
    match key {
        PropertyKey::String(s) => Some(s.to_std_string_lossy()),
        PropertyKey::Index(i) => Some(i.get().to_string()),
        PropertyKey::Symbol(_) => None,
    }
}

/// `record<K, V>`: the own enumerable string-keyed properties, in order.
pub fn record_from_js<T>(
    v: &JsValue,
    ctx: &mut Context,
    f: impl FnMut(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<(String, T)>> {
    convert_record(v, ctx, Ok, f)
}

fn convert_record<T>(
    v: &JsValue,
    ctx: &mut Context,
    key_from_string: impl Fn(String) -> JsResult<String>,
    mut f: impl FnMut(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<(String, T)>> {
    let obj = v
        .as_object()
        .ok_or_else(|| type_error("The provided value is not an object."))?;
    let mut out = Vec::new();
    for key in obj.own_property_keys(ctx)? {
        let enumerable = own_descriptor(&obj, &key, ctx)?
            .and_then(|d| d.get(js_string!("enumerable"), ctx).ok())
            .is_some_and(|e| e.to_boolean());
        if !enumerable {
            continue;
        }
        let name =
            key_to_string(&key).ok_or_else(|| type_error("Cannot convert symbol to string"))?;
        let name = key_from_string(name)?;
        let value = obj.get(key, ctx)?;
        out.push((name, f(&value, ctx)?));
    }
    Ok(out)
}

/// Read ordinary EventInit data fields under one borrow. Reject accessors
/// before any observable Get, so Web IDL can replay the full member order.
/// The prototype is checked on each call, including inherited members.
fn plain_event_init(init: &JsValue, custom: bool) -> Option<(bool, bool, bool, JsValue)> {
    init.with_object(|object| {
        if !object.is_ordinary() {
            return None;
        }
        let proto = object.prototype();
        if let Some(proto) = &proto
            && (!proto.is_ordinary() || proto.prototype().is_some())
        {
            return None;
        }
        let object = object.borrow();
        let proto = proto.as_ref().map(JsObject::borrow);
        let read = |key: JsString| {
            let key = PropertyKey::String(key);
            match object
                .properties()
                .get(&key)
                .or_else(|| proto.as_ref()?.properties().get(&key))
            {
                Some(desc) => desc.value().cloned(),
                None => Some(JsValue::undefined()),
            }
        };
        Some((
            read(js_string!("bubbles"))?.to_boolean(),
            read(js_string!("cancelable"))?.to_boolean(),
            read(js_string!("composed"))?.to_boolean(),
            if custom {
                read(js_string!("detail"))?
            } else {
                JsValue::undefined()
            },
        ))
    })?
}

/// Construct the two base event classes using the generated dictionary
/// conversions. These allocations do not invoke Web callbacks or need a Cx.
fn event_ctor(
    iface: I,
    target: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    use catpaw_web::{
        events::Event,
        generated::{CustomEventInit, EventInit},
    };
    require_new(target, iface.name())?;
    require_args(
        args,
        1,
        if iface == I::CustomEvent {
            "CustomEvent constructor"
        } else {
            "Event constructor"
        },
    )?;
    let name = match primitive_string(&args[0]) {
        Some(name) => name,
        None => string_from_js(&args[0], ctx)?,
    };
    let init = arg(args, 1);
    let (bubbles, cancelable, composed, detail) = if init.is_null_or_undefined() {
        (false, false, false, Value::Null)
    } else if let Some((b, c, composed, detail)) = plain_event_init(init, iface == I::CustomEvent) {
        let detail = if detail.is_undefined() {
            Value::Null
        } else {
            value_from_js(&detail, ctx)?
        };
        (b, c, composed, detail)
    } else if iface == I::CustomEvent {
        let init = CustomEventInit::from_js(init, ctx)?;
        (init.bubbles, init.cancelable, init.composed, init.detail)
    } else {
        let init = EventInit::from_js(init, ctx)?;
        (init.bubbles, init.cancelable, init.composed, Value::Null)
    };
    let rt = runtime(ctx);
    let stamp = if iface == I::Event {
        rt.page.clock.now()
    } else {
        rt.page.clock.peek()
    };
    let mut event = Event::new(name, bubbles, cancelable, stamp);
    event.iface = iface;
    event.composed = composed;
    event.detail = detail;
    let id = rt.page.alloc(event);
    // These IDL constructors own non-writable, non-configurable prototype
    // properties. Subclasses and reflective newTargets still perform Get.
    let canonical = target.with_object(|obj| {
        rt.constructors.borrow()[iface as usize]
            .as_ref()
            .is_some_and(|c| JsObject::equals(obj, c))
    }) == Some(true);
    let proto = if canonical {
        rt.proto(iface)
    } else {
        prototype_from_new_target(target, ctx)?.or_else(|| rt.proto(iface))
    };
    let wrapper = JsObject::from_proto_and_data_in_context(ctx, proto, ObjectWrapper { id, iface });
    if let Some(desc) = rt.trusted_descriptor.borrow().as_ref() {
        wrapper.insert_property(rt.is_trusted_key.clone(), desc.clone());
    }
    rt.register_object(id, &wrapper, ctx);
    Ok(wrapper.into())
}

/// Read inherited EventInit members before the derived member, including
/// observable dictionary getters. The event retains the original object.
fn form_event_ctor(
    iface: I,
    target: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    use catpaw_web::events::{Event, EventData};
    use catpaw_web::generated::EventInit;
    require_new(target, iface.name())?;
    require_args(
        args,
        if iface == I::FormDataEvent { 2 } else { 1 },
        iface.name(),
    )?;
    let name = string_from_js(&args[0], ctx)?;
    let options = arg(args, 1);
    let flags = EventInit::from_js(options, ctx)?;
    let dict = dictionary_object(options, iface.name())?;
    let data = if iface == I::SubmitEvent {
        let submitter = dictionary_member(&dict, "submitter", ctx)?
            .filter(|v| !v.is_null())
            .map(|v| node_from_js(&v, I::HTMLElement, ctx))
            .transpose()?;
        EventData::Submit { submitter }
    } else {
        let value = dictionary_member(&dict, "formData", ctx)?
            .ok_or_else(|| type_error("FormDataEvent requires formData"))?;
        EventData::FormData {
            form_data: object_from_js(&value, I::FormData, ctx)?,
        }
    };
    let id = with_cx(ctx, |cx| {
        if let EventData::FormData { form_data } = &data {
            cx.pin(*form_data);
        }
        let mut event = Event::new(name, flags.bubbles, flags.cancelable, cx.page.clock.now());
        event.iface = iface;
        event.composed = flags.composed;
        event.data = data;
        cx.page.alloc(event)
    });
    wrap_constructed_object(id, target, iface, ctx)
}

/// Web IDL converts record keys before reading their values. Headers
/// use ByteString for both, unlike URLSearchParams' USVString records.
fn headers_ctor(target: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::generated::{HeadersImpl, StringSequenceSequenceOrStringStringRecord as Init};
    fn byte_string(s: String) -> JsResult<String> {
        if s.chars().any(|ch| ch as u32 > 255) {
            return Err(type_error("Header contains a non-byte character"));
        }
        Ok(s)
    }
    let convert = |v: &JsValue, ctx: &mut Context| byte_string(string_from_js(v, ctx)?);
    require_new(target, "Headers")?;
    let value = arg(args, 0);
    let init = if value.is_undefined() {
        None
    } else if is_iterable(value, ctx)? {
        Some(Init::StringSequenceSequence(sequence_from_js(
            value,
            ctx,
            |row, ctx| sequence_from_js(row, ctx, convert),
        )?))
    } else {
        Some(Init::StringStringRecord(convert_record(
            value,
            ctx,
            byte_string,
            convert,
        )?))
    };
    let id = with_cx(ctx, |cx| {
        <catpaw_web::Web as HeadersImpl>::constructor(cx, init)
    })
    .map_err(|e| exception_to_js(e, ctx))?;
    wrap_constructed_object(id, target, I::Headers, ctx)
}

/// Keep the original JavaScript data until JSON serialization. A Rust
/// String conversion would replace unpaired UTF-16 surrogates too early.
fn response_json(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::generated::{ResponseImpl, ResponseInit};
    require_args(args, 1, "Response.json")?;
    let value = Value::Opaque(root(args[0].clone()));
    let init = ResponseInit::from_js(arg(args, 1), ctx)?;
    let result = with_cx(ctx, |cx| {
        <catpaw_web::Web as ResponseImpl>::json(cx, value, init)
    });
    ret(result, ctx)
}

pub fn dictionary_object(v: &JsValue, name: &str) -> JsResult<Option<JsObject>> {
    if v.is_null_or_undefined() {
        return Ok(None);
    }
    v.as_object().map(Some).ok_or_else(|| {
        type_error(&format!(
            "The provided value is not of type '{name}' (an object is required)."
        ))
    })
}

fn plain_member(obj: &JsObject, key: &PropertyKey) -> Option<JsValue> {
    if !obj.is_ordinary() {
        return None;
    }
    if let Some(desc) = obj.borrow().properties().get(key) {
        return desc.value().cloned();
    }
    let Some(proto) = obj.prototype() else {
        return Some(JsValue::undefined());
    };
    if !proto.is_ordinary() {
        return None;
    }
    if let Some(desc) = proto.borrow().properties().get(key) {
        return desc.value().cloned();
    }
    proto.prototype().is_none().then(JsValue::undefined)
}

pub fn dictionary_member(
    obj: &Option<JsObject>,
    name: &str,
    ctx: &mut Context,
) -> JsResult<Option<JsValue>> {
    let Some(obj) = obj else {
        return Ok(None);
    };
    // Event construction and listener options repeatedly access these
    // IDL identifiers. Use the compile-time JS strings for their names.
    let key: PropertyKey = match name {
        "bubbles" => js_string!("bubbles"),
        "cancelable" => js_string!("cancelable"),
        "composed" => js_string!("composed"),
        "detail" => js_string!("detail"),
        "capture" => js_string!("capture"),
        "once" => js_string!("once"),
        "passive" => js_string!("passive"),
        "signal" => js_string!("signal"),
        _ => JsString::from(name),
    }
    .into();
    // Read every member separately. A preceding getter is free to
    // change the next member or the prototype. Only bypass Get for a
    // current data descriptor or for a fully confirmed absence.
    let value = if let Some(value) = plain_member(obj, &key) {
        value
    } else {
        obj.get(key, ctx)?
    };
    Ok((!value.is_undefined()).then_some(value))
}

pub fn new_plain_object(ctx: &mut Context) -> JsObject {
    JsObject::with_object_proto(ctx.intrinsics())
}

pub fn set_member<T: IntoJs>(
    obj: &JsObject,
    name: &str,
    value: T,
    ctx: &mut Context,
) -> JsResult<()> {
    let value = value.into_js(ctx)?;
    obj.create_data_property_or_throw(JsString::from(name), value, ctx)?;
    Ok(())
}

// ------------------------------------------------------------ receivers

pub fn this_node(this: &JsValue, iface: I, ctx: &mut Context) -> JsResult<NodeId> {
    let native = native_value(this, ctx);
    match native {
        Some(Native::Node(id, actual)) if actual.is_a(iface) => Ok(id),
        _ => Err(illegal_invocation()),
    }
}

pub fn this_object(this: &JsValue, iface: I, ctx: &mut Context) -> JsResult<ObjectId> {
    let native = native_value(this, ctx);
    match native {
        Some(Native::Object(id, actual)) if actual.is_a(iface) => Ok(id),
        _ => Err(illegal_invocation()),
    }
}

/// The receiver of an `EventTarget` member. A missing receiver means the
/// global object, as when calling a bare `addEventListener(...)`.
pub fn this_event_target(this: &JsValue, ctx: &mut Context) -> JsResult<EventTargetRef> {
    if this.is_null_or_undefined() {
        return Ok(EventTargetRef::Window);
    }
    event_target_from_js(this, ctx).map_err(|_| illegal_invocation())
}

/// The receiver of a `Window` member: the global object, or nothing at all.
pub fn this_window(this: &JsValue, ctx: &mut Context) -> JsResult<()> {
    if this.is_null_or_undefined() || is_window(this, ctx) {
        Ok(())
    } else {
        Err(illegal_invocation())
    }
}

fn this_or_global(this: &JsValue, ctx: &mut Context) -> JsResult<JsObject> {
    match this.as_object() {
        Some(obj) => Ok(obj),
        None if this.is_null_or_undefined() => Ok(ctx.global_object()),
        None => Err(illegal_invocation()),
    }
}

/// A `[SameObject]` attribute's cached value on its holder.
pub fn cached(this: &JsValue, name: &'static str, ctx: &mut Context) -> Option<JsValue> {
    runtime(ctx)
        .cache_of(this, ctx, |cache| {
            cache
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
        })
        .flatten()
}

pub fn cache(this: &JsValue, name: &'static str, value: &JsValue, ctx: &mut Context) {
    runtime(ctx).cache_of(this, ctx, |cache| {
        if !cache.iter().any(|(n, _)| *n == name) {
            cache.push((name, value.clone()));
        }
    });
}

/// `[PutForwards=target]`: assigning to `attr` assigns to `attr.target`.
pub fn put_forwards(
    this: &JsValue,
    attr: &str,
    target: &str,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<()> {
    let holder = this_or_global(this, ctx)?;
    let forwarded = holder.get(JsString::from(attr), ctx)?;
    let forwarded = forwarded
        .as_object()
        .ok_or_else(|| type_error("The forwarding attribute's value is not an object."))?;
    forwarded.set(JsString::from(target), value.clone(), true, ctx)?;
    Ok(())
}

/// `[Replaceable]`: assigning shadows the attribute with a data property.
pub fn replace_property(
    this: &JsValue,
    name: &str,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<()> {
    let holder = this_or_global(this, ctx)?;
    holder.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .value(value.clone())
            .writable(true)
            .enumerable(true)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(())
}

pub fn count_stub(ctx: &mut Context, label: &'static str) {
    runtime(ctx).page.count_stub(label);
}

/// What a constructor implementation returns for a platform object.
pub trait ConstructedObject {
    fn object_id(self) -> Option<ObjectId>;
}

impl ConstructedObject for ObjectId {
    fn object_id(self) -> Option<ObjectId> {
        Some(self)
    }
}

impl ConstructedObject for EventTargetRef {
    fn object_id(self) -> Option<ObjectId> {
        match self {
            EventTargetRef::Object(id) => Some(id),
            _ => None,
        }
    }
}

/// The prototype for an object being constructed: `new.target.prototype`,
/// so that subclasses get instances of their own.
fn prototype_from_new_target(
    new_target: &JsValue,
    ctx: &mut Context,
) -> JsResult<Option<JsObject>> {
    let Some(constructor) = new_target.as_object() else {
        return Ok(None);
    };
    Ok(constructor.get(js_string!("prototype"), ctx)?.as_object())
}

pub fn wrap_constructed_object(
    id: impl ConstructedObject,
    new_target: &JsValue,
    iface: I,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let id = id
        .object_id()
        .ok_or_else(|| type_error("The constructor did not create an object."))?;
    let rt = runtime(ctx);
    let proto = prototype_from_new_target(new_target, ctx)?;
    let iface = rt.page.interface_of(id).unwrap_or(iface);
    let wrapper = rt.create_object_wrapper(id, iface, proto, ctx)?;
    rt.register_object(id, &wrapper, ctx);
    Ok(wrapper.into())
}

/// Runs a `[CEReactions]` member: custom element reactions enqueued while
/// it runs are invoked once it returns.
pub fn with_ce_reactions(
    ctx: &mut Context,
    f: impl FnOnce(&mut Context) -> JsResult<JsValue>,
) -> JsResult<JsValue> {
    let active = ctx
        .get_data::<RuntimeHandle>()
        .is_some_and(|h| catpaw_web::custom_elements::has_definitions(&h.0.page));
    if !active {
        let result = f(ctx);
        let became_active = ctx
            .get_data::<RuntimeHandle>()
            .is_some_and(|h| catpaw_web::custom_elements::has_definitions(&h.0.page));
        if became_active {
            with_cx(ctx, catpaw_web::custom_elements::drain_backup);
        }
        return result;
    }
    with_cx(ctx, |cx| {
        catpaw_web::custom_elements::push_reactions(cx.page)
    });
    let result = f(ctx);
    with_cx(ctx, catpaw_web::custom_elements::pop_reactions);
    result
}

/// Fast path for Node/Element tree navigation getters avoiding `with_cx`,
/// `enter_realm`, and redundant `Rc<Runtime>` clones.
pub(crate) fn fast_node_link(id: NodeId, name: &str, ctx: &mut Context) -> JsResult<JsValue> {
    let next = {
        let Some(handle) = ctx.get_data::<RuntimeHandle>() else {
            return Err(illegal_invocation());
        };
        let rt = &handle.0;
        let dom = rt.page.dom.borrow();
        let node = dom.get(id).ok_or_else(illegal_invocation)?;
        let target = match name {
            "firstChild" => node.first_child(),
            "lastChild" => node.last_child(),
            "nextSibling" => node.next_sibling(),
            "previousSibling" => node.prev_sibling(),
            "parentNode" => node.parent(),
            "parentElement" => dom.parent_element(id),
            "firstElementChild" => dom.child_elements(id).next(),
            "lastElementChild" => {
                let mut cur = dom.last_child(id);
                while let Some(c) = cur {
                    if dom.is_element(c) {
                        break;
                    }
                    cur = dom.prev_sibling(c);
                }
                cur
            }
            "nextElementSibling" => {
                let mut cur = dom.next_sibling(id);
                while let Some(c) = cur {
                    if dom.is_element(c) {
                        break;
                    }
                    cur = dom.next_sibling(c);
                }
                cur
            }
            "previousElementSibling" => {
                let mut cur = dom.prev_sibling(id);
                while let Some(c) = cur {
                    if dom.is_element(c) {
                        break;
                    }
                    cur = dom.prev_sibling(c);
                }
                cur
            }
            _ => None,
        };
        let Some(target) = target else {
            return Ok(JsValue::null());
        };
        if let Some(slot) = rt.nodes.borrow().get(target) {
            return Ok(slot.wrapper.clone().into());
        }
        target
    };
    Ok(runtime(ctx).wrap_node(next, ctx))
}

// The unforgeable Window.document getter returns this realm's canonical
// document, even after installing script-provided global constructors.
fn window_document(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    this_window(this, ctx)?;
    let rt = &ctx
        .get_data::<RuntimeHandle>()
        .ok_or_else(illegal_invocation)?
        .0;
    if let Some(document) = rt.document.get() {
        return Ok(document.clone());
    }
    let rt = rt.clone();
    let document = rt.wrap_node(rt.page.document(), ctx);
    if document.is_object() {
        let _ = rt.document.set(document.clone());
    }
    Ok(document)
}

fn fast_node_link_getter(
    iface: I,
    name: &'static str,
    original: NativeFunctionPointer,
) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some((id, actual)) = this
            .with_object(|o| o.downcast_ref::<NodeWrapper>().map(|n| (n.id, n.iface)))
            .flatten()
            && (iface == I::Node || actual.is_a(iface))
        {
            return fast_node_link(id, name, ctx);
        }
        original(this, args, ctx)
    })
}

// The two sibling getters have no frame-specific child list. Dispatch
// native wrappers directly and leave Attr and proxy receivers to Web IDL.
fn sibling<const NEXT: bool>(
    this: &JsValue,
    _: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let target = {
        let rt = &ctx
            .get_data::<RuntimeHandle>()
            .ok_or_else(illegal_invocation)?
            .0;
        let id = this
            .with_object(|o| o.downcast_ref::<NodeWrapper>().map(|n| n.id))
            .flatten();
        let Some(id) = id else {
            if is_instance(this, I::Attr, ctx) {
                return Ok(JsValue::null());
            }
            let id = this_node(this, I::Node, ctx)?;
            return fast_node_link(
                id,
                if NEXT {
                    "nextSibling"
                } else {
                    "previousSibling"
                },
                ctx,
            );
        };
        let dom = rt.page.dom.borrow();
        let node = dom.get(id).ok_or_else(illegal_invocation)?;
        let Some(target) = (if NEXT {
            node.next_sibling()
        } else {
            node.prev_sibling()
        }) else {
            return Ok(JsValue::null());
        };
        if let Some(slot) = rt.nodes.borrow().get(target) {
            return Ok(slot.wrapper.clone().into());
        }
        target
    };
    Ok(runtime(ctx).wrap_node(target, ctx))
}

fn fast_name_getter(tag: bool, original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(handle) = ctx.get_data::<RuntimeHandle>()
            && let Some(id) = local_node(&handle.0, this, if tag { I::Element } else { I::Node })
        {
            let dom = handle.0.page.dom.borrow();
            if let Some(node) = dom.get(id) {
                use catpaw_dom::NodeKind;
                match &node.kind {
                    NodeKind::Element(el) if el.name.prefix.is_none() => {
                        let name = &*el.name.local;
                        if !el.is_html()
                            || dom
                                .document_data_of(dom.owner_document(id))
                                .is_some_and(|d| d.is_xml)
                        {
                            return Ok(JsString::from(name).into());
                        }
                        if name.len() <= 64 && name.is_ascii() {
                            let mut buf = [0; 64];
                            let upper = &mut buf[..name.len()];
                            upper.copy_from_slice(name.as_bytes());
                            upper.make_ascii_uppercase();
                            return Ok(JsString::from(std::str::from_utf8(upper).unwrap()).into());
                        }
                    }
                    NodeKind::Text(_) if node.cdata => {
                        return Ok(js_string!("#cdata-section").into());
                    }
                    NodeKind::Text(_) => return Ok(js_string!("#text").into()),
                    NodeKind::Comment(_) => return Ok(js_string!("#comment").into()),
                    NodeKind::DocumentFragment(_) => {
                        return Ok(js_string!("#document-fragment").into());
                    }
                    _ => {}
                }
            }
        }
        original(this, args, ctx)
    })
}

fn fast_node_type_getter(original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(Native::Node(id, _)) = this.with_object(direct_native).flatten()
            && let Some(handle) = ctx.get_data::<RuntimeHandle>()
        {
            let dom = handle.0.page.dom.borrow();
            if dom.contains(id) {
                let code: i32 = match dom.kind(id) {
                    catpaw_dom::NodeKind::Element(_) => 1,
                    catpaw_dom::NodeKind::Text(_) if dom.node(id).cdata => 4,
                    catpaw_dom::NodeKind::Text(_) => 3,
                    catpaw_dom::NodeKind::ProcessingInstruction { .. } => 7,
                    catpaw_dom::NodeKind::Comment(_) => 8,
                    catpaw_dom::NodeKind::Document(_) => 9,
                    catpaw_dom::NodeKind::Doctype(_) => 10,
                    catpaw_dom::NodeKind::DocumentFragment(_) => 11,
                };
                return Ok(JsValue::new(code));
            }
        }
        original(this, args, ctx)
    })
}

fn fast_char_data_getter(node_value: bool, original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(Native::Node(id, actual)) = this.with_object(direct_native).flatten()
            && (node_value || actual.is_a(I::CharacterData))
            && let Some(handle) = ctx.get_data::<RuntimeHandle>()
        {
            let dom = handle.0.page.dom.borrow();
            if dom.contains(id) {
                match dom.kind(id) {
                    catpaw_dom::NodeKind::Text(s) | catpaw_dom::NodeKind::Comment(s) => {
                        return Ok(JsString::from(s.as_str()).into());
                    }
                    catpaw_dom::NodeKind::ProcessingInstruction { data, .. } => {
                        return Ok(JsString::from(data.as_str()).into());
                    }
                    _ if node_value => return Ok(JsValue::null()),
                    _ => {}
                }
            }
        }
        original(this, args, ctx)
    })
}

/// Write common DOMStrings without discarding the existing allocation.
/// Non-ASCII Latin-1 needs transcoding just like UTF-16.
#[inline]
fn assign_string(dst: &mut String, value: &JsString) {
    if let Some(bytes) = value.as_str().as_latin1()
        && bytes.is_ascii()
        && dst.capacity() <= bytes.len().saturating_mul(4).max(256)
    {
        dst.clear();
        dst.push_str(std::str::from_utf8(bytes).expect("ASCII"));
    } else {
        *dst = value.to_std_string_lossy();
    }
}

fn fast_char_data_setter(node_value: bool, original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(Native::Node(id, actual)) = this.with_object(direct_native).flatten()
            && (node_value || actual.is_a(I::CharacterData))
        {
            let val = arg(args, 0);
            if (val.is_string() || (node_value && val.is_null_or_undefined()))
                && let Some(handle) = ctx.get_data::<RuntimeHandle>()
            {
                let page = &handle.0.page;
                if !catpaw_web::custom_elements::has_definitions(page)
                    && !page.has_mutation_observers()
                    && !page.has_live_ranges()
                {
                    let mut dom = page.dom.borrow_mut();
                    if let Some(node) = dom.get(id) {
                        // No character-data write is observable for the same
                        // value once ranges, mutation observers and script/style
                        // parents have been excluded. Preserve the DOM stamp so
                        // cached queries and layout remain current.
                        let special_parent = node.parent().is_some_and(|p| {
                            dom.element(p).is_some_and(|e| {
                                (e.is_html() && matches!(&*e.name.local, "style" | "script"))
                                    || (e.name.ns == catpaw_dom::ns!(svg)
                                        && &*e.name.local == "script")
                            })
                        });
                        if !special_parent {
                            match &node.kind {
                                catpaw_dom::NodeKind::Text(_)
                                | catpaw_dom::NodeKind::Comment(_)
                                | catpaw_dom::NodeKind::ProcessingInstruction { .. } => {
                                    if let Some(text) = node.as_text()
                                        && val.with_string(|value| {
                                            value.as_str().as_latin1().is_some_and(|v| {
                                                v.is_ascii() && v == text.as_bytes()
                                            })
                                        }) == Some(true)
                                    {
                                        return Ok(JsValue::undefined());
                                    }
                                    match dom.get_mut(id).map(|n| &mut n.kind) {
                                        Some(
                                            catpaw_dom::NodeKind::Text(s)
                                            | catpaw_dom::NodeKind::Comment(s),
                                        )
                                        | Some(catpaw_dom::NodeKind::ProcessingInstruction {
                                            data: s,
                                            ..
                                        }) => {
                                            if val.with_string(|v| assign_string(s, v)).is_none() {
                                                s.clear();
                                            }
                                        }
                                        _ => {}
                                    }
                                    return Ok(JsValue::undefined());
                                }
                                _ if node_value => return Ok(JsValue::undefined()),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        original(this, args, ctx)
    })
}

#[inline]
fn simple_dom(page: &PageState) -> bool {
    !catpaw_web::custom_elements::has_definitions(page)
        && !page.has_mutation_observers()
        && !page.has_live_ranges()
}

/// Only accept the canonical wrapper in this runtime. Node IDs from
/// different pages can coincide. Never unwrap a user proxy speculatively.
#[inline]
fn local_node(rt: &Runtime, value: &JsValue, iface: I) -> Option<NodeId> {
    value.with_object(|object| {
        let node = object.downcast_ref::<NodeWrapper>()?;
        let valid = match iface {
            I::Node => true,
            I::Element => rt.element_flags[node.iface as usize],
            _ => node.iface.is_a(iface),
        };
        if !valid || !JsObject::equals(object, &rt.nodes.borrow().get(node.id)?.wrapper) {
            return None;
        }
        Some(node.id)
    })?
}

#[derive(Clone, Copy)]
enum CreateNode {
    Element,
    Text,
    Comment,
    Fragment,
}

fn create_node(
    kind: CreateNode,
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> Option<JsValue> {
    use catpaw_dom::{FragmentKind, NodeKind};
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    // Creation alone changes no tree, live range or observer queue.
    if matches!(kind, CreateNode::Element) && catpaw_web::custom_elements::has_definitions(&rt.page)
    {
        return None;
    }
    let (id, iface) = {
        let mut dom = rt.page.dom.borrow_mut();
        let doc = dom.document();
        // Only the active HTML document has the default global registry
        // and is already the owner assigned by Dom::create.
        if !matches!(dom.kind(doc), NodeKind::Document(data) if !data.is_xml)
            || !this.with_object(|o| {
                rt.document
                    .get()?
                    .with_object(|doc| JsObject::equals(doc, o))
            })??
        {
            return None;
        }
        match (kind, args) {
            (CreateNode::Fragment, []) => (
                dom.create_fragment(FragmentKind::Plain),
                I::DocumentFragment,
            ),
            (CreateNode::Text, [data]) => (dom.create_text(primitive_string(data)?), I::Text),
            (CreateNode::Comment, [data]) => {
                (dom.create_comment(primitive_string(data)?), I::Comment)
            }
            (CreateNode::Element, [tag]) => {
                let node = tag.with_string(|s| {
                    let tag = s.as_str();
                    let bytes = tag.as_latin1()?;
                    // Interned HTML atoms and their generated interfaces. Controls
                    // still go through Dom::create to set document feature flags.
                    use catpaw_dom::local_name;
                    let common = match bytes {
                        b"div" => Some((local_name!("div"), I::HTMLDivElement)),
                        b"span" => Some((local_name!("span"), I::HTMLSpanElement)),
                        b"b" => Some((local_name!("b"), I::HTMLElement)),
                        b"i" => Some((local_name!("i"), I::HTMLElement)),
                        b"li" => Some((local_name!("li"), I::HTMLLIElement)),
                        b"p" => Some((local_name!("p"), I::HTMLParagraphElement)),
                        b"tr" => Some((local_name!("tr"), I::HTMLTableRowElement)),
                        b"td" => Some((local_name!("td"), I::HTMLTableCellElement)),
                        b"a" => Some((local_name!("a"), I::HTMLAnchorElement)),
                        b"button" => Some((local_name!("button"), I::HTMLButtonElement)),
                        b"input" => Some((local_name!("input"), I::HTMLInputElement)),
                        _ => None,
                    };
                    if let Some((local, iface)) = common {
                        return Some((dom.create_html_element_named(local), iface));
                    }
                    if !bytes.first()?.is_ascii_lowercase()
                        || !bytes
                            .iter()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                    {
                        return None;
                    }
                    let name = std::str::from_utf8(bytes).ok()?;
                    if matches!(
                        name,
                        "script" | "style" | "title" | "iframe" | "link" | "meta"
                    ) {
                        return None;
                    }
                    let node = dom.create_html_element(name, Vec::new());
                    if name == "template" {
                        let contents =
                            dom.create_fragment(FragmentKind::TemplateContents { host: node });
                        dom.element_mut(node).unwrap().template_contents = Some(contents);
                    }
                    // All names accepted above are built-ins or unknown
                    // HTML elements. Hyphenated names use the registry.
                    let iface = I::for_html_tag(name)
                        .unwrap_or_else(|| catpaw_web::interface_for_node(&dom, node));
                    Some((node, iface))
                })??;
                node
            }
            _ => return None,
        }
    };
    // Installation can lazily create interface prototypes. The DOM loan
    // must be over before entering the binding layer again.
    if let Some(wrapper) = rt.ordinary_node(id, iface, ctx) {
        return Some(wrapper);
    }
    Some(rt.clone().wrap_fresh_node(id, iface, ctx))
}

fn fast_class_name_getter(original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(handle) = ctx.get_data::<RuntimeHandle>()
            && let Some(id) = local_node(&handle.0, this, I::Element)
            && let Some(el) = handle.0.page.dom.borrow().element(id)
        {
            return Ok(JsString::from(el.attr("class").unwrap_or_default()).into());
        }
        original(this, args, ctx)
    })
}

/// Integer DOMStrings have the same decimal representation in JS and
/// Rust. All other conversions (including objects) stay in Web IDL.
#[inline]
fn primitive_string(value: &JsValue) -> Option<String> {
    value
        .with_string(|s| {
            if let Some(bytes) = s.as_str().as_latin1()
                && bytes.is_ascii()
            {
                return std::str::from_utf8(bytes).expect("ASCII").to_owned();
            }
            s.to_std_string_lossy()
        })
        .or_else(|| value.as_i32().map(|n| n.to_string()))
}

/// No script, form, resource, template, shadow, or document-name hooks.
#[inline]
fn plain_element(el: &catpaw_dom::ElementData) -> bool {
    el.is_html()
        && el.shadow_root.is_none()
        && el.template_contents.is_none()
        && el.form_owner.is_none()
        && (el.name.local == catpaw_dom::local_name!("div")
            || el.name.local == catpaw_dom::local_name!("span")
            || el.name.local == catpaw_dom::local_name!("b")
            || matches!(
                &*el.name.local,
                "a" | "i"
                    | "p"
                    | "li"
                    | "ul"
                    | "ol"
                    | "table"
                    | "thead"
                    | "tbody"
                    | "tfoot"
                    | "tr"
                    | "td"
                    | "th"
                    | "em"
                    | "strong"
                    | "small"
                    | "section"
                    | "article"
                    | "main"
                    | "header"
                    | "footer"
                    | "nav"
                    | "aside"
                    | "body"
                    | "br"
                    | "label"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            ))
}

fn set_simple_attribute(this: &JsValue, args: &[JsValue], ctx: &Context) -> Option<()> {
    let [key, input] = args else { return None };
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    if !simple_dom(&rt.page) {
        return None;
    }
    let id = local_node(rt, this, I::Element)?;
    key.with_string(|s| {
        let key = s.as_str();
        let name = std::str::from_utf8(key.as_latin1()?).ok()?;
        // Positive list of names with no attribute_changed hooks or
        // Trusted Types conversion. In particular id, style, slot, on*,
        // URLs and form state always go through Web.
        if !(matches!(
            name,
            "class" | "title" | "role" | "dir" | "lang" | "hidden" | "tabindex"
        ) || name.starts_with("data-")
            || name.starts_with("aria-"))
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return None;
        }
        let mut dom = rt.page.dom.borrow_mut();
        let element = dom.element(id)?;
        if !plain_element(element) || dom.owner_document(id) != dom.document() {
            return None;
        }
        // setAttribute matches by qualified name, including prefixless
        // attributes in a non-null namespace. Leave those to Web.
        let index = element
            .attrs
            .iter()
            .position(|a| a.name.prefix.is_none() && &*a.name.local == name);
        if index.is_some_and(|i| !element.attrs[i].name.ns.is_empty()) {
            return None;
        }
        // Do not take a mutable arena loan (and advance the change
        // journal) for a coercion that needs the general Web IDL path.
        if let Some(i) = index
            && input.is_string()
        {
            let element = dom.element_mut(id)?;
            input.with_string(|s| assign_string(&mut element.attrs[i].value, s));
            return Some(());
        }
        let value = primitive_string(input)?;
        let element = dom.element_mut(id)?;
        if let Some(i) = index {
            element.attrs[i].value = value;
        } else {
            // Repeated dynamic data-* names otherwise probe the shared
            // atom table for every new element. Bound retention per realm.
            let local = if (8..=128).contains(&name.len()) {
                let mut last = rt.last_attribute.borrow_mut();
                if last.as_deref() != Some(name) {
                    *last = Some(catpaw_dom::LocalName::from(name));
                }
                last.as_ref().unwrap().clone()
            } else {
                catpaw_dom::LocalName::from(name)
            };
            element.push_attr(catpaw_dom::Attr::new(
                catpaw_dom::QualName::new(None, catpaw_dom::ns!(), local),
                value,
            ));
        }
        Some(())
    })?
}

/// The insertion hook resets ancestor selects even for a plain text
/// child. Template contents and shadow trees have additional host edges.
#[inline]
fn plain_parent(dom: &catpaw_dom::Dom, parent: NodeId) -> bool {
    let Some(node) = dom.get(parent) else {
        return false;
    };
    if node.owner_document() != dom.document() {
        return false;
    }
    if matches!(
        node.kind,
        catpaw_dom::NodeKind::DocumentFragment(catpaw_dom::FragmentKind::Plain)
    ) {
        return true;
    }
    node.as_element().is_some_and(plain_element)
        && (node.parent().is_none()
            || !matches!(
                dom.kind(dom.root_of(parent)),
                catpaw_dom::NodeKind::DocumentFragment(_)
            ))
        && (!dom.has_select()
            || !dom
                .ancestors(parent)
                .any(|n| dom.is_html_element(n, "select")))
}

/// Check small, detached subtrees without allocating an insertion list.
/// The caller rules out cycles by comparing the parent's light tree root.
/// Don't walk an arbitrarily large tree just to discover a special node.
#[inline]
fn plain_child(node: &catpaw_dom::Node) -> bool {
    use catpaw_dom::NodeKind;
    match &node.kind {
        NodeKind::Text(_) => !node.cdata,
        NodeKind::Comment(_) => true,
        NodeKind::Element(el) => {
            plain_element(el)
                && !el.attrs.iter().any(|attr| {
                    attr.name.ns.is_empty() && matches!(&*attr.name.local, "style" | "autofocus")
                })
        }
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum TreeOp {
    Append,
    Insert,
    RemoveChild,
    Remove(I),
}

fn tree_operation(
    op: TreeOp,
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> Option<JsResult<JsValue>> {
    use catpaw_web::{
        Web,
        generated::{ChildNodeImpl, NodeImpl},
    };
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    // remove_light_child already checks ranges, observers and custom
    // elements. Do not repeat those checks before the removal.
    if matches!(op, TreeOp::Append | TreeOp::Insert) && !simple_dom(&rt.page) {
        return None;
    }
    let (parent, child) = {
        let mut dom = rt.page.dom.borrow_mut();
        let (parent, child, reference) = match (op, args) {
            (TreeOp::Remove(iface), []) => {
                let child = local_node(rt, this, iface)?;
                if !dom.contains(child) {
                    return None;
                }
                (dom.parent(child)?, child, None)
            }
            (TreeOp::Append | TreeOp::RemoveChild, [child]) => (
                local_node(rt, this, I::Node)?,
                local_node(rt, child, I::Node)?,
                None,
            ),
            (TreeOp::Insert, [child, before]) => {
                let reference = if before.is_null_or_undefined() {
                    None
                } else {
                    Some(local_node(rt, before, I::Node)?)
                };
                (
                    local_node(rt, this, I::Node)?,
                    local_node(rt, child, I::Node)?,
                    reference,
                )
            }
            _ => return None,
        };
        if matches!(op, TreeOp::Append | TreeOp::Insert) {
            // An ancestor through a template or shadow root would require
            // one of those hosts in the subtree, excluded by plain_child.
            let node = dom.get(child)?;
            if !plain_parent(&dom, parent)
                || !plain_child(node)
                || dom.root_of(parent) == child
                || reference.is_some_and(|r| !dom.contains(r) || dom.parent(r) != Some(parent))
            {
                return None;
            }
            let owner = node.owner_document();
            let document = dom.document();
            let adopting = owner != document;
            if adopting
                && (Some(owner) != dom.template_document()
                    || node.parent().is_some()
                    || dom.has_control_state()
                    || !matches!(
                        dom.kind(parent),
                        catpaw_dom::NodeKind::DocumentFragment(catpaw_dom::FragmentKind::Plain)
                    ))
            {
                return None;
            }
            if let Some(first) = node.first_child()
                && !(node.last_child() == Some(first)
                    && dom.get(first).is_some_and(|n| {
                        n.first_child().is_none() && n.owner_document() == owner && plain_child(n)
                    }))
                && !dom.descendants(child).enumerate().all(|(i, id)| {
                    i < 15
                        && dom
                            .get(id)
                            .is_some_and(|n| n.owner_document() == owner && plain_child(n))
                })
            {
                return None;
            }
            if node.parent().is_some() {
                drop(dom);
                if !rt.page.reorder_plain_child(parent, child, reference) {
                    return None;
                }
            } else {
                if reference.is_none() {
                    dom.append_detached_light(parent, child);
                } else {
                    dom.insert_before(parent, child, reference);
                    if adopting {
                        dom.adopt_subtree(child, document);
                    }
                }
                if adopting {
                    drop(dom);
                    rt.page.finish_template_adoption(child, owner, document);
                }
            }
            return Some(Ok(args[0].clone()));
        }
        (parent, child)
    };
    if rt.page.remove_light_child(parent, child) {
        return Some(Ok(if matches!(op, TreeOp::RemoveChild) {
            args[0].clone()
        } else {
            JsValue::undefined()
        }));
    }
    if !simple_dom(&rt.page) {
        return None;
    }
    let result = if matches!(op, TreeOp::RemoveChild) {
        with_cx(ctx, |cx| <Web as NodeImpl>::remove_child(cx, parent, child))
            .map(|_| args[0].clone())
    } else {
        with_cx(ctx, |cx| <Web as ChildNodeImpl>::remove(cx, child)).map(|()| JsValue::undefined())
    };
    Some(result.map_err(|err| exception_to_js(err, ctx)))
}

fn set_simple_text(
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> Option<JsResult<JsValue>> {
    use catpaw_web::{Web, generated::NodeImpl};
    let [value] = args else { return None };
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    if !simple_dom(&rt.page) {
        return None;
    }
    let id = local_node(rt, this, I::Element)?;
    let text = {
        let mut dom = rt.page.dom.borrow_mut();
        if !plain_parent(&dom, id) {
            return None;
        }
        let first = dom.first_child(id);
        if let Some(old) = first
            && (dom.last_child(id) != first || !dom.node(old).is_text() || dom.node(old).cdata)
        {
            return None;
        }
        let text = if value.is_null_or_undefined() {
            String::new()
        } else {
            primitive_string(value)?
        };
        if first.is_none() {
            if !text.is_empty() {
                dom.append_new_text(id, text);
            }
            return Some(Ok(JsValue::undefined()));
        }
        text
    };
    // Even an unwrapped Text can be retained by a static list, an isolated
    // realm or a pending record. Preserve its identity on string replace-all.
    if rt.page.clear_light_children(id) {
        if !text.is_empty() {
            let mut dom = rt.page.dom.borrow_mut();
            dom.append_new_text(id, text);
        }
        return Some(Ok(JsValue::undefined()));
    }
    let result = with_cx(ctx, |cx| {
        <Web as NodeImpl>::set_text_content(cx, id, Some(text))
    });
    Some(ret(result, ctx))
}

fn fast_text_content_setter(original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        set_simple_text(this, args, ctx).unwrap_or_else(|| original(this, args, ctx))
    })
}

fn fast_dom_operation(iface: I, op: &OpDef) -> Option<NativeFunction> {
    let original = op.func;
    let tree = match (iface, op.name) {
        (
            I::Document,
            "createElement" | "createTextNode" | "createComment" | "createDocumentFragment",
        ) => {
            let kind = match op.name {
                "createElement" => CreateNode::Element,
                "createTextNode" => CreateNode::Text,
                "createComment" => CreateNode::Comment,
                _ => CreateNode::Fragment,
            };
            return Some(NativeFunction::from_copy_closure(
                move |this, args, ctx| match create_node(kind, this, args, ctx) {
                    Some(value) => Ok(value),
                    None => original(this, args, ctx),
                },
            ));
        }
        (I::Element, "attachShadow") => {
            return Some(NativeFunction::from_copy_closure(move |this, args, ctx| {
                let options = dictionary_object(arg(args, 0), "ShadowRootInit")?;
                let reference = dictionary_member(&options, "referenceTarget", ctx)?
                    .filter(|v| !v.is_null_or_undefined())
                    .map(|v| string_from_js(&v, ctx))
                    .transpose()?;
                let value = original(this, args, ctx)?;
                let root = node_from_js(&value, I::ShadowRoot, ctx)?;
                runtime(ctx)
                    .reference_targets
                    .borrow_mut()
                    .insert(root, reference);
                Ok(value)
            }));
        }
        (I::Element, "setAttribute") => {
            return Some(NativeFunction::from_copy_closure(move |this, args, ctx| {
                if set_simple_attribute(this, args, ctx).is_some() {
                    return Ok(JsValue::undefined());
                }
                original(this, args, ctx)
            }));
        }
        (I::Node, "cloneNode") => {
            return Some(NativeFunction::from_copy_closure(move |this, args, ctx| {
                if let [deep] = args
                    && deep.to_boolean()
                    && let Some(handle) = ctx.get_data::<RuntimeHandle>()
                    && let Some(id) = local_node(&handle.0, this, I::Element)
                    && let Some(copy) = handle.0.page.clone_element_subtree(id)
                {
                    // Cloning preserves the element interface. Both receivers
                    // are ordinary HTML nodes in this realm.
                    if let Some(Native::Node(_, iface)) = this.with_object(direct_native).flatten()
                        && let Some(wrapper) = handle.0.ordinary_node(copy, iface, ctx)
                    {
                        return Ok(wrapper);
                    }
                    return Ok(handle.0.clone().wrap_node(copy, ctx));
                }
                // Attr inherits Node but its live value is outside the
                // arena. Preserve the attribute_node clone operation.
                if let Some(Native::Object(id, I::Attr)) = this.with_object(direct_native).flatten()
                {
                    return ret(
                        with_cx(ctx, |cx| catpaw_web::clone_attribute(cx, id, None)),
                        ctx,
                    );
                }
                original(this, args, ctx)
            }));
        }
        (I::Node, "appendChild") => TreeOp::Append,
        (I::Node, "insertBefore") => TreeOp::Insert,
        (I::Node, "removeChild") => TreeOp::RemoveChild,
        (I::Element | I::CharacterData, "remove") => TreeOp::Remove(iface),
        _ => return None,
    };
    Some(NativeFunction::from_copy_closure(move |this, args, ctx| {
        tree_operation(tree, this, args, ctx).unwrap_or_else(|| original(this, args, ctx))
    }))
}

fn fast_class_name_setter(original: NativeFunctionPointer) -> NativeFunction {
    NativeFunction::from_copy_closure(move |this, args, ctx| {
        if let Some(Native::Node(id, actual)) = this.with_object(direct_native).flatten()
            && let Some(handle) = ctx.get_data::<RuntimeHandle>()
            && handle.0.element_flags[actual as usize]
            && arg(args, 0).is_string()
        {
            let page = &handle.0.page;
            if simple_dom(page) {
                let mut dom = page.dom.borrow_mut();
                if let Some(data) = dom.element_mut(id) {
                    match data
                        .attrs
                        .iter_mut()
                        .find(|a| a.name.ns.is_empty() && &*a.name.local == "class")
                    {
                        Some(existing) => {
                            args[0].with_string(|s| assign_string(&mut existing.value, s));
                        }
                        None => data.push_attr(catpaw_dom::Attr::new(
                            catpaw_dom::QualName::new(
                                None,
                                catpaw_dom::ns!(),
                                catpaw_dom::local_name!("class"),
                            ),
                            primitive_string(&args[0]).expect("string argument"),
                        )),
                    }
                    return Ok(JsValue::undefined());
                }
            }
        }
        original(this, args, ctx)
    })
}

/// <https://html.spec.whatwg.org/multipage/dom.html#html-element-constructors>:
/// the constructor of an HTML element interface, which serves the custom
/// element classes that extend it (`super()` ends up here).
pub fn html_constructor(new_target: &JsValue, iface: I, ctx: &mut Context) -> JsResult<JsValue> {
    let illegal = || type_error("Illegal constructor");
    let Some(target) = new_target.as_object() else {
        return Err(illegal());
    };
    let rt = runtime(ctx);
    // The interface itself cannot be constructed.
    let own = rt
        .proto(iface)
        .and_then(|proto| proto.get(js_string!("constructor"), ctx).ok())
        .and_then(|c| c.as_object());
    if own.is_some_and(|own| JsObject::equals(&own, &target)) {
        return Err(illegal());
    }
    let definition = catpaw_web::custom_elements::constructors(&rt.page)
        .into_iter()
        .find(|(_, constructor)| {
            rooted(&constructor.root)
                .as_object()
                .is_some_and(|c| JsObject::equals(&c, &target))
        })
        .map(|(index, _)| index);
    let Some(index) = definition else {
        return Err(illegal());
    };
    // An autonomous custom element extends HTMLElement; a customized
    // built-in extends the interface of the element it customizes.
    let expected = catpaw_web::custom_elements::with_definition(&rt.page, index, |d| {
        if d.is_autonomous() {
            I::HTMLElement
        } else {
            I::for_html_tag(d.local_name()).unwrap_or(I::HTMLElement)
        }
    });
    if expected != Some(iface) {
        return Err(illegal());
    }
    let proto = prototype_from_new_target(new_target, ctx)?.or_else(|| rt.proto(iface));

    let claimed = catpaw_web::custom_elements::claim_construction(&rt.page, index)
        .map_err(|e| exception_to_js(e, ctx))?;
    let element = match claimed {
        Some(element) => element,
        None => {
            let document = rt.page.document();
            with_cx(ctx, |cx| {
                catpaw_web::custom_elements::create_for_constructor(cx, index, document)
            })
            .ok_or_else(illegal)?
        }
    };
    let wrapper = rt.wrap_node(element, ctx);
    if let Some(object) = wrapper.as_object() {
        object.set_prototype(proto);
    }
    Ok(wrapper)
}

pub fn wrap_constructed_node(
    id: NodeId,
    new_target: &JsValue,
    iface: I,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    let proto = prototype_from_new_target(new_target, ctx)?.or_else(|| rt.proto(iface));
    let wrapper = JsObject::from_proto_and_data_in_context(ctx, proto, NodeWrapper { id, iface });
    rt.nodes.borrow_mut().insert(
        id,
        NodeSlot {
            wrapper: wrapper.clone(),
            cache: Vec::new(),
        },
    );
    Ok(wrapper.into())
}

// ---------------------------------------------------------- proxy traps

/// A canonical array index: the decimal form of an integer below 2^32 - 1.
fn array_index(name: &str) -> Option<u32> {
    if name.is_empty() || (name.len() > 1 && name.starts_with('0')) {
        return None;
    }
    if !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse::<u32>().ok().filter(|&n| n != u32::MAX)
}

struct Trap {
    target: JsObject,
    handle: Handle,
    def: &'static ExoticDef,
}

fn trap(args: &[JsValue], ctx: &mut Context) -> JsResult<Trap> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let (handle, iface) = {
        if let Some(w) = target.downcast_ref::<ObjectWrapper>() {
            (Handle::Object(w.id), w.iface)
        } else if let Some(w) = target.downcast_ref::<NodeWrapper>() {
            (Handle::Node(w.id), w.iface)
        } else {
            return Err(illegal_invocation());
        }
    };
    let def = runtime(ctx).exotic(iface).ok_or_else(illegal_invocation)?;
    Ok(Trap {
        target,
        handle,
        def,
    })
}

/// The property name of a trap's key argument, unless it is a symbol.
fn trap_key(key: &JsValue) -> Option<String> {
    key.as_string().map(|s| s.to_std_string_lossy())
}

fn property_key(key: &JsValue, ctx: &mut Context) -> JsResult<PropertyKey> {
    key.to_property_key(ctx)
}

/// Whether the named property `name` is visible on the object.
fn named_visible(
    t: &Trap,
    name: &str,
    key: &JsValue,
    ctx: &mut Context,
) -> JsResult<Option<JsValue>> {
    let Some(named_get) = t.def.named_get else {
        return Ok(None);
    };
    if !t.def.override_builtins && t.target.has_property(property_key(key, ctx)?, ctx)? {
        return Ok(None);
    }
    named_get(t.handle, name, ctx)
}

// Test the actual getter every time. A shape check alone cannot detect
// replacement by another accessor with the same descriptor flags.
#[inline]
fn native_list_length(rt: &Runtime, iface: I, proto: &JsObject, key: &PropertyKey) -> bool {
    debug_assert!(matches!(iface, I::NodeList | I::HTMLCollection));
    let Some((canonical, installed)) = rt.list_lengths[usize::from(iface == I::NodeList)].get()
    else {
        return false;
    };
    JsObject::equals(canonical, proto)
        && proto.borrow().properties().get(key).is_some_and(|desc| {
            desc.get().is_some_and(|getter| {
                getter.with_object(|g| JsObject::equals(installed, g)) == Some(true)
            })
        })
}

/// A combined length and index read is observable if an accessor,
/// expando or prototype has changed. Only return an existing wrapper, so
/// moving the iterator forward cannot race an author callback or GC.
fn collection_next(target: &JsObject, index: u32, ctx: &Context) -> Option<Option<JsValue>> {
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    existing_entry(rt, target, index)
}

// Only the host data is available during compiled calls. Do not
// synthesize a wrapper, invoke JS or keep a method across DOM mutations.
fn probe_data(
    target: &JsObject,
    key: &PropertyKey,
    data: &boa_engine::HostDefined<dyn std::any::Any>,
) -> Option<Option<JsValue>> {
    let rt = &data.get::<RuntimeHandle>()?.0;
    match key {
        PropertyKey::Index(index) => existing_entry(rt, target, index.get()),
        PropertyKey::String(_) => {
            let w = target.downcast_ref::<NodeWrapper>()?;
            if w.iface != I::Document || !catpaw_web::known_unnamed_document(&rt.page, w.id) {
                return None;
            }
            drop(w);
            let proto = target.prototype()?;
            let protos = rt.protos.try_borrow().ok()?;
            if !JsObject::equals(protos[I::Document as usize].as_ref()?, &proto) {
                return None;
            }
            let descriptor = proto.try_borrow().ok()?.properties().get(key)?;
            Some(Some(descriptor.value()?.clone()))
        }
        _ => None,
    }
}

fn existing_entry(rt: &Runtime, target: &JsObject, index: u32) -> Option<Option<JsValue>> {
    let (id, iface) = {
        let wrapper = target.downcast_ref::<ObjectWrapper>()?;
        (wrapper.id, wrapper.iface)
    };
    if !matches!(iface, I::NodeList | I::HTMLCollection) {
        return None;
    }
    let length = PropertyKey::String(js_string!("length"));
    if rt.defs[iface as usize]?.exotic.as_ref()?.override_builtins {
        return None;
    }
    let proto = {
        let target = target.borrow();
        if target.properties().contains_key(&length)
            || target.properties().contains_key(&index.into())
        {
            return None;
        }
        target.prototype()?
    };
    if !native_list_length(rt, iface, &proto, &length) {
        return None;
    }
    let Some(node) = catpaw_web::cached_list_entry(&rt.page, id, iface, index)? else {
        return Some(None);
    };
    let value = rt.nodes.borrow().get(node)?.wrapper.clone();
    Some(Some(value.into()))
}

/// The Web IDL proxy already has the property key. For indexed properties
/// avoid converting an integer to a JS string, then a Rust string, then
/// parsing it back. Named lookups still use the full visibility algorithm.
fn legacy_lookup(
    target: &JsObject,
    key: &PropertyKey,
    ctx: &mut Context,
) -> Option<JsResult<JsValue>> {
    if let PropertyKey::Symbol(symbol) = key {
        if *symbol == ctx.get_data::<RuntimeHandle>()?.0.target_symbol {
            return Some(Ok(target.clone().into()));
        }
        return None;
    }
    // A document lets its supported names shadow even the prototype.
    // Resolve the active name first and keep the same receiver as trap_get.
    // Ordinary expandos and author accessors are read on every miss.
    let node_wrapper = match key {
        PropertyKey::String(_) => target
            .downcast_ref::<NodeWrapper>()
            .map(|w| (w.id, w.iface)),
        _ => None,
    };
    if let PropertyKey::String(name) = key
        && let Some((node, iface)) = node_wrapper
        && (iface == I::Document || iface.is_a(I::Document))
    {
        let rt = &ctx.get_data::<RuntimeHandle>()?.0;
        if iface == I::Document && catpaw_web::known_unnamed_document(&rt.page, node) {
            // A live, ordinary Document.prototype data property can be
            // read directly. Never cache a function, bypass an expando,
            // or invoke an accessor with a different receiver.
            if !target.borrow().properties().contains_key(key)
                && let Some(proto) = target.prototype()
                && rt.protos.borrow()[I::Document as usize]
                    .as_ref()
                    .is_some_and(|p| JsObject::equals(p, &proto))
                && let Some(desc) = proto.borrow().properties().get(key)
                && let Some(value) = desc.value()
            {
                return Some(Ok(value.clone()));
            }
        } else {
            let def = if iface == I::Document {
                rt.defs[I::Document as usize]?.exotic.as_ref()?
            } else {
                rt.exotic(iface)?
            };
            if !def.override_builtins || def.indexed_get.is_some() {
                return None;
            }
            let named = def.named_get?;
            match named(Handle::Node(node), &name.to_std_string_lossy(), ctx) {
                Ok(None) => {}
                Ok(Some(value)) => return Some(Ok(value)),
                Err(error) => return Some(Err(error)),
            }
        }
        return Some(target.get(key.clone(), ctx));
    }
    let (handle, iface) = {
        let wrapper = target.downcast_ref::<ObjectWrapper>()?;
        (Handle::Object(wrapper.id), wrapper.iface)
    };
    let rt = &ctx.get_data::<RuntimeHandle>()?.0;
    let def = if matches!(iface, I::HTMLCollection | I::NodeList) {
        rt.defs[iface as usize]?.exotic.as_ref()?
    } else {
        rt.exotic(iface)?
    };
    if iface == I::DOMStringMap
        && def.override_builtins
        && let PropertyKey::String(key) = key
        && let Some(bytes) = key.as_str().as_latin1()
        && bytes.iter().all(u8::is_ascii_lowercase)
    {
        // These keys map verbatim to the suffix of a null-namespace
        // data-* attribute. Keep the live proxy and its normal miss path.
        let node = rt
            .page
            .try_with::<catpaw_web::element::StringMapObject, _>(handle.object(), |map| {
                map.element
            })?;
        let dom = rt.page.dom.borrow();
        let attr = dom.element(node)?.attrs.iter().find(|a| {
            a.name.ns.is_empty() && a.name.local.as_bytes().strip_prefix(b"data-") == Some(bytes)
        })?;
        return Some(Ok(JsString::from(attr.value.as_str()).into()));
    }
    if let PropertyKey::Index(index) = key
        && let Some(read) = def.indexed_get
    {
        if matches!(iface, I::NodeList | I::HTMLCollection)
            && let Some(item) =
                catpaw_web::cached_list_entry(&rt.page, handle.object(), iface, index.get())
        {
            let Some(node) = item else {
                return Some(Ok(JsValue::undefined()));
            };
            if let Some(slot) = rt.nodes.borrow().get(node) {
                return Some(Ok(slot.wrapper.clone().into()));
            }
            return Some(Ok(rt.clone().wrap_node(node, ctx)));
        }
        return Some(read(handle, index.get(), ctx).map(Option::unwrap_or_default));
    }
    // A collection's length must stay live throughout iteration. Use
    // the IDL length operation only while the exact installed getter
    // remains visible. Own properties, replacement prototypes and user
    // accessors all use normal lookup and the proxy invariant checks.
    if let PropertyKey::String(name) = key
        && name == &js_string!("length")
        && matches!(iface, I::NodeList | I::HTMLCollection)
        && !def.override_builtins
        && let Some(length) = def.length
        && !target.borrow().properties().contains_key(key)
        && let Some(proto) = target.prototype()
        && native_list_length(rt, iface, &proto, key)
    {
        if let Some(len) = rt.page.cached_list_length(handle.object(), iface) {
            return Some(Ok(JsValue::from(len)));
        }
        return Some(length(handle, ctx).map(JsValue::from));
    }
    if def.named_get.is_none() && def.indexed_get.is_some() {
        return Some(target.get(key.clone(), ctx));
    }
    None
}

fn frame_names(h: Handle, ctx: &mut Context) -> Option<&'static [&'static str]> {
    let rt = runtime(ctx);
    let objects = rt.objects.borrow();
    let (_, element) = objects
        .get(&h.object())?
        .cache
        .iter()
        .find(|(key, _)| *key == "[[FrameStyleElement]]")?;
    let Native::Node(id, _) = element.with_object(direct_native).flatten()? else {
        return None;
    };
    Some(catpaw_web::cssom::frame_style_names(&rt.page, id))
}

fn style_length(h: Handle, ctx: &mut Context) -> JsResult<u32> {
    use catpaw_web::{Web, generated::CSSStyleDeclarationImpl};
    if let Some(names) = frame_names(h, ctx) {
        return Ok(names.len() as u32);
    }
    with_cx(ctx, |cx| Web::length(cx, h.object())).map_err(|e| exception_to_js(e, ctx))
}

fn style_index(h: Handle, index: u32, ctx: &mut Context) -> JsResult<Option<JsValue>> {
    use catpaw_web::{Web, generated::CSSStyleDeclarationImpl};
    if let Some(names) = frame_names(h, ctx) {
        return Ok(names.get(index as usize).map(|n| JsString::from(*n).into()));
    }
    let value = with_cx(ctx, |cx| Web::indexed_get(cx, h.object(), index));
    ret_opt(value, ctx)
}

fn trap_get(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    let Some(name) = trap_key(key) else {
        if let Some(symbol) = key.as_symbol()
            && symbol == runtime(ctx).target_symbol
        {
            return Ok(t.target.into());
        }
        return t.target.get(property_key(key, ctx)?, ctx);
    };
    if let Some(index) = array_index(&name)
        && let Some(indexed_get) = t.def.indexed_get
    {
        return Ok(indexed_get(t.handle, index, ctx)?.unwrap_or_default());
    }
    if let Some(value) = named_visible(&t, &name, key, ctx)? {
        return Ok(value);
    }
    t.target.get(property_key(key, ctx)?, ctx)
}

/// A named property set (`style.color = …`, `dataset.x = …`) is a
/// `[CEReactions]` member in the IDL: the attribute changes it makes reach
/// custom elements before it returns, not at the next DOM call.
fn named_set_with_reactions(
    named_set: NamedSetFn,
    handle: Handle,
    name: &str,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<()> {
    with_ce_reactions(ctx, |ctx| {
        named_set(handle, name, value, ctx).map(|()| JsValue::undefined())
    })
    .map(|_| ())
}

fn trap_set(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    let value = arg(args, 2);
    if let Some(name) = trap_key(key) {
        if let Some(index) = array_index(&name)
            && t.def.indexed_get.is_some()
        {
            let select = match t.handle {
                Handle::Node(n)
                    if t.target
                        .downcast_ref::<NodeWrapper>()
                        .is_some_and(|w| w.iface == I::HTMLSelectElement) =>
                {
                    Some(n)
                }
                Handle::Object(id) => catpaw_web::options_owner(&runtime(ctx).page, id),
                _ => None,
            };
            let Some(select) = select else {
                return Ok(JsValue::new(false));
            };
            let option = if value.is_null_or_undefined() {
                None
            } else {
                Some(node_from_js(value, I::HTMLOptionElement, ctx)?)
            };
            return with_ce_reactions(ctx, |ctx| {
                let result = with_cx(ctx, |cx| {
                    catpaw_web::set_option_at(cx, select, index, option)
                });
                result
                    .map(|_| JsValue::new(true))
                    .map_err(|e| exception_to_js(e, ctx))
            });
        }
        if let Some(named_set) = t.def.named_set {
            let shadowed =
                t.def.attribute_like && t.target.has_property(property_key(key, ctx)?, ctx)?;
            if !shadowed {
                named_set_with_reactions(named_set, t.handle, &name, value, ctx)?;
                return Ok(JsValue::new(true));
            }
        }
    }
    let ok = t
        .target
        .set(property_key(key, ctx)?, value.clone(), false, ctx)?;
    Ok(JsValue::new(ok))
}

/// What a name on the window refers to, as script sees it: an element, a
/// collection of several, or nothing.
fn named_window_value(name: &str, ctx: &mut Context) -> JsResult<Option<JsValue>> {
    match with_cx(ctx, |cx| catpaw_web::named_window_property(cx, name)) {
        Some(value) => ret(Ok(value), ctx).map(Some),
        None => Ok(None),
    }
}

fn named_window_get(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key)
        && let Some(value) = named_window_value(&name, ctx)?
    {
        return Ok(value);
    }
    target.get(property_key(key, ctx)?, ctx)
}

fn named_window_has(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key)
        && named_window_value(&name, ctx)?.is_some()
    {
        return Ok(JsValue::new(true));
    }
    let has = target.has_property(property_key(key, ctx)?, ctx)?;
    Ok(JsValue::new(has))
}

fn named_window_descriptor(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key)
        && let Some(value) = named_window_value(&name, ctx)?
    {
        return data_descriptor(value, false, false, ctx);
    }
    let key = property_key(key, ctx)?;
    Ok(own_descriptor(&target, &key, ctx)?
        .map(JsValue::from)
        .unwrap_or_default())
}

fn trap_has(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key) {
        if let Some(index) = array_index(&name)
            && let Some(indexed_get) = t.def.indexed_get
        {
            return Ok(JsValue::new(indexed_get(t.handle, index, ctx)?.is_some()));
        }
        if named_visible(&t, &name, key, ctx)?.is_some() {
            return Ok(JsValue::new(true));
        }
    }
    let has = t.target.has_property(property_key(key, ctx)?, ctx)?;
    Ok(JsValue::new(has))
}

fn trap_delete(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key) {
        if let Some(index) = array_index(&name)
            && let Some(indexed_get) = t.def.indexed_get
        {
            // Indexed properties cannot be deleted while they exist.
            let exists = indexed_get(t.handle, index, ctx)?.is_some();
            return Ok(JsValue::new(!exists));
        }
        if named_visible(&t, &name, key, ctx)?.is_some() {
            return Ok(JsValue::new(match t.def.named_delete {
                Some(named_delete) => {
                    let handle = t.handle;
                    with_ce_reactions(ctx, |ctx| {
                        named_delete(handle, &name, ctx).map(JsValue::new)
                    })?
                    .to_boolean()
                }
                None => false,
            }));
        }
    }
    let deleted = t
        .target
        .delete_property_or_throw(property_key(key, ctx)?, ctx)
        .unwrap_or(false);
    Ok(JsValue::new(deleted))
}

fn trap_own_keys(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let mut keys: Vec<JsValue> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    if let Some(length) = t.def.length {
        for i in 0..length(t.handle, ctx)? {
            let name = i.to_string();
            keys.push(JsString::from(name.as_str()).into());
            seen.push(name);
        }
    }
    if let Some(named_properties) = t.def.named_properties {
        for name in named_properties(t.handle, ctx)? {
            if seen.contains(&name) {
                continue;
            }
            let key: JsValue = JsString::from(name.as_str()).into();
            if !t.def.override_builtins && t.target.has_property(property_key(&key, ctx)?, ctx)? {
                continue;
            }
            keys.push(key);
            seen.push(name);
        }
    }
    for key in t.target.own_property_keys(ctx)? {
        match key {
            PropertyKey::Symbol(symbol) => keys.push(symbol.into()),
            other => {
                if let Some(name) = key_to_string(&other)
                    && !seen.contains(&name)
                {
                    keys.push(JsString::from(name.as_str()).into());
                    seen.push(name);
                }
            }
        }
    }
    Ok(JsArray::from_iter(keys, ctx).into())
}

fn data_descriptor(
    value: JsValue,
    writable: bool,
    enumerable: bool,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let descriptor = new_plain_object(ctx);
    descriptor.create_data_property_or_throw(js_string!("value"), value, ctx)?;
    descriptor.create_data_property_or_throw(js_string!("writable"), writable, ctx)?;
    descriptor.create_data_property_or_throw(js_string!("enumerable"), enumerable, ctx)?;
    descriptor.create_data_property_or_throw(js_string!("configurable"), true, ctx)?;
    Ok(descriptor.into())
}

/// `Object.getOwnPropertyDescriptor(obj, key)` as a descriptor object.
fn own_descriptor(
    obj: &JsObject,
    key: &PropertyKey,
    ctx: &mut Context,
) -> JsResult<Option<JsObject>> {
    let function = ctx
        .intrinsics()
        .constructors()
        .object()
        .constructor()
        .get(js_string!("getOwnPropertyDescriptor"), ctx)?;
    let Some(function) = function.as_callable() else {
        return Ok(None);
    };
    let key: JsValue = match key {
        PropertyKey::String(s) => s.clone().into(),
        PropertyKey::Symbol(s) => s.clone().into(),
        PropertyKey::Index(i) => JsString::from(i.get().to_string()).into(),
    };
    let result = function.call(&JsValue::undefined(), &[obj.clone().into(), key], ctx)?;
    Ok(result.as_object())
}

fn trap_get_own_property_descriptor(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    if let Some(name) = trap_key(key) {
        if let Some(index) = array_index(&name)
            && let Some(indexed_get) = t.def.indexed_get
        {
            return match indexed_get(t.handle, index, ctx)? {
                Some(value) => data_descriptor(value, false, true, ctx),
                None => Ok(JsValue::undefined()),
            };
        }
        if let Some(value) = named_visible(&t, &name, key, ctx)? {
            let enumerable = !t.def.unenumerable_names;
            return data_descriptor(value, t.def.named_set.is_some(), enumerable, ctx);
        }
    }
    let key = property_key(key, ctx)?;
    Ok(own_descriptor(&t.target, &key, ctx)?
        .map(JsValue::from)
        .unwrap_or_default())
}

fn trap_define_property(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let t = trap(args, ctx)?;
    let key = arg(args, 1);
    let descriptor = arg(args, 2);
    if let Some(name) = trap_key(key) {
        if array_index(&name).is_some() && t.def.indexed_get.is_some() {
            return Ok(JsValue::new(false));
        }
        if let Some(named_set) = t.def.named_set
            && let Some(descriptor) = descriptor.as_object()
        {
            let value = descriptor.get(js_string!("value"), ctx)?;
            named_set_with_reactions(named_set, t.handle, &name, &value, ctx)?;
            return Ok(JsValue::new(true));
        }
    }
    let descriptor = descriptor.to_property_descriptor(ctx)?;
    let ok = t
        .target
        .define_property_or_throw(property_key(key, ctx)?, descriptor, ctx)
        .is_ok();
    Ok(JsValue::new(ok))
}

// ---------------------------------------------------------- installation

fn illegal_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Err(type_error("Illegal constructor"))
}

fn function_js(
    ctx: &Context,
    f: NativeFunction,
    name: JsString,
    length: usize,
    constructor: bool,
) -> JsObject {
    FunctionObjectBuilder::new(ctx.realm(), f)
        .name(name)
        .length(length)
        .constructor(constructor)
        .build()
        .into()
}

fn function(
    ctx: &Context,
    f: NativeFunction,
    name: &str,
    length: usize,
    constructor: bool,
) -> JsObject {
    function_js(ctx, f, JsString::from(name), length, constructor)
}

/// The property and its two lazy accessor functions share one name.
/// Only immutable strings are shared, never objects from another realm.
fn lazy_property(
    ctx: &Context,
    object: &JsObject,
    key: JsString,
    get: NativeFunction,
    set: NativeFunction,
) {
    let accessor = |native, length| {
        FunctionObjectBuilder::new(ctx.realm(), native)
            .name(key.clone())
            .length(length)
            .constructor(false)
            .build()
    };
    let descriptor = PropertyDescriptor::builder()
        .get(accessor(get, 0))
        .set(accessor(set, 1))
        .enumerable(false)
        .configurable(true)
        .build();
    object.insert_property(key, descriptor);
}

fn method_descriptor(function: JsObject) -> PropertyDescriptor {
    PropertyDescriptor::builder()
        .value(function)
        .writable(true)
        .enumerable(true)
        .configurable(true)
        .build()
}

fn hidden_descriptor(value: impl Into<JsValue>) -> PropertyDescriptor {
    PropertyDescriptor::builder()
        .value(value)
        .writable(true)
        .enumerable(false)
        .configurable(true)
        .build()
}

// The HTML tree builder turns the template contents fragment into the
// shadow root. Read its template metadata while those nodes are still in
// the parser's mutation journal, without exposing the template in the DOM.
fn remember_reference_targets(rt: &Runtime, since: u64) {
    let dom = rt.page.dom.borrow();
    let mut targets = rt.reference_targets.borrow_mut();
    for change in dom.changes_since(since).unwrap_or_default() {
        if let catpaw_dom::Change::Data(id) = *change
            && let Some(el) = dom.element(id)
            && let Some(root) = el.template_contents
            && let Some(value) = el.attr("shadowrootreferencetarget")
            && dom.shadow_host(root).is_some()
        {
            targets
                .entry(root)
                .or_insert_with(|| Some(value.to_owned()));
        }
    }
}

fn reference_target(rt: &Runtime, root: NodeId) -> Option<String> {
    if !rt.reference_targets.borrow().contains_key(&root) {
        remember_reference_targets(rt, 0);
    }
    rt.reference_targets
        .borrow_mut()
        .entry(root)
        .or_default()
        .clone()
}

// Resolve through any number of reference targets for type checks.
// The public getter continues to expose the original host.
fn resolved_reference(rt: &Runtime, mut node: NodeId) -> Option<NodeId> {
    let dom = rt.page.dom.borrow();
    while let Some(root) = dom.element(node)?.shadow_root {
        let Some(id) = reference_target(rt, root) else {
            break;
        };
        if id.is_empty() {
            return None;
        }
        node = dom
            .descendants(root)
            .find(|&n| dom.attr(n, "id") == Some(&id))?;
    }
    Some(node)
}

fn related_element(rt: &Runtime, element: NodeId, attr: &str) -> Option<NodeId> {
    let dom = rt.page.dom.borrow();
    let id = dom.attr(element, attr).filter(|id| !id.is_empty())?;
    let root = dom.root_of(element);
    let host = std::iter::once(root)
        .chain(dom.descendants(root))
        .find(|&n| dom.attr(n, "id") == Some(id))?;
    let target = resolved_reference(rt, host)?;
    let el = dom.element(target)?;
    let valid = el.is_html()
        && match attr {
            "form" => &*el.name.local == "form",
            "list" => &*el.name.local == "datalist",
            "for" => match &*el.name.local {
                "button" | "meter" | "output" | "progress" | "select" | "textarea" => true,
                "input" => !el
                    .attr("type")
                    .is_some_and(|v| v.eq_ignore_ascii_case("hidden")),
                _ => false,
            },
            _ => false,
        };
    valid.then_some(host)
}

fn reflect_elements(
    ctx: &Context,
    holder: &JsObject,
    iface: I,
    prop: &'static str,
    attr: &'static str,
    many: bool,
) {
    let access = move |this: &JsValue, args: &[JsValue], ctx: &mut Context| {
        this_node(this, iface, ctx)?;
        let rt = runtime(ctx);
        const KEY: &str = "[[ElementRelations]]";
        let cached = rt.builtins.borrow().get(KEY).cloned();
        let api = if let Some(f) = cached {
            f
        } else {
            let f = extension_call(ctx, include_str!("extensions/relations.js"), &[])?;
            rt.builtins.borrow_mut().insert(KEY, f.clone());
            f
        };
        let mut params = vec![this.clone(), JsString::from(attr).into(), many.into()];
        params.extend_from_slice(args);
        api.as_callable()
            .ok_or_else(illegal_invocation)?
            .call(&JsValue::undefined(), &params, ctx)
    };
    let getter = NativeFunction::from_copy_closure(move |this, _, ctx| access(this, &[], ctx));
    let setter = NativeFunction::from_copy_closure(move |this, args, ctx| {
        access(this, std::slice::from_ref(arg(args, 0)), ctx)
    });
    holder.insert_property(
        intern_str(prop),
        PropertyDescriptor::builder()
            .get(function_js(ctx, getter, intern_get(prop), 0, false))
            .set(function_js(ctx, setter, intern_set(prop), 1, false))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
}

// These accessors capture only a static IDL or content attribute name.
// Use the same function-pointer tables as generated bindings. The script
// functions and their prototype properties still belong to each realm.
macro_rules! reflected_attributes {
    ($get:ident, $set:ident, $(($name:expr, $key:literal)),+ $(,)?) => {
        &[$(AttrDef {
            name: $name,
            getter: |this, _, ctx| $get(this, $key, ctx),
            setter: Some(|this, args, ctx| $set(this, $key, arg(args, 0), ctx)),
        }),+]
    };
}

fn get_handler(this: &JsValue, name: &'static str, ctx: &mut Context) -> JsResult<JsValue> {
    let owner = this_event_target(this, ctx)?;
    let result = with_cx(ctx, |cx| catpaw_web::events::event_handler(cx, owner, name));
    ret(result, ctx)
}

fn set_handler(
    this: &JsValue,
    name: &'static str,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let owner = this_event_target(this, ctx)?;
    let cb = event_handler_from_js(value, ctx)?;
    let result = with_cx(ctx, |cx| {
        catpaw_web::events::set_event_handler(cx, owner, name, cb)
    });
    ret(result, ctx)
}

static MOTION_HANDLERS: &[AttrDef] = reflected_attributes!(
    get_handler,
    set_handler,
    ("onanimationstart", "animationstart"),
    ("onanimationend", "animationend"),
    ("onanimationiteration", "animationiteration"),
    ("onanimationcancel", "animationcancel"),
    ("ontransitionrun", "transitionrun"),
    ("ontransitionstart", "transitionstart"),
    ("ontransitionend", "transitionend"),
    ("ontransitioncancel", "transitioncancel"),
    (
        "oncontentvisibilityautostatechange",
        "contentvisibilityautostatechange"
    ),
);

fn get_aria(this: &JsValue, attr: &'static str, ctx: &mut Context) -> JsResult<JsValue> {
    let node = this_node(this, I::Element, ctx)?;
    let value = with_cx(ctx, |cx| {
        catpaw_web::reflect::get_nullable_string(cx, node, attr)
    });
    ret(value, ctx)
}

fn set_aria(
    this: &JsValue,
    attr: &'static str,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let node = this_node(this, I::Element, ctx)?;
    let value = if value.is_null_or_undefined() {
        None
    } else {
        Some(string_from_js(value, ctx)?)
    };
    with_ce_reactions(ctx, |ctx| {
        let result = with_cx(ctx, |cx| {
            catpaw_web::reflect::set_nullable_string(cx, node, attr, value)
        });
        ret(result, ctx)
    })
}

/// Nullable DOMString members of ARIAMixin reflect content attributes
/// on Element. ElementInternals retains its own separate author defaults.
static ARIA_STRINGS: &[AttrDef] = reflected_attributes!(
    get_aria,
    set_aria,
    ("role", "role"),
    ("ariaAtomic", "aria-atomic"),
    ("ariaAutoComplete", "aria-autocomplete"),
    ("ariaBrailleLabel", "aria-braillelabel"),
    ("ariaBrailleRoleDescription", "aria-brailleroledescription"),
    ("ariaBusy", "aria-busy"),
    ("ariaChecked", "aria-checked"),
    ("ariaColCount", "aria-colcount"),
    ("ariaColIndex", "aria-colindex"),
    ("ariaColIndexText", "aria-colindextext"),
    ("ariaColSpan", "aria-colspan"),
    ("ariaCurrent", "aria-current"),
    ("ariaDescription", "aria-description"),
    ("ariaDisabled", "aria-disabled"),
    ("ariaExpanded", "aria-expanded"),
    ("ariaHasPopup", "aria-haspopup"),
    ("ariaHidden", "aria-hidden"),
    ("ariaInvalid", "aria-invalid"),
    ("ariaKeyShortcuts", "aria-keyshortcuts"),
    ("ariaLabel", "aria-label"),
    ("ariaLevel", "aria-level"),
    ("ariaLive", "aria-live"),
    ("ariaModal", "aria-modal"),
    ("ariaMultiLine", "aria-multiline"),
    ("ariaMultiSelectable", "aria-multiselectable"),
    ("ariaOrientation", "aria-orientation"),
    ("ariaPlaceholder", "aria-placeholder"),
    ("ariaPosInSet", "aria-posinset"),
    ("ariaPressed", "aria-pressed"),
    ("ariaReadOnly", "aria-readonly"),
    ("ariaRelevant", "aria-relevant"),
    ("ariaRequired", "aria-required"),
    ("ariaRoleDescription", "aria-roledescription"),
    ("ariaRowCount", "aria-rowcount"),
    ("ariaRowIndex", "aria-rowindex"),
    ("ariaRowIndexText", "aria-rowindextext"),
    ("ariaRowSpan", "aria-rowspan"),
    ("ariaSelected", "aria-selected"),
    ("ariaSetSize", "aria-setsize"),
    ("ariaSort", "aria-sort"),
    ("ariaValueMax", "aria-valuemax"),
    ("ariaValueMin", "aria-valuemin"),
    ("ariaValueNow", "aria-valuenow"),
    ("ariaValueText", "aria-valuetext"),
);

fn define_attr(ctx: &Context, holder: &JsObject, attr: &AttrDef) {
    define_attr_flags(ctx, holder, attr, true);
}

// Ordinary generated attributes share their three immutable strings
// across interfaces and realms. Functions and descriptors are always
// created in the receiving realm, outside the thread-local cache borrow.
struct AccessorNames {
    key: JsString,
    get: JsString,
    set: Option<JsString>,
}

fn define_attr_flags(ctx: &Context, holder: &JsObject, attr: &AttrDef, configurable: bool) {
    define_attr_getter(
        ctx,
        holder,
        attr,
        configurable,
        NativeFunction::from_fn_ptr(attr.getter),
    );
}

fn define_attr_pair(
    ctx: &Context,
    holder: &JsObject,
    attr: &AttrDef,
    configurable: bool,
    getter_fn: NativeFunction,
    setter_fn: Option<NativeFunction>,
) {
    let (key, get, set) = ATTR_NAMES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let names = cache.entry(attr.name).or_insert_with(|| AccessorNames {
            key: JsString::from(attr.name),
            get: JsString::from(format!("get {}", attr.name)),
            set: None,
        });
        let set = setter_fn.map(|setter| {
            let name = names
                .set
                .get_or_insert_with(|| JsString::from(format!("set {}", attr.name)));
            (setter, name.clone())
        });
        (names.key.clone(), names.get.clone(), set)
    });
    let getter = function_js(ctx, getter_fn, get, 0, false);
    let setter = set.map_or_else(JsValue::undefined, |(setter, name)| {
        function_js(ctx, setter, name, 1, false).into()
    });
    holder.insert_property(
        key,
        PropertyDescriptor::builder()
            .get(getter)
            .set(setter)
            .enumerable(true)
            .configurable(configurable)
            .build(),
    );
}

fn define_attr_getter(
    ctx: &Context,
    holder: &JsObject,
    attr: &AttrDef,
    configurable: bool,
    native: NativeFunction,
) {
    define_attr_pair(
        ctx,
        holder,
        attr,
        configurable,
        native,
        attr.setter.map(NativeFunction::from_fn_ptr),
    );
}

fn define_op(ctx: &Context, holder: &JsObject, op: &OpDef) {
    let native = if op.name == "getAttribute" {
        dom_read(op.func, true)
    } else if op.name == "reportError" {
        let func = op.func;
        NativeFunction::from_copy_closure(move |this, args, ctx| {
            if !this.is_null_or_undefined()
                && !is_window(this, ctx)
                && let Ok(WindowRef::Remote(id)) = window_from_js(this, ctx)
            {
                require_args(args, 1, "Window.reportError")?;
                return peer::report_error(ctx, id, &args[0]);
            }
            func(this, args, ctx)
        })
    } else if op.name == "matchMedia" {
        // The embedded media parser cannot represent reduced-motion defaults.
        // Device emulation may still override this configurable result.
        let func = op.func;
        NativeFunction::from_copy_closure(move |this, args, ctx| {
            let value = func(this, args, ctx)?;
            if let Some(query) = arg(args, 0).as_string() {
                let normalized = query
                    .to_std_string_lossy()
                    .split_ascii_whitespace()
                    .collect::<String>();
                if normalized.eq_ignore_ascii_case("(prefers-reduced-motion:no-preference)")
                    && let Some(result) = value.as_object()
                {
                    result.define_property_or_throw(
                        js_string!("matches"),
                        PropertyDescriptor::builder()
                            .value(true)
                            .writable(false)
                            .enumerable(false)
                            .configurable(true)
                            .build(),
                        ctx,
                    )?;
                }
            }
            Ok(value)
        })
    } else {
        NativeFunction::from_fn_ptr(op.func)
    };
    install_op(ctx, holder, op, native);
}

fn install_op(ctx: &Context, holder: &JsObject, op: &OpDef, native: NativeFunction) {
    let name = intern_str(op.name);
    let f = FunctionObjectBuilder::new(ctx.realm(), native)
        .name(name.clone())
        .length(op.length)
        .constructor(false)
        .build();
    if op.name == "print" {
        runtime(ctx).print_function.replace(Some(f.clone().into()));
    }
    holder.insert_property(name, method_descriptor(f.into()));
}

fn iterator_of(value: &JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let obj = value
        .as_object()
        .ok_or_else(|| type_error("The value is not iterable."))?;
    let method = obj
        .get(JsSymbol::iterator(), ctx)?
        .as_callable()
        .ok_or_else(|| type_error("The value is not iterable."))?;
    method.call(value, &[], ctx)
}

fn pairs_of(
    pairs: NativeFunctionPointer,
    this: &JsValue,
    ctx: &mut Context,
) -> JsResult<Vec<JsValue>> {
    let array = pairs(this, &[], ctx)?;
    let array = array
        .as_object()
        .and_then(|o| JsArray::from_object(o).ok())
        .ok_or_else(|| type_error("The entries are not an array."))?;
    let length = array.length(ctx)?;
    let mut out = Vec::with_capacity(length as usize);
    for i in 0..length {
        out.push(array.at(i as i64, ctx)?);
    }
    Ok(out)
}

/// Pair iterables are live. Each advancement reads the current collection,
/// including edits made by the previous forEach callback.
fn define_pair_iteration(
    ctx: &mut Context,
    proto: &JsObject,
    pairs: NativeFunctionPointer,
    name: &'static str,
) -> JsResult<()> {
    let snapshot = function(ctx, NativeFunction::from_fn_ptr(pairs), "pairs", 0, false);
    extension_call(
        ctx,
        include_str!("extensions/pairs.js"),
        &[
            proto.clone().into(),
            JsString::from(name).into(),
            snapshot.into(),
        ],
    )?;
    Ok(())
}

/// Installs the read-only half of `setlike<V>`: `size`, `has`, `entries`,
/// `keys`, `values`, `forEach` and `@`, over the values that
/// `values_of` returns. `add`, `delete` and `clear` are ordinary operations
/// the interface declares itself.
fn define_set_iteration(ctx: &mut Context, proto: &JsObject, values_of: NativeFunctionPointer) {
    let size = NativeFunction::from_copy_closure(move |this, _args, ctx| {
        Ok(JsValue::from(pairs_of(values_of, this, ctx)?.len() as u32))
    });
    let has = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let wanted = arg(args, 0);
        let found = pairs_of(values_of, this, ctx)?
            .iter()
            .any(|v| JsValue::same_value_zero(v, wanted));
        Ok(JsValue::from(found))
    });
    let entries = NativeFunction::from_copy_closure(move |this, _args, ctx| {
        let mut items = Vec::new();
        for value in pairs_of(values_of, this, ctx)? {
            let pair: JsValue = JsArray::from_iter([value.clone(), value], ctx).into();
            items.push(pair);
        }
        let array: JsValue = JsArray::from_iter(items, ctx).into();
        iterator_of(&array, ctx)
    });
    let values = NativeFunction::from_copy_closure(move |this, _args, ctx| {
        let items = pairs_of(values_of, this, ctx)?;
        let array: JsValue = JsArray::from_iter(items, ctx).into();
        iterator_of(&array, ctx)
    });
    let for_each = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let callback = arg(args, 0)
            .as_callable()
            .ok_or_else(|| type_error("The callback provided as parameter is not a function."))?;
        let this_arg = arg(args, 1).clone();
        for value in pairs_of(values_of, this, ctx)? {
            callback.call(&this_arg, &[value.clone(), value, this.clone()], ctx)?;
        }
        Ok(JsValue::undefined())
    });

    let size = function(ctx, size, "get size", 0, false);
    proto.insert_property(
        js_string!("size"),
        PropertyDescriptor::builder()
            .get(size)
            .set(JsValue::undefined())
            .enumerable(true)
            .configurable(true)
            .build(),
    );
    let has = function(ctx, has, "has", 1, false);
    proto.insert_property(js_string!("has"), method_descriptor(has));
    let entries = function(ctx, entries, "entries", 0, false);
    proto.insert_property(js_string!("entries"), method_descriptor(entries));
    let values = function(ctx, values, "values", 0, false);
    proto.insert_property(js_string!("keys"), method_descriptor(values.clone()));
    proto.insert_property(js_string!("values"), method_descriptor(values.clone()));
    proto.insert_property(JsSymbol::iterator(), hidden_descriptor(values));
    let for_each = function(ctx, for_each, "forEach", 1, false);
    proto.insert_property(js_string!("forEach"), method_descriptor(for_each));
}

/// Gives a value iterable the Array.prototype iteration methods, which
/// work on any object with a length and indexed properties.
fn define_value_iteration(ctx: &mut Context, proto: &JsObject) -> JsResult<()> {
    let array_proto = ctx.intrinsics().constructors().array().prototype();
    for name in ["entries", "keys", "values", "forEach"] {
        let f = array_proto.get(JsString::from(name), ctx)?;
        if let Some(f) = f.as_object() {
            proto.insert_property(JsString::from(name), method_descriptor(f));
        }
    }
    let values = array_proto.get(js_string!("values"), ctx)?;
    proto.insert_property(JsSymbol::iterator(), hidden_descriptor(values));
    Ok(())
}

// The generated overload dispatcher only checks arity. Both ImageData
// constructors take two arguments, so dispatch by the typed array brand.
fn encode_into(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    this_object(this, I::TextEncoder, ctx)?;
    require_args(args, 2, "TextEncoder.encodeInto")?;
    let source = string_from_js(arg(args, 0), ctx)?;
    let array = arg(args, 1)
        .as_object()
        .ok_or_else(|| type_error("Expected Uint8Array"))?;
    let dest = JsUint8Array::from_object(array)?;
    let offset = dest.byte_offset(ctx)?;
    let length = dest.byte_length(ctx)?;
    let mut written = 0usize;
    let mut read = 0usize;
    for c in source.chars() {
        if written + c.len_utf8() > length {
            break;
        }
        written += c.len_utf8();
        read += c.len_utf16();
    }
    let buffer = dest.buffer(ctx)?;
    if let Some(bytes) = buffer
        .as_object()
        .and_then(|v| JsArrayBuffer::from_object(v).ok())
    {
        if written > 0 {
            let mut view = bytes
                .data_mut()
                .ok_or_else(|| type_error("Detached buffer"))?;
            let target = view
                .get_mut(offset..offset + written)
                .ok_or_else(|| type_error("View exceeds buffer"))?;
            target.copy_from_slice(&source.as_bytes()[..written]);
        }
    } else {
        let object = buffer
            .as_object()
            .ok_or_else(|| type_error("Expected a buffer"))?;
        let shared = boa_engine::object::builtins::JsSharedArrayBuffer::from_object(object)?;
        shared
            .write_range(offset, &source.as_bytes()[..written])
            .ok_or_else(|| type_error("View exceeds buffer"))?;
    }
    let summary = JsObject::with_object_proto(ctx.intrinsics());
    summary.create_data_property(js_string!("read"), read as f64, ctx)?;
    summary.create_data_property(js_string!("written"), written as f64, ctx)?;
    Ok(summary.into())
}

/// Web IDL [EnforceRange] long truncates fractions before the range check.
pub fn pixel_coordinate(v: &JsValue, ctx: &mut Context) -> JsResult<i32> {
    let n = v.to_number(ctx)?.trunc();
    if !(i32::MIN as f64..=i32::MAX as f64).contains(&n) {
        return Err(type_error(
            "Pixel coordinate is outside the signed 32-bit range",
        ));
    }
    Ok(n as i32)
}

fn image_data_ctor(new_target: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::{Web, generated as web};
    require_new(new_target, "ImageData")?;
    require_args(args, 2, "ImageData")?;
    let first = arg(args, 0);
    let array = first
        .as_object()
        .is_some_and(|obj| JsTypedArray::from_object(obj).is_ok());
    let id = if array {
        let array = first.as_object().ok_or_else(illegal_invocation)?;
        let is_half =
            boa_engine::object::builtins::JsFloat16Array::from_object(array.clone()).is_ok();
        if !is_half
            && boa_engine::object::builtins::JsUint8ClampedArray::from_object(array).is_err()
        {
            return Err(type_error("Unsupported ImageData array type"));
        }
        let w = arg(args, 1).to_u32(ctx)?;
        let h = if arg(args, 2).is_undefined() {
            None
        } else {
            Some(arg(args, 2).to_u32(ctx)?)
        };
        let opts = web::ImageDataSettings::from_js(arg(args, 3), ctx)?;
        if is_half != (opts.pixel_format == web::ImageDataPixelFormat::RgbaFloat16) {
            return Err(exception_to_js(
                Exception::invalid_state("ImageData array and pixel format do not match"),
                ctx,
            ));
        }
        let data = buffer_from_js(first, ctx).map_err(|_| {
            exception_to_js(Exception::invalid_state("Detached ImageData array"), ctx)
        })?;
        with_cx(ctx, |cx| {
            <Web as web::ImageDataImpl>::constructor_overload2(cx, data, w, h, opts)
        })
    } else {
        let w = first.to_u32(ctx)?;
        let h = arg(args, 1).to_u32(ctx)?;
        let opts = web::ImageDataSettings::from_js(arg(args, 2), ctx)?;
        with_cx(ctx, |cx| {
            <Web as web::ImageDataImpl>::constructor(cx, w, h, opts)
        })
    }
    .map_err(|e| exception_to_js(e, ctx))?;
    let value = wrap_constructed_object(id, new_target, I::ImageData, ctx)?;
    if array {
        cache(&value, "data", first, ctx);
    }
    Ok(value)
}

fn image_data_getter(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::{Web, generated as web};
    if let Some(cached) = cached(this, "data", ctx) {
        return Ok(cached);
    }
    let id = this_object(this, I::ImageData, ctx)?;
    let data = with_cx(ctx, |cx| <Web as web::ImageDataImpl>::data(cx, id))
        .map_err(|e| exception_to_js(e, ctx))?;
    let format = with_cx(ctx, |cx| catpaw_web::canvas::image_format(cx, id))
        .map_err(|e| exception_to_js(e, ctx))?;
    let buffer = JsArrayBuffer::from_byte_block(AlignedVec::from_iter(0, data.0), ctx)?;
    let value: JsValue = if format == web::ImageDataPixelFormat::RgbaFloat16 {
        boa_engine::object::builtins::JsFloat16Array::from_array_buffer(buffer, ctx)?.into()
    } else {
        boa_engine::object::builtins::JsUint8ClampedArray::from_array_buffer(buffer, ctx)?.into()
    };
    cache(this, "data", &value, ctx);
    Ok(value)
}

/// Accept an ordinary normalized RGBA record while retaining string
/// conversion for typed color values and unrelated objects.
pub fn canvas_style_text(v: &JsValue, ctx: &mut Context) -> JsResult<String> {
    if let Some(obj) = v.as_object()
        && obj.is_ordinary()
        && obj.has_own_property(js_string!("r"), ctx)?
        && obj.has_own_property(js_string!("g"), ctx)?
        && obj.has_own_property(js_string!("b"), ctx)?
    {
        let mut channels = [1.0_f64; 4];
        for (i, name) in ["r", "g", "b", "a"].into_iter().enumerate() {
            let component = obj.get(JsString::from(name), ctx)?;
            if i == 3 && component.is_undefined() {
                continue;
            }
            let value = component.to_number(ctx)?;
            if !value.is_finite() {
                return Err(type_error("A finite canvas color channel is required"));
            }
            channels[i] = value.clamp(0., 1.);
        }
        let [r, g, b, a] = channels;
        return Ok(format!(
            "rgba({}%, {}%, {}%, {a})",
            100. * r,
            100. * g,
            100. * b,
        ));
    }
    string_from_js(v, ctx)
}

fn install_interface(ctx: &mut Context, rt: &Runtime, def: &'static InterfaceDef) -> JsResult<()> {
    let global = ctx.global_object();
    let proto = JsObject::with_object_proto(ctx.intrinsics());
    if let Some(parent) = def.parent
        && let Some(parent_proto) = rt.proto(parent)
    {
        proto.set_prototype(Some(parent_proto));
    }

    // A global interface exposes its members on the global object itself.
    let member_holder = if def.global { &global } else { &proto };
    if matches!(
        def.id,
        I::Window | I::Document | I::HTMLElement | I::SVGElement
    ) {
        for attr in MOTION_HANDLERS {
            define_attr(ctx, member_holder, attr);
        }
    }
    if def.id == I::Element {
        for attr in ARIA_STRINGS {
            define_attr(ctx, member_holder, attr);
        }
        for (prop, attr) in [
            ("ariaActiveDescendantElement", "aria-activedescendant"),
            ("ariaControlsElements", "aria-controls"),
            ("ariaDescribedByElements", "aria-describedby"),
            ("ariaDetailsElements", "aria-details"),
            ("ariaErrorMessageElements", "aria-errormessage"),
            ("ariaFlowToElements", "aria-flowto"),
            ("ariaLabelledByElements", "aria-labelledby"),
            ("ariaOwnsElements", "aria-owns"),
        ] {
            reflect_elements(
                ctx,
                member_holder,
                I::Element,
                prop,
                attr,
                prop.ends_with("Elements"),
            );
        }
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "currentCSSZoom",
                setter: None,
                getter: |this, _, ctx| {
                    let node = node_from_js(this, I::Element, ctx)?;
                    Ok(JsValue::from(catpaw_web::element::current_css_zoom(
                        &runtime(ctx).page,
                        node,
                    )))
                },
            },
        );
    }
    if def.id == I::ShadowRoot {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "referenceTarget",
                getter: |this, _, ctx| {
                    let root = this_node(this, I::ShadowRoot, ctx)?;
                    Ok(reference_target(&runtime(ctx), root)
                        .map_or_else(JsValue::null, |s| JsString::from(s).into()))
                },
                setter: Some(|this, args, ctx| {
                    let root = this_node(this, I::ShadowRoot, ctx)?;
                    let value = arg(args, 0);
                    let id = if value.is_null_or_undefined() {
                        None
                    } else {
                        Some(string_from_js(value, ctx)?)
                    };
                    runtime(ctx).reference_targets.borrow_mut().insert(root, id);
                    Ok(JsValue::undefined())
                }),
            },
        );
    }
    if def.id == I::HTMLTemplateElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "shadowRootReferenceTarget",
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLTemplateElement, ctx)?;
                    let v = with_cx(ctx, |cx| {
                        catpaw_web::reflect::get_nullable_string(
                            cx,
                            node,
                            "shadowrootreferencetarget",
                        )
                    });
                    ret(v, ctx)
                },
                setter: Some(|this, args, ctx| {
                    let node = this_node(this, I::HTMLTemplateElement, ctx)?;
                    let value = arg(args, 0);
                    let id = if value.is_null_or_undefined() {
                        None
                    } else {
                        Some(string_from_js(value, ctx)?)
                    };
                    let r = with_cx(ctx, |cx| {
                        catpaw_web::reflect::set_nullable_string(
                            cx,
                            node,
                            "shadowrootreferencetarget",
                            id,
                        )
                    });
                    ret(r, ctx)
                }),
            },
        );
    }
    if def.id == I::HTMLButtonElement {
        reflect_elements(
            ctx,
            member_holder,
            def.id,
            "interestForElement",
            "interestfor",
            false,
        );
    }
    if matches!(
        def.id,
        I::HTMLLegendElement | I::HTMLObjectElement | I::HTMLOutputElement
    ) {
        let iface = def.id;
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            let rt = runtime(ctx);
            let dom = rt.page.dom.borrow();
            let control = if iface == I::HTMLLegendElement {
                dom.parent(node)
                    .filter(|&n| dom.is_html_element(n, "fieldset"))
            } else {
                Some(node)
            };
            let form = control.and_then(|el| {
                if dom.attr(el, "form").is_some() {
                    related_element(&rt, el, "form")
                } else {
                    dom.ancestors(el).find(|&n| dom.is_html_element(n, "form"))
                }
            });
            drop(dom);
            Ok(form.map_or_else(JsValue::null, |id| rt.wrap_node(id, ctx)))
        });
        member_holder.insert_property(
            js_string!("form"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get form", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::HTMLInputElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "list",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_node(this, I::HTMLInputElement, ctx)?;
                    let rt = runtime(ctx);
                    let ty = rt
                        .page
                        .dom
                        .borrow()
                        .attr(id, "type")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if matches!(
                        ty.as_str(),
                        "hidden"
                            | "password"
                            | "checkbox"
                            | "radio"
                            | "file"
                            | "submit"
                            | "image"
                            | "reset"
                            | "button"
                    ) {
                        return Ok(JsValue::null());
                    }
                    Ok(related_element(&rt, id, "list")
                        .map_or_else(JsValue::null, |id| rt.wrap_node(id, ctx)))
                },
            },
        );
    }
    for attr in def.attrs {
        if (attr.name == "form"
            && matches!(
                def.id,
                I::HTMLButtonElement
                    | I::HTMLSelectElement
                    | I::HTMLInputElement
                    | I::HTMLTextAreaElement
                    | I::HTMLFieldSetElement
            ))
            || (attr.name == "control" && def.id == I::HTMLLabelElement)
        {
            let key = if attr.name == "form" { "form" } else { "for" };
            let native = attr.getter;
            let get = NativeFunction::from_copy_closure(move |this, args, ctx| {
                let result = native(this, args, ctx)?;
                if !result.is_null() {
                    return Ok(result);
                }
                let node = this_node(this, I::Element, ctx)?;
                let rt = runtime(ctx);
                Ok(related_element(&rt, node, key).map_or(result, |id| rt.wrap_node(id, ctx)))
            });
            define_attr_getter(ctx, member_holder, attr, true, get);
            continue;
        }
        if def.id == I::ResizeObserverEntry && attr.name.ends_with("BoxSize") {
            let name = attr.name;
            let get = attr.getter;
            let read = NativeFunction::from_copy_closure(move |this, args, ctx| {
                if let Some(array) = cached(this, name, ctx) {
                    return Ok(array);
                }
                let value = get(this, args, ctx)?;
                if let Some(array) = value.as_object() {
                    array.set_integrity_level(boa_engine::object::IntegrityLevel::Frozen, ctx)?;
                }
                cache(this, name, &value, ctx);
                Ok(value)
            });
            member_holder.insert_property(
                JsString::from(name),
                PropertyDescriptor::builder()
                    .get(function(ctx, read, &format!("get {name}"), 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
            continue;
        }
        if matches!(
            (def.id, attr.name),
            (I::Event, "target" | "currentTarget" | "type") | (I::CustomEvent, "detail")
        ) {
            // Read from the current dispatch state.
            // Re-read on every access (retargeting and initCustomEvent).
            let iface = def.id;
            let name = attr.name;
            let original = attr.getter;
            let read = NativeFunction::from_copy_closure(move |this, args, ctx| {
                let Some(Native::Object(id, actual)) = this.with_object(direct_native).flatten()
                else {
                    return original(this, args, ctx);
                };
                if actual.is_a(iface)
                    && let Some(handle) = ctx.get_data::<RuntimeHandle>()
                {
                    let page = &handle.0.page;
                    if name == "type" {
                        if let Some(name) = page
                            .try_with::<catpaw_web::events::Event, _>(id, |event| {
                                JsString::from(event.type_.as_str())
                            })
                        {
                            return Ok(name.into());
                        }
                    } else if iface == I::Event {
                        if let Some(target) =
                            page.try_with::<catpaw_web::events::Event, _>(id, |event| {
                                if name == "target" {
                                    event.target
                                } else {
                                    event.current_target
                                }
                            })
                        {
                            if let Some(EventTargetRef::Node(node)) = target
                                && let Some(slot) = handle.0.nodes.borrow().get(node)
                            {
                                return Ok(slot.wrapper.clone().into());
                            }
                            return target.into_js(ctx);
                        }
                    } else if let Some(detail) = page
                        .try_with::<catpaw_web::events::Event, _>(id, |event| event.detail.clone())
                    {
                        if let Value::Number(number) = detail {
                            return Ok(number.into());
                        }
                        return detail.into_js(ctx);
                    }
                }
                original(this, args, ctx)
            });
            define_attr_getter(ctx, member_holder, attr, true, read);
            continue;
        }
        if def.id == I::Event && attr.name == "isTrusted" {
            // The unforgeable getter is shared by all instances in this
            // realm, and belongs to each wrapper rather than its prototype.
            let getter = function(
                ctx,
                NativeFunction::from_fn_ptr(attr.getter),
                "get isTrusted",
                0,
                false,
            );
            *rt.trusted_descriptor.borrow_mut() = Some(
                PropertyDescriptor::builder()
                    .get(getter)
                    .enumerable(true)
                    .configurable(false)
                    .build(),
            );
            continue;
        }
        if def.id == I::ImageData && attr.name == "data" {
            member_holder.insert_property(
                js_string!("data"),
                PropertyDescriptor::builder()
                    .get(function(
                        ctx,
                        NativeFunction::from_fn_ptr(image_data_getter),
                        "get data",
                        0,
                        false,
                    ))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
            continue;
        }
        if def.id == I::Node && attr.name == "textContent" {
            define_attr_pair(
                ctx,
                member_holder,
                attr,
                true,
                dom_read(attr.getter, false),
                attr.setter.map(fast_text_content_setter),
            );
            continue;
        }
        if def.id == I::Node && matches!(attr.name, "nextSibling" | "previousSibling") {
            let getter = if attr.name == "nextSibling" {
                sibling::<true>
            } else {
                sibling::<false>
            };
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                true,
                NativeFunction::from_fn_ptr(getter),
            );
            continue;
        }
        if matches!(
            (def.id, attr.name),
            (I::Node, "nodeName") | (I::Element, "tagName")
        ) {
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                true,
                fast_name_getter(def.id == I::Element, attr.getter),
            );
            continue;
        }
        if def.id == I::Node && attribute_node::getter(ctx, member_holder, attr) {
            continue;
        }
        if def.id == I::Node && matches!(attr.name, "parentNode" | "parentElement") {
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                true,
                fast_node_link_getter(I::Node, attr.name, attr.getter),
            );
            continue;
        }
        if def.id == I::Node && attr.name == "nodeType" {
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                true,
                fast_node_type_getter(attr.getter),
            );
            continue;
        }
        if def.id == I::Node && attr.name == "nodeValue" {
            define_attr_pair(
                ctx,
                member_holder,
                attr,
                true,
                fast_char_data_getter(true, attr.getter),
                attr.setter.map(|s| fast_char_data_setter(true, s)),
            );
            continue;
        }
        if def.id == I::CharacterData && attr.name == "data" {
            define_attr_pair(
                ctx,
                member_holder,
                attr,
                true,
                fast_char_data_getter(false, attr.getter),
                attr.setter.map(|s| fast_char_data_setter(false, s)),
            );
            continue;
        }
        if matches!(def.id, I::Element | I::Document | I::DocumentFragment)
            && matches!(
                attr.name,
                "firstElementChild"
                    | "lastElementChild"
                    | "nextElementSibling"
                    | "previousElementSibling"
            )
        {
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                true,
                fast_node_link_getter(def.id, attr.name, attr.getter),
            );
            continue;
        }
        if def.id == I::Element && attr.name == "className" {
            define_attr_pair(
                ctx,
                member_holder,
                attr,
                true,
                fast_class_name_getter(attr.getter),
                attr.setter.map(fast_class_name_setter),
            );
            continue;
        }
        if def.id == I::Window && attr.name == "document" {
            define_attr_getter(
                ctx,
                member_holder,
                attr,
                false,
                NativeFunction::from_fn_ptr(window_document),
            );
            continue;
        }
        let unforgeable =
            def.id == I::Window && matches!(attr.name, "window" | "top" | "location" | "document");
        define_attr_flags(ctx, member_holder, attr, !unforgeable);
        if def.id == I::Window && attr.name == "navigator" {
            define_attr(
                ctx,
                member_holder,
                &AttrDef {
                    name: "clientInformation",
                    getter: attr.getter,
                    setter: Some(|this, args, ctx| {
                        replace_property(this, "clientInformation", arg(args, 0), ctx)?;
                        Ok(JsValue::undefined())
                    }),
                },
            );
        }
        if matches!(def.id, I::NodeList | I::HTMLCollection)
            && attr.name == "length"
            && let Some(descriptor) = member_holder
                .borrow()
                .properties()
                .get(&js_string!("length").into())
            && let Some(getter) = descriptor.get().and_then(JsValue::as_object)
        {
            let _ = rt.list_lengths[usize::from(def.id == I::NodeList)]
                .set((member_holder.clone(), getter));
        }
    }
    for op in def.ops {
        if let Some(native) = fast_dom_operation(def.id, op) {
            install_op(ctx, member_holder, op, native);
        } else if !attribute_node::operation(ctx, member_holder, def.id, op) {
            define_op(ctx, member_holder, op);
        }
    }
    overlay_api::install(ctx, member_holder, def.id);
    if matches!(def.id, I::Request | I::Response | I::Blob) {
        let interface = def.id;
        let text = NativeFunction::from_copy_closure(move |this, _, ctx| {
            use catpaw_web::{
                Web,
                generated::{BlobImpl, BodyImpl},
            };
            let id = this_object(this, interface, ctx)?;
            let stream = if interface == I::Blob {
                let result = with_cx(ctx, |cx| <Web as BlobImpl>::stream(cx, id));
                ret(result, ctx)?
            } else {
                if body_used(id, ctx)? {
                    return Err(type_error("Body has already been used"));
                }
                let result = with_cx(ctx, |cx| <Web as BodyImpl>::body(cx, id));
                ret(result, ctx)?
            };
            stream_call("textStream", &[stream], ctx)
        });
        member_holder.insert_property(
            js_string!("textStream"),
            method_descriptor(function(ctx, text, "textStream", 0, false)),
        );
    }
    if def.id == I::HTMLElement {
        member_holder.insert_property(
            js_string!("attachInternals"),
            method_descriptor(function(
                ctx,
                NativeFunction::from_fn_ptr(internals_api::attach),
                "attachInternals",
                0,
                false,
            )),
        );
    }
    if def.id == I::HTMLObjectElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "contentDocument",
                setter: None,
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLObjectElement, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        <catpaw_web::Web as catpaw_web::generated::HTMLIFrameElementImpl>::content_document(cx,node)
                    });
                    ret(result, ctx)
                },
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "contentWindow",
                setter: None,
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLObjectElement, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        <catpaw_web::Web as catpaw_web::generated::HTMLIFrameElementImpl>::content_window(cx,node)
                    });
                    ret(result, ctx)
                },
            },
        );
    }
    if def.id == I::HTMLIFrameElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "referrerPolicy",
                getter: |this, _, ctx| {
                    let element = this_node(this, I::HTMLIFrameElement, ctx)?;
                    let value = runtime(ctx)
                        .page
                        .dom
                        .borrow()
                        .attr(element, "referrerpolicy")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    match value.as_str() {
                        "no-referrer"
                        | "no-referrer-when-downgrade"
                        | "origin"
                        | "origin-when-cross-origin"
                        | "same-origin"
                        | "strict-origin"
                        | "strict-origin-when-cross-origin"
                        | "unsafe-url" => Ok(JsString::from(value.as_str()).into()),
                        _ => Ok(js_string!("").into()),
                    }
                },
                setter: Some(|this, args, ctx| {
                    let element = this_node(this, I::HTMLIFrameElement, ctx)?;
                    let value = string_from_js(arg(args, 0), ctx)?;
                    with_ce_reactions(ctx, |ctx| {
                        let result = with_cx(ctx, |cx| {
                            catpaw_web::reflect::set_string(cx, element, "referrerpolicy", value)
                        });
                        ret(result, ctx)
                    })
                }),
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "loading",
                getter: |this, _, ctx| {
                    let element = this_node(this, I::HTMLIFrameElement, ctx)?;
                    let lazy = runtime(ctx)
                        .page
                        .dom
                        .borrow()
                        .attr(element, "loading")
                        .is_some_and(|v| v.eq_ignore_ascii_case("lazy"));
                    if lazy {
                        Ok(js_string!("lazy").into())
                    } else {
                        Ok(js_string!("eager").into())
                    }
                },
                setter: Some(|this, args, ctx| {
                    let element = this_node(this, I::HTMLIFrameElement, ctx)?;
                    let value = string_from_js(arg(args, 0), ctx)?;
                    with_ce_reactions(ctx, |ctx| {
                        let result = with_cx(ctx, |cx| {
                            catpaw_web::reflect::set_string(cx, element, "loading", value)
                        });
                        ret(result, ctx)
                    })
                }),
            },
        );
    }
    if matches!(
        def.id,
        I::HTMLIFrameElement | I::HTMLObjectElement | I::HTMLEmbedElement
    ) {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getSVGDocument",
                length: 0,
                func: |this, _, ctx| {
                    let element = this_node(this, I::Element, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        let doc=<catpaw_web::Web as catpaw_web::generated::HTMLIFrameElementImpl>::content_document(cx,element)?;
                        Ok(doc.filter(|&id| {
                            cx.dom()
                                .document_data_of(id)
                                .and_then(|d| d.content_type.as_deref())
                                == Some("image/svg+xml")
                        }))
                    });
                    ret(result, ctx)
                },
            },
        );
    }
    if def.id == I::HTMLTrackElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "track",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_node(this, I::HTMLTrackElement, ctx)?;
                    let track =
                        with_cx(ctx, |cx| catpaw_web::media_elements::element_track(cx, id));
                    track.into_js(ctx)
                },
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "kind",
                getter: |this, _, ctx| {
                    let id = this_node(this, I::HTMLTrackElement, ctx)?;
                    let kind = with_cx(ctx, |cx| catpaw_web::media_elements::track_kind(cx, id));
                    kind.into_js(ctx)
                },
                setter: Some(|this, args, ctx| {
                    let id = this_node(this, I::HTMLTrackElement, ctx)?;
                    let v = string_from_js(arg(args, 0), ctx)?;
                    with_ce_reactions(ctx, |ctx| {
                        let result =
                            with_cx(ctx, |cx| catpaw_web::reflect::set_string(cx, id, "kind", v));
                        ret(result, ctx)
                    })
                }),
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "readyState",
                setter: None,
                getter: |this, _, ctx| {
                    this_node(this, I::HTMLTrackElement, ctx)?;
                    track_call(ctx, "ready", std::slice::from_ref(this))
                },
            },
        );
    }
    if def.id == I::TextTrack {
        for key in ["cues", "activeCues"] {
            let getter = NativeFunction::from_copy_closure(move |this, _, ctx| {
                this_object(this, I::TextTrack, ctx)?;
                track_call(ctx, key, std::slice::from_ref(this))
            });
            member_holder.insert_property(
                JsString::from(key),
                PropertyDescriptor::builder()
                    .get(function(ctx, getter, key, 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
        for key in ["addCue", "removeCue"] {
            let method = NativeFunction::from_copy_closure(move |this, args, ctx| {
                this_object(this, I::TextTrack, ctx)?;
                require_args(args, 1, key)?;
                track_call(ctx, key, &[this.clone(), arg(args, 0).clone()])
            });
            member_holder.insert_property(
                JsString::from(key),
                method_descriptor(function(ctx, method, key, 1, false)),
            );
        }
    }
    if def.id == I::CanvasRenderingContext2D {
        for key in [
            "fontKerning",
            "fontStretch",
            "fontVariantCaps",
            "textRendering",
        ] {
            let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
                let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
                ret(
                    with_cx(ctx, |cx| catpaw_web::canvas::typography(cx, id, key, None)),
                    ctx,
                )
            });
            let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
                let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
                let value = string_from_js(arg(args, 0), ctx)?;
                let r = with_cx(ctx, |cx| {
                    catpaw_web::canvas::typography(cx, id, key, Some(&value))
                });
                ret(r.map(drop), ctx)
            });
            member_holder.insert_property(
                JsString::from(key),
                PropertyDescriptor::builder()
                    .get(function(ctx, get, &format!("get {key}"), 0, false))
                    .set(function(ctx, set, &format!("set {key}"), 1, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "beginLayer",
                length: 0,
                func: |this, args, ctx| {
                    let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
                    let filter = if let Some(options) =
                        dictionary_object(arg(args, 0), "BeginLayerOptions")?
                    {
                        let v = options.get(js_string!("filter"), ctx)?;
                        if v.is_undefined() {
                            String::new()
                        } else {
                            string_from_js(&v, ctx)?
                        }
                    } else {
                        String::new()
                    };
                    let result = with_cx(ctx, |cx| catpaw_web::canvas::begin_layer(cx, id, filter));
                    ret(result, ctx)
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "endLayer",
                length: 0,
                func: |this, _, ctx| {
                    let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
                    let result = with_cx(ctx, |cx| catpaw_web::canvas::end_layer(cx, id));
                    ret(result, ctx)
                },
            },
        );
    }
    if def.id == I::HTMLFieldSetElement {
        for key in ["elements", "form", "type"] {
            let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
                let id = this_node(this, I::HTMLFieldSetElement, ctx)?;
                let rt = runtime(ctx);
                match key {
                    "form" => Ok(catpaw_web::fieldset_form(&rt.page, id)
                        .or_else(|| related_element(&rt, id, "form"))
                        .map_or_else(JsValue::null, |owner| rt.wrap_node(owner, ctx))),
                    "type" => Ok(js_string!("fieldset").into()),
                    _ => {
                        if let Some(value) = cached(this, "elements", ctx) {
                            return Ok(value);
                        }
                        let list =
                            rt.wrap_object(catpaw_web::fieldset_elements(&rt.page, id), ctx)?;
                        cache(this, "elements", &list, ctx);
                        Ok(list)
                    }
                }
            });
            member_holder.insert_property(
                JsString::from(key),
                PropertyDescriptor::builder()
                    .get(function(ctx, get, &format!("get {key}"), 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
    }
    if def.id == I::Document {
        let all = NativeFunction::from_fn_ptr(document_all);
        member_holder.insert_property(
            js_string!("all"),
            PropertyDescriptor::builder()
                .get(function(ctx, all, "get all", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
        let make = NativeFunction::from_copy_closure(|this, args, ctx| {
            let document = this_node(this, I::Document, ctx)?;
            require_args(args, 1, "createCDATASection")?;
            let data = string_from_js(arg(args, 0), ctx)?;
            let result = with_cx(ctx, |cx| {
                catpaw_web::create_cdata_section(cx, document, data)
            });
            ret(result, ctx)
        });
        member_holder.insert_property(
            js_string!("createCDATASection"),
            method_descriptor(function(ctx, make, "createCDATASection", 1, false)),
        );
    }
    if def.id == I::Element {
        let get = NativeFunction::from_copy_closure(|this, _, ctx| {
            let node = this_node(this, I::Element, ctx)?;
            if let Some(list) = cached(this, "part", ctx) {
                return Ok(list);
            }
            let rt = runtime(ctx);
            let id = rt.page.alloc(catpaw_web::TokenListObject {
                element: node,
                attr: "part".to_string(),
            });
            let list = rt.wrap_object(id, ctx)?;
            cache(this, "part", &list, ctx);
            Ok(list)
        });
        let set = NativeFunction::from_copy_closure(|this, args, ctx| {
            this_node(this, I::Element, ctx)?;
            put_forwards(this, "part", "value", arg(args, 0), ctx)?;
            Ok(JsValue::undefined())
        });
        member_holder.insert_property(
            js_string!("part"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get part", 0, false))
                .set(function(ctx, set, "set part", 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if matches!(def.id, I::HTMLElement | I::Document) {
        let iface = def.id;
        let element = move |this: &JsValue, ctx: &mut Context| -> JsResult<Option<NodeId>> {
            let node = this_node(this, iface, ctx)?;
            if iface == I::HTMLElement {
                return Ok(Some(node));
            }
            let rt = runtime(ctx);
            let dom = rt.page.dom.borrow();
            Ok(dom
                .child_elements(node)
                .next()
                .filter(|&n| dom.is_html_element(n, "html")))
        };
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let Some(el) = element(this, ctx)? else {
                return Ok(js_string!("").into());
            };
            let rt = runtime(ctx);
            let dom = rt.page.dom.borrow();
            let attr = dom.attr(el, "dir").unwrap_or_default();
            let name = ["ltr", "rtl", "auto"]
                .into_iter()
                .find(|key| attr.eq_ignore_ascii_case(key))
                .unwrap_or("");
            Ok(JsString::from(name).into())
        });
        let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let value = string_from_js(arg(args, 0), ctx)?;
            let Some(el) = element(this, ctx)? else {
                return Ok(JsValue::undefined());
            };
            with_ce_reactions(ctx, |ctx| {
                let result = with_cx(ctx, |cx| {
                    catpaw_web::reflect::set_string(cx, el, "dir", value)
                });
                ret(result, ctx)
            })
        });
        member_holder.insert_property(
            js_string!("dir"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get dir", 0, false))
                .set(function(ctx, set, "set dir", 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if matches!(def.id, I::Element | I::Document) {
        let iface = def.id;
        let get = NativeFunction::from_copy_closure(move |this, args, ctx| {
            this_node(this, iface, ctx)?;
            let subtree = iface == I::Document
                || dictionary_object(arg(args, 0), "GetAnimationsOptions")?
                    .map(|o| o.get(js_string!("subtree"), ctx))
                    .transpose()?
                    .is_some_and(|v| v.to_boolean());
            let list = motion_api(ctx)?.get(js_string!("list"), ctx)?;
            list.as_callable()
                .ok_or_else(|| type_error("Invalid animation list"))?
                .call(&JsValue::undefined(), &[this.clone(), subtree.into()], ctx)
        });
        member_holder.insert_property(
            js_string!("getAnimations"),
            method_descriptor(function(ctx, get, "getAnimations", 0, false)),
        );
        for (key, name) in [
            ("start", "startViewTransition"),
            ("active", "activeViewTransition"),
        ] {
            let call = NativeFunction::from_copy_closure(move |this, args, ctx| {
                this_node(this, iface, ctx)?;
                view_api(ctx)?
                    .get(JsString::from(key), ctx)?
                    .as_callable()
                    .ok_or_else(|| type_error("Missing view transition operation"))?
                    .call(this, args, ctx)
            });
            let fun = function(ctx, call, name, 0, false);
            if key == "start" {
                member_holder.insert_property(JsString::from(name), method_descriptor(fun));
            } else {
                member_holder.insert_property(
                    JsString::from(name),
                    PropertyDescriptor::builder()
                        .get(fun)
                        .enumerable(true)
                        .configurable(true)
                        .build(),
                );
            }
        }
        if iface == I::Document {
            define_attr(
                ctx,
                member_holder,
                &AttrDef {
                    name: "timeline",
                    setter: None,
                    getter: |this, _, ctx| {
                        this_node(this, I::Document, ctx)?;
                        motion_api(ctx)?.get(js_string!("timeline"), ctx)
                    },
                },
            );
        }
    }
    if def.id == I::Element {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "animate",
                length: 1,
                func: |this, args, ctx| {
                    this_node(this, I::Element, ctx)?;
                    require_args(args, 1, "Element.animate")?;
                    motion_api(ctx)?
                        .get(js_string!("animate"), ctx)?
                        .as_callable()
                        .ok_or_else(|| type_error("Missing animation factory"))?
                        .call(this, args, ctx)
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "checkVisibility",
                length: 0,
                func: |this, args, ctx| {
                    let node = this_node(this, I::Element, ctx)?;
                    let mut opacity = false;
                    let mut visibility = false;
                    let mut auto = false;
                    if let Some(options) =
                        dictionary_object(arg(args, 0), "CheckVisibilityOptions")?
                    {
                        opacity = options.get(js_string!("checkOpacity"), ctx)?.to_boolean();
                        visibility = options
                            .get(js_string!("checkVisibilityCSS"), ctx)?
                            .to_boolean();
                        auto = options
                            .get(js_string!("contentVisibilityAuto"), ctx)?
                            .to_boolean();
                        opacity |= options
                            .get(js_string!("opacityProperty"), ctx)?
                            .to_boolean();
                        visibility |= options
                            .get(js_string!("visibilityProperty"), ctx)?
                            .to_boolean();
                    }
                    Ok(catpaw_web::visibility_with_auto(
                        &runtime(ctx).page,
                        node,
                        opacity,
                        visibility,
                        auto,
                    )
                    .into())
                },
            },
        );
    }
    if def.id == I::HTMLScriptElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "async",
                getter: |this, _, ctx| {
                    let el = this_node(this, I::HTMLScriptElement, ctx)?;
                    Ok(with_cx(ctx, |cx| catpaw_web::scripting::script_async(cx, el)).into())
                },
                setter: Some(|this, args, ctx| {
                    let el = this_node(this, I::HTMLScriptElement, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        catpaw_web::scripting::set_script_async(cx, el, arg(args, 0).to_boolean())
                    });
                    ret(result, ctx)
                }),
            },
        );
    }
    if def.id == I::KeyboardEvent {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "initKeyboardEvent",
                length: 1,
                func: |this, args, ctx| {
                    require_args(args, 1, "initKeyboardEvent")?;
                    let id = this_object(this, I::KeyboardEvent, ctx)?;
                    let name = string_from_js(&args[0], ctx)?;
                    let mut init =
                        catpaw_web::generated::MouseEventInit::from_js(&JsValue::undefined(), ctx)?;
                    init.bubbles = arg(args, 1).to_boolean();
                    init.cancelable = arg(args, 2).to_boolean();
                    if !arg(args, 3).is_null_or_undefined() {
                        init.view = Some(window_from_js(&args[3], ctx)?);
                    }
                    let key = if arg(args, 4).is_undefined() {
                        String::new()
                    } else {
                        string_from_js(&args[4], ctx)?
                    };
                    let location = arg(args, 5).to_u32(ctx)?;
                    let modifiers = if arg(args, 6).is_undefined() {
                        String::new()
                    } else {
                        string_from_js(&args[6], ctx)?
                    };
                    let repeat = arg(args, 7).to_boolean();
                    let result = with_cx(ctx, |cx| {
                        catpaw_web::initialize_ui(cx, id, name, init, false)?;
                        use catpaw_web::events::{Event, EventData};
                        cx.page.with::<Event, _>(id, |e| {
                            if e.dispatching {
                                return;
                            }
                            if let EventData::Ui(data) = &mut e.data {
                                data.key = Default::default();
                                data.key.key = key;
                                data.key.location = location;
                                data.key.repeat = repeat;
                                data.modifiers = Default::default();
                                for part in modifiers.split_ascii_whitespace() {
                                    match part {
                                        "Control" => data.modifiers.ctrl = true,
                                        "Alt" => data.modifiers.alt = true,
                                        "Shift" => data.modifiers.shift = true,
                                        "Meta" => data.modifiers.meta = true,
                                        "AltGraph" => data.modifiers.alt_graph = true,
                                        _ => {}
                                    }
                                }
                            }
                        })
                    });
                    ret(result, ctx)
                },
            },
        );
    }
    if def.id == I::UIEvent {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "initUIEvent",
                length: 1,
                func: |this, args, ctx| init_legacy_event(I::UIEvent, this, args, ctx),
            },
        );
    }
    if def.id == I::MouseEvent {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "initMouseEvent",
                length: 1,
                func: |this, args, ctx| init_legacy_event(I::MouseEvent, this, args, ctx),
            },
        );
    }
    if def.id == I::XMLHttpRequest && matches!(rt.realm.get(), Realm::Window) {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "responseXML",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::XMLHttpRequest, ctx)?;
                    let doc = with_cx(ctx, |cx| catpaw_web::response_document(cx, id));
                    ret(doc, ctx)
                },
            },
        );
    }
    if def.id == I::Window {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "status",
                getter: |_, _, ctx| {
                    let status = runtime(ctx)
                        .page
                        .document_state
                        .borrow()
                        .window_status
                        .clone();
                    Ok(JsString::from(status).into())
                },
                setter: Some(|_, args, ctx| {
                    let text = string_from_js(arg(args, 0), ctx)?;
                    runtime(ctx).page.document_state.borrow_mut().window_status = text;
                    Ok(JsValue::undefined())
                }),
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "length",
                setter: Some(|this, args, ctx| {
                    replace_property(this, "length", arg(args, 0), ctx)?;
                    Ok(JsValue::undefined())
                }),
                getter: |_, _, ctx| Ok((runtime(ctx).page.frames.child_count() as u32).into()),
            },
        );
    }
    if def.id == I::Crypto {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getRandomValues",
                length: 1,
                func: crate::crypto::get_random_values,
            },
        );
    }
    if def.id == I::HTMLSlotElement {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "assign",
                length: 0,
                func: |this, args, ctx| {
                    let slot = this_node(this, I::HTMLSlotElement, ctx)?;
                    let nodes = args
                        .iter()
                        .map(|v| node_from_js(v, I::Node, ctx))
                        .collect::<JsResult<Vec<_>>>()?;
                    let result =
                        with_cx(ctx, |cx| catpaw_web::element::assign_slot(cx, slot, &nodes));
                    ret(result, ctx)
                },
            },
        );
    }
    if def.id == I::HTMLTemplateElement {
        for (property, attr) in [
            ("shadowRootMode", "shadowrootmode"),
            ("shadowRootSlotAssignment", "shadowrootslotassignment"),
        ] {
            let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
                let node = this_node(this, I::HTMLTemplateElement, ctx)?;
                let raw = runtime(ctx)
                    .page
                    .dom
                    .borrow()
                    .attr(node, attr)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let value = if attr == "shadowrootmode" {
                    match raw.as_str() {
                        "open" => "open",
                        "closed" => "closed",
                        _ => "",
                    }
                } else if raw == "manual" {
                    "manual"
                } else {
                    "named"
                };
                Ok(JsString::from(value).into())
            });
            let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
                let node = this_node(this, I::HTMLTemplateElement, ctx)?;
                let value = string_from_js(arg(args, 0), ctx)?;
                with_ce_reactions(ctx, |ctx| {
                    let result = with_cx(ctx, |cx| {
                        catpaw_web::element::set_template_keyword(cx, node, attr, value)
                    });
                    ret(result, ctx)
                })
            });
            member_holder.insert_property(
                JsString::from(property),
                PropertyDescriptor::builder()
                    .get(function(ctx, get, property, 0, false))
                    .set(function(ctx, set, property, 1, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
    }
    if matches!(def.id, I::Element | I::ShadowRoot) {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getHTML",
                length: 0,
                func: |this, args, ctx| {
                    let node = this_node(this, I::Node, ctx)?;
                    let opts = dictionary_object(arg(args, 0), "GetHTMLOptions")?;
                    let serializable = dictionary_member(&opts, "serializableShadowRoots", ctx)?
                        .is_some_and(|v| v.to_boolean());
                    let roots = match dictionary_member(&opts, "shadowRoots", ctx)? {
                        Some(values) => sequence_from_js(&values, ctx, |item, ctx| {
                            node_from_js(item, I::ShadowRoot, ctx)
                        })?,
                        None => vec![],
                    };
                    let r = with_cx(ctx, |cx| {
                        catpaw_web::element::get_html(cx, node, serializable, &roots)
                    });
                    ret(r, ctx)
                },
            },
        );
        sanitizer::install(ctx, member_holder, def.id, &["setHTML", "setHTMLUnsafe"]);
    }
    if matches!(def.id, I::Element | I::ShadowRoot | I::CharacterData) {
        install_positional(ctx, member_holder, def.id);
    }
    if def.id == I::Navigator {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "userActivation",
                getter: |this, _, ctx| {
                    this_object(this, I::Navigator, ctx)?;
                    window_events(ctx)?.get(js_string!("active"), ctx)
                },
                setter: None,
            },
        );
    }
    if def.name.starts_with("SVG") {
        svg_values::install(ctx, member_holder, def.id);
    }
    if def.id == I::SVGGraphicsElement {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getBBox",
                length: 0,
                func: |this, args, ctx| {
                    let node = this_node(this, I::SVGGraphicsElement, ctx)?;
                    let opts = dictionary_object(arg(args, 0), "SVGBoundingBoxOptions")?;
                    let stroke =
                        dictionary_member(&opts, "stroke", ctx)?.is_some_and(|v| v.to_boolean());
                    let rt = runtime(ctx);
                    let rect = catpaw_web::svg_bounds(&rt.page, node, stroke);
                    rt.wrap_object(rect, ctx)
                },
            },
        );
    }
    if def.id == I::Document {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "caretPositionFromPoint",
                length: 2,
                func: |this, args, ctx| {
                    caret_api(ctx)?
                        .get(js_string!("position"), ctx)?
                        .as_callable()
                        .ok_or_else(illegal_invocation)?
                        .call(this, args, ctx)
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "caretRangeFromPoint",
                length: 2,
                func: |this, args, ctx| {
                    caret_api(ctx)?
                        .get(js_string!("range"), ctx)?
                        .as_callable()
                        .ok_or_else(illegal_invocation)?
                        .call(this, args, ctx)
                },
            },
        );
    }
    if def.id == I::ShadowRoot {
        for name in ["elementFromPoint", "elementsFromPoint"] {
            let get = NativeFunction::from_copy_closure(move |this, args, ctx| {
                require_args(args, 2, name)?;
                let root = this_node(this, I::ShadowRoot, ctx)?;
                let x = arg(args, 0).to_number(ctx)?;
                let y = arg(args, 1).to_number(ctx)?;
                if !x.is_finite() || !y.is_finite() {
                    return Err(type_error("Expected finite coordinates"));
                }
                let hits = catpaw_web::scope_hits(&runtime(ctx).page, root, x as f32, y as f32);
                if name == "elementFromPoint" {
                    ret(Ok(hits.into_iter().next()), ctx)
                } else {
                    ret(Ok(hits), ctx)
                }
            });
            member_holder.insert_property(
                JsString::from(name),
                hidden_descriptor(function(ctx, get, name, 2, false)),
            );
        }
    }
    if def.id == I::HTMLElement {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "translate",
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLElement, ctx)?;
                    let rt = runtime(ctx);
                    let dom = rt.page.dom.borrow();
                    let mut at = Some(node);
                    while let Some(n) = at {
                        if let Some(el) = dom.element(n)
                            && el.is_html()
                            && let Some(value) = el.attr("translate")
                        {
                            if value.eq_ignore_ascii_case("no") {
                                return Ok(false.into());
                            }
                            if value.is_empty() || value.eq_ignore_ascii_case("yes") {
                                return Ok(true.into());
                            }
                        }
                        at = dom.parent_element(n);
                    }
                    Ok(true.into())
                },
                setter: Some(|this, args, ctx| {
                    let node = this_node(this, I::HTMLElement, ctx)?;
                    let attr = if arg(args, 0).to_boolean() {
                        "yes"
                    } else {
                        "no"
                    };
                    with_ce_reactions(ctx, |ctx| {
                        let result = with_cx(ctx, |cx| {
                            catpaw_web::reflect::set_string(cx, node, "translate", attr.into())
                        });
                        ret(result, ctx)
                    })
                }),
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "htmlCustomElementRegistry",
                getter: |this, _, ctx| {
                    let id = this_node(this, I::HTMLElement, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        catpaw_web::reflect::get_string(cx, id, "customelementregistry")
                    });
                    ret(result, ctx)
                },
                setter: Some(|this, args, ctx| {
                    let id = this_node(this, I::HTMLElement, ctx)?;
                    let value = string_from_js(arg(args, 0), ctx)?;
                    with_ce_reactions(ctx, |ctx| {
                        let result = with_cx(ctx, |cx| {
                            catpaw_web::reflect::set_string(cx, id, "customelementregistry", value)
                        });
                        ret(result, ctx)
                    })
                }),
            },
        );
    }
    if matches!(def.id, I::Document | I::Element | I::ShadowRoot) {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "customElementRegistry",
                setter: None,
                getter: |this, _, ctx| {
                    let node = this_node(this, I::Node, ctx)?;
                    let r = with_cx(ctx, |cx| {
                        catpaw_web::custom_elements::registry_for_node(cx, node)
                    });
                    if matches!(r, Ok(None))
                        && let Some(window) = with_cx(ctx, |cx| {
                            catpaw_web::custom_elements::registry_window(cx, node)
                        })
                    {
                        let remote = window
                            .into_js(ctx)?
                            .as_object()
                            .ok_or_else(illegal_invocation)?;
                        return remote.get(js_string!("customElements"), ctx);
                    }
                    ret(r, ctx)
                },
            },
        );
    }
    if def.id == I::CustomElementRegistry {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "initialize",
                length: 1,
                func: |this, args, ctx| {
                    with_ce_reactions(ctx, |ctx| {
                        let id = this_object(this, I::CustomElementRegistry, ctx)?;
                        require_args(args, 1, "CustomElementRegistry.initialize")?;
                        let node = node_from_js(arg(args, 0), I::Node, ctx)?;
                        let r = with_cx(ctx, |cx| {
                            catpaw_web::custom_elements::initialize(cx, id, node)
                        });
                        ret(r, ctx)
                    })
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getName",
                length: 1,
                func: |this, args, ctx| {
                    let id = this_object(this, I::CustomElementRegistry, ctx)?;
                    require_args(args, 1, "CustomElementRegistry.getName")?;
                    let callback = callback_from_js(arg(args, 0), CallbackKind::Function, ctx)?;
                    let name = with_cx(ctx, |cx| {
                        catpaw_web::custom_elements::get_name(cx, id, &callback)
                    });
                    name.into_js(ctx)
                },
            },
        );
    }

    if def.id == I::IntersectionObserver {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "delay",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::IntersectionObserver, ctx)?;
                    let r = with_cx(ctx, |cx| catpaw_web::intersection_observer::delay(cx, id));
                    ret(r, ctx)
                },
            },
        );
    }

    if def.id == I::IntersectionObserver {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "trackVisibility",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::IntersectionObserver, ctx)?;
                    let r = with_cx(ctx, |cx| {
                        catpaw_web::intersection_observer::track_visibility(cx, id)
                    });
                    ret(r, ctx)
                },
            },
        );
    }

    if def.id == I::IntersectionObserverEntry {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "isVisible",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::IntersectionObserverEntry, ctx)?;
                    let r = with_cx(ctx, |cx| {
                        catpaw_web::intersection_observer::is_visible(cx, id)
                    });
                    ret(r, ctx)
                },
            },
        );
    }
    if def.id == I::Window {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "originAgentCluster",
                setter: None,
                getter: |this, _, ctx| {
                    this_window(this, ctx)?;
                    Ok(runtime(ctx).page.frames.origin_keyed().into())
                },
            },
        );
    }
    if matches!(def.id, I::Window | I::CatPawRemoteWindow) {
        let remote = def.id == I::CatPawRemoteWindow;
        let receiver = move |this: &JsValue, ctx: &mut Context| -> JsResult<WindowRef> {
            if remote {
                this_object(this, I::CatPawRemoteWindow, ctx).map(WindowRef::Remote)
            } else {
                this_window(this, ctx)?;
                Ok(WindowRef::Local)
            }
        };
        let read = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let window = receiver(this, ctx)?;
            ret(
                with_cx(ctx, |cx| catpaw_web::frames::context_name(cx, window, None)),
                ctx,
            )
        });
        let write = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let window = receiver(this, ctx)?;
            let value = string_from_js(arg(args, 0), ctx)?;
            ret(
                with_cx(ctx, |cx| {
                    catpaw_web::frames::context_name(cx, window, Some(value))
                })
                .map(drop),
                ctx,
            )
        });
        member_holder.insert_property(
            js_string!("name"),
            PropertyDescriptor::builder()
                .get(function(ctx, read, "get name", 0, false))
                .set(function(ctx, write, "set name", 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::Window {
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "print",
                length: 0,
                func: |this, _, ctx| {
                    if !this.is_null_or_undefined() && !is_window(this, ctx) {
                        return Err(illegal_invocation());
                    }
                    with_cx(ctx, catpaw_web::scripting::request_print);
                    Ok(JsValue::undefined())
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "stop",
                length: 0,
                func: |this, _, ctx| {
                    if !this.is_null_or_undefined() && !is_window(this, ctx) {
                        return Err(illegal_invocation());
                    }
                    with_cx(ctx, catpaw_web::net::stop);
                    Ok(JsValue::undefined())
                },
            },
        );
    }
    if def.id == I::DataTransfer {
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "items",
                setter: None,
                getter: |this, _, ctx| {
                    this_object(this, I::DataTransfer, ctx)?;
                    let list = transfer_class(ctx, "[[transferItems]]")?;
                    list.as_callable().ok_or_else(illegal_invocation)?.call(
                        &JsValue::undefined(),
                        std::slice::from_ref(this),
                        ctx,
                    )
                },
            },
        );
    }
    if def.id == I::CatPawRemoteWindow {
        install_frame_properties(ctx, member_holder);
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "opener",
                getter: |this, _, ctx| {
                    let id = this_object(this, I::CatPawRemoteWindow, ctx)?;
                    ret(
                        with_cx(ctx, |cx| catpaw_web::frames::remote_opener(cx, id)),
                        ctx,
                    )
                },
                setter: None,
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "location",
                setter: Some(|this, args, ctx| {
                    put_forwards(this, "location", "href", arg(args, 0), ctx)?;
                    Ok(JsValue::undefined())
                }),
                getter: |this, _, ctx| {
                    let id = this_object(this, I::CatPawRemoteWindow, ctx)?;
                    ret(
                        with_cx(ctx, |cx| catpaw_web::frames::window_location(cx, id)),
                        ctx,
                    )
                },
            },
        );
        define_op(
            ctx,
            member_holder,
            &OpDef {
                name: "getSelection",
                length: 0,
                func: |this, _, ctx| {
                    let id = this_object(this, I::CatPawRemoteWindow, ctx)?;
                    let result = with_cx(ctx, |cx| {
                        match catpaw_web::frames::window_document(cx,id)? {
                        Some(doc)=><catpaw_web::Web as catpaw_web::generated::DocumentImpl>::get_selection(cx,doc),
                        None=>Ok(None),
                    }
                    });
                    ret(result, ctx)
                },
            },
        );
        define_attr(
            ctx,
            member_holder,
            &AttrDef {
                name: "document",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::CatPawRemoteWindow, ctx)?;
                    let result = with_cx(ctx, |cx| catpaw_web::frames::checked_document(cx, id));
                    ret(result, ctx)
                },
            },
        );
    }
    if matches!(def.id, I::Document | I::Element | I::DocumentFragment) {
        let function = NativeFunction::from_copy_closure(move |this, args, ctx| {
            with_ce_reactions(ctx, |ctx| {
                let parent = this_node(this, def.id, ctx)?;
                require_args(args, 2, "moveBefore")?;
                let node = node_from_js(&args[0], I::Node, ctx)?;
                let child = if args[1].is_null_or_undefined() {
                    None
                } else {
                    Some(node_from_js(&args[1], I::Node, ctx)?)
                };
                let result = with_cx(ctx, |cx| catpaw_web::move_before(cx, parent, node, child));
                ret(result, ctx)
            })
        });
        member_holder.insert_property(
            js_string!("moveBefore"),
            PropertyDescriptor::builder()
                .value(self::function(ctx, function, "moveBefore", 2, false))
                .writable(true)
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }

    let constructor = function(
        ctx,
        NativeFunction::from_fn_ptr(if def.id == I::ImageData {
            image_data_ctor
        } else if def.id == I::DOMRectReadOnly {
            |target, args, ctx| {
                require_new(target, "DOMRectReadOnly")?;
                let mut dimensions = [0.0; 4];
                for (dest, arg) in dimensions.iter_mut().zip(args) {
                    if !arg.is_undefined() {
                        *dest = arg.to_number(ctx)?;
                    }
                }
                let [x, y, width, height] = dimensions;
                let id = runtime(ctx).page.alloc(catpaw_web::element::RectObject {
                    iface: I::DOMRectReadOnly,
                    x,
                    y,
                    width,
                    height,
                });
                wrap_constructed_object(id, target, I::DOMRectReadOnly, ctx)
            }
        } else if def.id == I::Event {
            |target, args, ctx| event_ctor(I::Event, target, args, ctx)
        } else if def.id == I::CustomEvent {
            |target, args, ctx| event_ctor(I::CustomEvent, target, args, ctx)
        } else if def.id == I::SubmitEvent {
            |target, args, ctx| form_event_ctor(I::SubmitEvent, target, args, ctx)
        } else if def.id == I::FormDataEvent {
            |target, args, ctx| form_event_ctor(I::FormDataEvent, target, args, ctx)
        } else if def.id == I::Headers {
            headers_ctor
        } else if def.id == I::CustomElementRegistry {
            |target, _, ctx| {
                require_new(target, "CustomElementRegistry")?;
                let id = with_cx(ctx, |cx| catpaw_web::custom_elements::new_registry(cx));
                wrap_constructed_object(id, target, I::CustomElementRegistry, ctx)
            }
        } else {
            def.constructor.unwrap_or(illegal_constructor)
        }),
        def.name,
        match def.id {
            I::SubmitEvent => 1,
            I::FormDataEvent => 2,
            _ => def.constructor_length,
        },
        true,
    );
    if let Some(parent) = def.parent
        && let Some(parent_constructor) = rt.constructors.borrow()[parent as usize].clone()
    {
        constructor.set_prototype(Some(parent_constructor));
    }
    if matches!(def.id, I::DOMRect | I::DOMRectReadOnly) {
        let iface = def.id;
        let from_rect = NativeFunction::from_copy_closure(move |_, args, ctx| {
            let init = arg(args, 0);
            let mut dims = [0.; 4];
            if !init.is_null_or_undefined() {
                let dict = init
                    .as_object()
                    .ok_or_else(|| type_error("Expected a DOMRectInit dictionary"))?;
                for (name, dest) in ["height", "width", "x", "y"].into_iter().zip(&mut dims) {
                    let value = dict.get(JsString::from(name), ctx)?;
                    if !value.is_undefined() {
                        *dest = value.to_number(ctx)?;
                    }
                }
            }
            let [height, width, x, y] = dims;
            let id = runtime(ctx).page.alloc(catpaw_web::element::RectObject {
                iface,
                x,
                y,
                width,
                height,
            });
            id.into_js(ctx)
        });
        constructor.insert_property(
            js_string!("fromRect"),
            method_descriptor(function(ctx, from_rect, "fromRect", 0, false)),
        );
    }
    if def.id == I::Document {
        sanitizer::install(
            ctx,
            &constructor,
            I::Document,
            &["parseHTML", "parseHTMLUnsafe"],
        );
    }
    constructor.insert_property(
        js_string!("prototype"),
        PropertyDescriptor::builder()
            .value(proto.clone())
            .writable(false)
            .enumerable(false)
            .configurable(false)
            .build(),
    );
    proto.insert_property(
        js_string!("constructor"),
        hidden_descriptor(constructor.clone()),
    );
    proto.insert_property(
        JsSymbol::to_string_tag(),
        PropertyDescriptor::builder()
            .value(JsString::from(def.name))
            .writable(false)
            .enumerable(false)
            .configurable(true)
            .build(),
    );
    if def.id == I::HTMLScriptElement {
        define_op(
            ctx,
            &constructor,
            &OpDef {
                name: "supports",
                length: 1,
                func: |_, args, ctx| {
                    require_args(args, 1, "HTMLScriptElement.supports")?;
                    let kind = string_from_js(&args[0], ctx)?;
                    Ok(matches!(kind.as_str(), "classic" | "module" | "importmap").into())
                },
            },
        );
    }
    for attr in def.static_attrs {
        define_attr(ctx, &constructor, attr);
    }
    for op in def.static_ops {
        if def.id == I::Response && op.name == "json" {
            define_op(
                ctx,
                &constructor,
                &OpDef {
                    name: op.name,
                    length: op.length,
                    func: response_json,
                },
            );
        } else {
            define_op(ctx, &constructor, op);
        }
    }
    for (name, value) in def.consts {
        let descriptor = PropertyDescriptor::builder()
            .value(*value)
            .writable(false)
            .enumerable(true)
            .configurable(false)
            .build();
        constructor.insert_property(JsString::from(*name), descriptor.clone());
        proto.insert_property(JsString::from(*name), descriptor);
    }

    match def.iterable {
        // Indexed properties alone make an object iterable, without the
        // other iteration methods.
        Iterable::None => {
            if def.exotic.as_ref().is_some_and(|e| e.indexed_get.is_some()) {
                let values = ctx
                    .intrinsics()
                    .constructors()
                    .array()
                    .prototype()
                    .get(js_string!("values"), ctx)?;
                proto.insert_property(JsSymbol::iterator(), hidden_descriptor(values));
            }
        }
        Iterable::Values => define_value_iteration(ctx, &proto)?,
        Iterable::Pairs(pairs) => define_pair_iteration(ctx, &proto, pairs, def.name)?,
        Iterable::Set(values) => define_set_iteration(ctx, &proto, values),
    }

    if def.global {
        global.insert_property(
            JsString::from(def.name),
            hidden_descriptor(constructor.clone()),
        );
        if def.id == I::Window {
            // The named properties object sits between Window.prototype
            // and EventTarget.prototype: the ids and names of the
            // document's elements, reachable as globals (HTML, "named
            // access on the Window object"), without shadowing anything
            // the window has.
            let target = JsObject::with_null_proto();
            target.set_prototype(proto.prototype());
            let named = JsProxy::builder(target)
                .get(named_window_get)
                .has(named_window_has)
                .get_own_property_descriptor(named_window_descriptor)
                .build(ctx)?;
            proto.set_prototype(Some(named.into()));
        }
        global.set_prototype(Some(proto.clone()));
    }
    rt.protos.borrow_mut()[def.id as usize] = Some(proto.clone());
    rt.constructors.borrow_mut()[def.id as usize] = Some(constructor);
    if def.id == I::ProcessingInstruction {
        let ctor = rt.constructors.borrow()[def.id as usize].clone().unwrap();
        crate::host::extension(
            ctx,
            concat!(
                "(ProcessingInstruction => (",
                include_str!("extensions/processing-instruction.js"),
                "))"
            ),
        )?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), &[ctor.into()], ctx)?;
    }
    // Attach additional DOM members to the canonical prototype, including
    // when the first access comes from a native wrapper instead of a global.
    if matches!(def.id, I::Navigator | I::WorkerNavigator) && rt.page.storage_api_available() {
        let mut names = vec!["storage", "permissions", "locks", "ml"];
        if def.id == I::Navigator && rt.page.config.permissions.is_some() {
            names.extend(["geolocation", "clipboard"]);
        }
        for name in names {
            let interface = def.id;
            let getter = NativeFunction::from_copy_closure(move |this, _, ctx| {
                this_object(this, interface, ctx)?;
                if name == "ml" {
                    return webnn::api(ctx)?.get(js_string!("ml"), ctx);
                }
                if name == "locks" {
                    return web_locks::api(ctx)?.get(js_string!("manager"), ctx);
                }
                storage_manager_api(ctx)?.get(JsString::from(name), ctx)
            });
            proto.insert_property(
                JsString::from(name),
                PropertyDescriptor::builder()
                    .get(function(ctx, getter, &format!("get {name}"), 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
    }
    if def.id == I::Navigator && catpaw_web::workers::allows_service(&rt.page) {
        let getter = NativeFunction::from_copy_closure(|this, _, ctx| {
            this_object(this, I::Navigator, ctx)?;
            service_api(ctx)?.get(js_string!("container"), ctx)
        });
        proto.insert_property(
            js_string!("serviceWorker"),
            PropertyDescriptor::builder()
                .get(function(ctx, getter, "get serviceWorker", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::CSSStyleDeclaration {
        define_attr(
            ctx,
            &proto,
            &AttrDef {
                name: "length",
                setter: None,
                getter: |this, _, ctx| {
                    let id = this_object(this, I::CSSStyleDeclaration, ctx)?;
                    style_length(Handle::Object(id), ctx).map(JsValue::from)
                },
            },
        );
        define_op(
            ctx,
            &proto,
            &OpDef {
                name: "item",
                length: 1,
                func: |this, args, ctx| {
                    let id = this_object(this, I::CSSStyleDeclaration, ctx)?;
                    require_args(args, 1, "item")?;
                    let index = arg(args, 0).to_u32(ctx)?;
                    Ok(style_index(Handle::Object(id), index, ctx)?
                        .unwrap_or_else(|| js_string!("").into()))
                },
            },
        );
        let parent = NativeFunction::from_copy_closure(|this, _, ctx| {
            let id = this_object(this, I::CSSStyleDeclaration, ctx)?;
            let rule = with_cx(ctx, |cx| catpaw_web::declaration_parent(cx, id));
            match rule {
                Some(rule) => runtime(ctx).wrap_object(rule, ctx),
                None => Ok(JsValue::null()),
            }
        });
        proto.insert_property(
            js_string!("parentRule"),
            PropertyDescriptor::builder()
                .get(function(ctx, parent, "get parentRule", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::CSSStyleRule {
        let style_map = NativeFunction::from_copy_closure(|this, _, ctx| {
            this_object(this, I::CSSStyleRule, ctx)?;
            typed::member(ctx, "inline")?
                .as_callable()
                .ok_or_else(illegal_invocation)?
                .call(this, &[], ctx)
        });
        proto.insert_property(
            js_string!("styleMap"),
            PropertyDescriptor::builder()
                .get(function(ctx, style_map, "get styleMap", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
        let get = NativeFunction::from_copy_closure(|this, _, ctx| {
            let rule = this_object(this, I::CSSStyleRule, ctx)?;
            if let Some(existing) = cached(this, "style", ctx) {
                return Ok(existing);
            }
            let id = with_cx(ctx, |cx| catpaw_web::rule_style(cx, rule));
            let value = runtime(ctx).wrap_object(id, ctx)?;
            cache(this, "style", &value, ctx);
            Ok(value)
        });
        let set = NativeFunction::from_copy_closure(|this, args, ctx| {
            this_object(this, I::CSSStyleRule, ctx)?;
            put_forwards(this, "style", "cssText", arg(args, 0), ctx)?;
            Ok(JsValue::undefined())
        });
        proto.insert_property(
            js_string!("style"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get style", 0, false))
                .set(function(ctx, set, "set style", 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::CSSGroupingRule {
        let get = NativeFunction::from_copy_closure(|this, _, ctx| {
            let rule = this_object(this, I::CSSGroupingRule, ctx)?;
            if let Some(existing) = cached(this, "cssRules", ctx) {
                return Ok(existing);
            }
            let result = with_cx(ctx, |cx| catpaw_web::cssom::group_rules(cx, rule));
            let value = ret(result, ctx)?;
            cache(this, "cssRules", &value, ctx);
            Ok(value)
        });
        let insert = NativeFunction::from_copy_closure(|this, args, ctx| {
            let id = this_object(this, I::CSSGroupingRule, ctx)?;
            require_args(args, 1, "insertRule")?;
            let rule = string_from_js(arg(args, 0), ctx)?;
            let index = arg(args, 1).to_u32(ctx)?;
            let result = with_cx(ctx, |cx| {
                catpaw_web::cssom::insert_group_rule(cx, id, rule, index)
            });
            ret(result, ctx)
        });
        let delete = NativeFunction::from_copy_closure(|this, args, ctx| {
            let id = this_object(this, I::CSSGroupingRule, ctx)?;
            require_args(args, 1, "deleteRule")?;
            let index = arg(args, 0).to_u32(ctx)?;
            let result = with_cx(ctx, |cx| {
                catpaw_web::cssom::delete_group_rule(cx, id, index)
            });
            ret(result, ctx)
        });
        proto.insert_property(
            js_string!("cssRules"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get cssRules", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
        proto.insert_property(
            js_string!("insertRule"),
            method_descriptor(function(ctx, insert, "insertRule", 1, false)),
        );
        proto.insert_property(
            js_string!("deleteRule"),
            method_descriptor(function(ctx, delete, "deleteRule", 1, false)),
        );
    }
    if def.id == I::StorageEvent {
        let initialize = NativeFunction::from_copy_closure(|this, args, ctx| {
            let id = this_object(this, I::StorageEvent, ctx)?;
            require_args(args, 1, "initStorageEvent")?;
            let kind = string_from_js(arg(args, 0), ctx)?;
            let string = |i, ctx: &mut Context| {
                if arg(args, i).is_null_or_undefined() {
                    Ok(None)
                } else {
                    string_from_js(arg(args, i), ctx).map(Some)
                }
            };
            let init = catpaw_web::generated::StorageEventInit {
                bubbles: arg(args, 1).to_boolean(),
                cancelable: arg(args, 2).to_boolean(),
                composed: false,
                key: string(3, ctx)?,
                old_value: string(4, ctx)?,
                new_value: string(5, ctx)?,
                url: if arg(args, 6).is_undefined() {
                    String::new()
                } else {
                    string_from_js(arg(args, 6), ctx)?
                },
                storage_area: if arg(args, 7).is_null_or_undefined() {
                    None
                } else {
                    Some(object_from_js(arg(args, 7), I::Storage, ctx)?)
                },
            };
            let result = with_cx(ctx, |cx| {
                catpaw_web::events::init_storage(cx, id, kind, init)
            });
            ret(result, ctx)
        });
        proto.insert_property(
            js_string!("initStorageEvent"),
            method_descriptor(function(ctx, initialize, "initStorageEvent", 1, false)),
        );
    }
    if def.id == I::CanvasRenderingContext2D {
        let focus = NativeFunction::from_copy_closure(|this, args, ctx| {
            let context = this_object(this, I::CanvasRenderingContext2D, ctx)?;
            require_args(args, 1, "drawFocusIfNeeded")?;
            let path = if args.len() >= 2 {
                Some(object_from_js(arg(args, 0), I::Path2D, ctx)?)
            } else {
                None
            };
            let node = node_from_js(arg(args, usize::from(path.is_some())), I::Element, ctx)?;
            let result = with_cx(ctx, |cx| {
                catpaw_web::canvas::draw_focus(cx, context, path, node)
            });
            ret(result, ctx)
        });
        proto.insert_property(
            js_string!("drawFocusIfNeeded"),
            method_descriptor(function(ctx, focus, "drawFocusIfNeeded", 1, false)),
        );
        let matrix = NativeFunction::from_copy_closure(|this, _, ctx| {
            let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
            let (_, values) = with_cx(ctx, |cx| catpaw_web::canvas::settings(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            let values = JsArray::from_iter(values.into_iter().map(JsValue::from), ctx);
            let ctor = typed::member(ctx, "DOMMatrix")?
                .as_object()
                .ok_or_else(|| type_error("Missing DOMMatrix"))?;
            Ok(ctor.construct(&[values.into()], None, ctx)?.into())
        });
        proto.insert_property(
            js_string!("getTransform"),
            method_descriptor(function(ctx, matrix, "getTransform", 0, false)),
        );
        let attrs = NativeFunction::from_copy_closure(|this, _, ctx| {
            let id = this_object(this, I::CanvasRenderingContext2D, ctx)?;
            let (alpha, _) = with_cx(ctx, |cx| catpaw_web::canvas::settings(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            let values = JsObject::with_object_proto(ctx.intrinsics());
            values.create_data_property(js_string!("alpha"), alpha, ctx)?;
            values.create_data_property(js_string!("desynchronized"), false, ctx)?;
            let frequent = with_cx(ctx, |cx| catpaw_web::canvas::read_frequently(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            values.create_data_property(js_string!("willReadFrequently"), frequent, ctx)?;
            let space = with_cx(ctx, |cx| catpaw_web::canvas::context_color(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            values.create_data_property(
                js_string!("colorSpace"),
                JsString::from(space.as_str()),
                ctx,
            )?;
            let format = with_cx(ctx, |cx| catpaw_web::canvas::context_format(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            let color_type = if format == catpaw_web::generated::ImageDataPixelFormat::RgbaFloat16 {
                "float16"
            } else {
                "unorm8"
            };
            values.create_data_property(
                js_string!("colorType"),
                JsString::from(color_type),
                ctx,
            )?;
            Ok(values.into())
        });
        proto.insert_property(
            js_string!("getContextAttributes"),
            method_descriptor(function(ctx, attrs, "getContextAttributes", 0, false)),
        );
    }
    if def.id == I::ImageData {
        let pixel = NativeFunction::from_copy_closure(|this, _, ctx| {
            let id = this_object(this, I::ImageData, ctx)?;
            let format = with_cx(ctx, |cx| catpaw_web::canvas::image_format(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?;
            Ok(JsString::from(format.as_str()).into())
        });
        proto.insert_property(
            js_string!("pixelFormat"),
            PropertyDescriptor::builder()
                .get(function(ctx, pixel, "get pixelFormat", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if def.id == I::TextEncoder {
        proto.insert_property(
            js_string!("encodeInto"),
            method_descriptor(function(
                ctx,
                NativeFunction::from_fn_ptr(encode_into),
                "encodeInto",
                2,
                false,
            )),
        );
    }
    if def.name == "Element" {
        typed::element(ctx, &proto);
    } else if def.name == "HTMLElement" {
        typed::editing(ctx, &proto);
    }
    if matches!(
        def.name,
        "HTMLInputElement"
            | "HTMLTextAreaElement"
            | "HTMLButtonElement"
            | "HTMLSelectElement"
            | "HTMLOutputElement"
            | "HTMLFieldSetElement"
            | "HTMLObjectElement"
    ) {
        let api = validation_api(ctx)?;
        let installer = api
            .get(js_string!("install"), ctx)?
            .as_callable()
            .ok_or_else(|| type_error("Missing control installer"))?;
        installer.call(
            &JsValue::undefined(),
            &[proto.clone().into(), (def.id == I::HTMLInputElement).into()],
            ctx,
        )?;
    }
    if def.id == I::HTMLSelectElement {
        extension_call(
            ctx,
            include_str!("extensions/select.js"),
            &[proto.clone().into(), JsString::from(def.name).into()],
        )?;
    }
    let extra = match def.name {
        "HTMLOptionsCollection" => include_str!("extensions/select.js"),
        "HTMLTableRowElement"
        | "HTMLTableSectionElement"
        | "HTMLTableElement"
        | "HTMLTableCellElement" => include_str!("extensions/tables.js"),
        "HTMLInputElement"
        | "HTMLTextAreaElement"
        | "HTMLButtonElement"
        | "HTMLSelectElement"
        | "HTMLOutputElement" => include_str!("extensions/inputs.js"),
        "HTMLCanvasElement" | "HTMLImageElement" | "HTMLLabelElement" | "HTMLLinkElement"
        | "HTMLMediaElement" | "HTMLScriptElement" | "HTMLSourceElement" => {
            include_str!("extensions/misc.js")
        }
        "ReadableStream" => include_str!("extensions/streams.js"),
        "Request" => include_str!("extensions/request.js"),
        "Document" => {
            install_editing(ctx, &proto);
            return Ok(());
        }
        _ => return Ok(()),
    };
    let info = if matches!(def.id, I::HTMLInputElement | I::HTMLTextAreaElement) {
        let iface = def.id;
        let emit = NativeFunction::from_copy_closure(move |_, args, ctx| {
            let node = node_from_js(arg(args, 0), iface, ctx)?;
            if iface == I::HTMLInputElement && args.len() == 3 && arg(args, 1).is_null() {
                let page = &runtime(ctx).page;
                if !arg(args, 2).is_undefined()
                    && let Some(e) = page.dom.borrow_mut().element_mut(node)
                {
                    e.indeterminate = arg(args, 2).to_boolean();
                }
                return Ok(page
                    .dom
                    .borrow()
                    .element(node)
                    .is_some_and(|e| e.indeterminate)
                    .into());
            }
            if args.len() == 1 {
                let Some((a, b, direction)) =
                    catpaw_web::input::selection(&runtime(ctx).page, node)
                else {
                    return Ok(JsValue::undefined());
                };
                return Ok(JsArray::from_iter(
                    [
                        JsValue::from(a),
                        JsValue::from(b),
                        JsValue::from(JsString::from(direction)),
                    ],
                    ctx,
                )
                .into());
            }
            if args.len() == 4 {
                let a = arg(args, 1).to_u32(ctx)?;
                let b = arg(args, 2).to_u32(ctx)?;
                let d = string_from_js(arg(args, 3), ctx)?;
                catpaw_web::input::set_selection(&runtime(ctx).page, node, a, b, &d);
                return Ok(JsValue::undefined());
            }
            if arg(args, 1).is_string() {
                let editor = runtime(ctx)
                    .prelude
                    .borrow()
                    .as_ref()
                    .and_then(|p| p.editor.clone());
                if let Some(editor) = editor {
                    editor
                        .get(js_string!("forgetHistory"), ctx)?
                        .as_callable()
                        .ok_or_else(illegal_invocation)?
                        .call(&JsValue::undefined(), &args[..1], ctx)?;
                }
                return Ok(JsValue::undefined());
            }
            with_cx(ctx, |cx| {
                catpaw_web::text_selection_changed(cx, node, arg(args, 1).to_boolean())
            });
            Ok(JsValue::undefined())
        });
        function(ctx, emit, "textSelectionChanged", 2, false).into()
    } else if matches!(
        def.id,
        I::HTMLTableElement | I::HTMLTableSectionElement | I::HTMLTableRowElement
    ) {
        let iface = def.id;
        let list = NativeFunction::from_copy_closure(move |_, args, ctx| {
            let node = node_from_js(arg(args, 0), iface, ctx)?;
            let id =
                catpaw_web::table_collection(&runtime(ctx).page, node, arg(args, 1).to_boolean());
            runtime(ctx).wrap_object(id, ctx)
        });
        function(ctx, list, "tableCollection", 2, false).into()
    } else if def.id == I::HTMLOptionsCollection {
        let owner = NativeFunction::from_copy_closure(|_, args, ctx| {
            let id = object_from_js(arg(args, 0), I::HTMLOptionsCollection, ctx)?;
            let rt = runtime(ctx);
            let select = catpaw_web::options_owner(&rt.page, id).ok_or_else(illegal_invocation)?;
            Ok(rt.wrap_node(select, ctx))
        });
        function(ctx, owner, "optionsOwner", 1, false).into()
    } else if def.id == I::HTMLImageElement {
        let read = NativeFunction::from_copy_closure(|_, args, ctx| {
            let node = node_from_js(arg(args, 0), I::HTMLImageElement, ctx)?;
            let rt = runtime(ctx);
            if arg(args, 1).to_boolean() {
                let (w, h) = catpaw_web::canvas::image_dimensions(&rt.page, node);
                return Ok(JsArray::from_iter([JsValue::from(w), h.into()], ctx).into());
            }
            let (width, height, done, url) = rt.page.canvases.image_info(node);
            let serial = rt.page.canvases.image_serial(node);
            Ok(JsArray::from_iter(
                [
                    JsValue::from(width),
                    height.into(),
                    done.into(),
                    JsString::from(url.as_str()).into(),
                    JsValue::from(serial as f64),
                    rt.page.canvases.image_decoded(node).into(),
                ],
                ctx,
            )
            .into())
        });
        function(ctx, read, "imageInfo", 1, false).into()
    } else {
        JsValue::undefined()
    };
    let args = [proto.into(), JsString::from(def.name).into(), info];
    if matches!(
        def.id,
        I::HTMLCanvasElement
            | I::HTMLImageElement
            | I::HTMLLabelElement
            | I::HTMLLinkElement
            | I::HTMLMediaElement
            | I::HTMLScriptElement
            | I::HTMLSourceElement
    ) {
        // Lazy IDL setup must use the realm's original descriptor functions,
        // even if the page has installed its own Object.defineProperty.
        runtime(ctx).ensure_prelude(ctx)?;
        let descriptors = runtime(ctx)
            .prelude
            .borrow()
            .as_ref()
            .map(|p| p.descriptors.clone().into())
            .unwrap_or_default();
        let [proto, name, info] = args;
        extension_call(ctx, extra, &[proto, name, info, descriptors])?;
    } else {
        extension_call(ctx, extra, &args)?;
    }
    Ok(())
}

#[path = "peer.rs"]
pub(crate) mod peer;

#[path = "typed.rs"]
mod typed;

/// Materialize the editing implementation only when an editing operation
/// is invoked. Keep stable native methods on the public prototype so that
/// property descriptors and user overrides remain untouched.
fn editing_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    rt.ensure_prelude(ctx)?;
    let factory = {
        let prelude = rt.prelude.borrow();
        let prelude = prelude
            .as_ref()
            .ok_or_else(|| type_error("Missing document prelude"))?;
        if let Some(editor) = &prelude.editor {
            return Ok(editor.clone());
        }
        prelude.make_editor.clone()
    };
    let source = ctx.eval(boa_engine::Source::from_bytes(include_str!(
        "extensions/editing.js"
    )))?;
    let editor = factory
        .call(&JsValue::undefined(), &[source], ctx)?
        .as_object()
        .ok_or_else(|| type_error("Missing document editing methods"))?;
    if let Some(prelude) = rt.prelude.borrow_mut().as_mut() {
        prelude.editor = Some(editor.clone());
    }
    Ok(editor)
}

fn install_editing(ctx: &Context, proto: &JsObject) {
    let bind = |name: &'static str, operation: &'static str, length| {
        let call = NativeFunction::from_copy_closure(move |this, args, ctx| {
            this_node(this, I::Document, ctx)?;
            require_args(args, length as usize, name)?;
            let f = editing_api(ctx)?
                .get(JsString::from(operation), ctx)?
                .as_callable()
                .ok_or_else(|| type_error("Invalid editing operation"))?;
            f.call(this, args, ctx)
        });
        function(ctx, call, name, length, false)
    };
    for name in [
        "queryCommandSupported",
        "queryCommandEnabled",
        "queryCommandState",
        "queryCommandIndeterm",
        "queryCommandValue",
        "execCommand",
    ] {
        proto.insert_property(JsString::from(name), method_descriptor(bind(name, name, 1)));
    }
    proto.insert_property(
        js_string!("designMode"),
        PropertyDescriptor::builder()
            .get(bind("get designMode", "getDesignMode", 0))
            .set(bind("set designMode", "setDesignMode", 1))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
}

fn namespace_object(ctx: &Context, def: &'static NamespaceDef) -> JsObject {
    let namespace = JsObject::with_object_proto(ctx.intrinsics());
    if def.name == "CSS" {
        typed::factories(ctx, &namespace);
        if runtime(ctx).realm.get() == Realm::Window {
            define_attr(
                ctx,
                &namespace,
                &AttrDef {
                    name: "highlights",
                    getter: |_, _, ctx| highlight_api(ctx)?.get(js_string!("highlights"), ctx),
                    setter: None,
                },
            );
        }
        define_op(
            ctx,
            &namespace,
            &OpDef {
                name: "registerProperty",
                length: 1,
                func: |_, args, ctx| {
                    require_args(args, 1, "CSS.registerProperty")?;
                    let obj = dictionary_object(arg(args, 0), "PropertyDefinition")?;
                    let inherits = dictionary_member(&obj, "inherits", ctx)?
                        .ok_or_else(|| type_error("Missing inherits"))?
                        .to_boolean();
                    let initial = dictionary_member(&obj, "initialValue", ctx)?
                        .map(|v| string_from_js(&v, ctx))
                        .transpose()?;
                    let name = dictionary_member(&obj, "name", ctx)?
                        .ok_or_else(|| type_error("Missing name"))?;
                    let name = string_from_js(&name, ctx)?;
                    let syntax = dictionary_member(&obj, "syntax", ctx)?
                        .map(|v| string_from_js(&v, ctx))
                        .transpose()?
                        .unwrap_or_else(|| "*".into());
                    let result = catpaw_web::register_property(
                        &runtime(ctx).page,
                        name,
                        syntax,
                        inherits,
                        initial,
                    );
                    ret(result, ctx)
                },
            },
        );
    }
    for op in def.ops {
        define_op(ctx, &namespace, op);
    }
    namespace.insert_property(
        JsSymbol::to_string_tag(),
        PropertyDescriptor::builder()
            .value(JsString::from(def.name))
            .writable(false)
            .enumerable(false)
            .configurable(true)
            .build(),
    );
    namespace
}

fn extension_call(ctx: &mut Context, source: &str, args: &[JsValue]) -> JsResult<JsValue> {
    let func = ctx.eval(boa_engine::Source::from_bytes(source))?;
    func.as_callable()
        .ok_or_else(|| type_error("Invalid built-in factory"))?
        .call(&JsValue::undefined(), args, ctx)
}

fn legacy_constructor(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let iface = match key {
        "Image" => I::HTMLImageElement,
        "Option" => I::HTMLOptionElement,
        "Audio" => I::HTMLAudioElement,
        _ => return Err(type_error("Invalid factory")),
    };
    let rt = runtime(ctx);
    rt.ensure(iface, ctx)?;
    let proto = rt
        .proto(iface)
        .ok_or_else(|| type_error("Unavailable prototype"))?;
    let init = NativeFunction::from_copy_closure(|_, args, ctx| {
        let option = node_from_js(arg(args, 0), I::HTMLOptionElement, ctx)?;
        catpaw_web::initialize_option(&runtime(ctx).page, option, arg(args, 1).to_boolean());
        Ok(JsValue::undefined())
    });
    let init = function(ctx, init, "initializeOption", 2, false);
    extension_call(
        ctx,
        include_str!("extensions/legacy.js"),
        &[JsString::from(key).into(), proto.into(), init.into()],
    )
}

// Resolve independently to avoid touching an unrelated global if the page
// has already replaced it. Each factory runs in its own document realm.
fn html_all_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.html_all.borrow().clone() {
        return Ok(api);
    }
    let lookup = NativeFunction::from_copy_closure(|_, args, ctx| {
        let root = this_node(arg(args, 0), I::Document, ctx)?;
        let rt = runtime(ctx);
        if args.len() == 1 {
            let names = catpaw_web::all_element_keys(&rt.page, root);
            return Ok(JsArray::from_iter(
                names.into_iter().map(|s| JsValue::from(JsString::from(s))),
                ctx,
            )
            .into());
        }
        let key = string_from_js(arg(args, 1), ctx)?;
        match catpaw_web::all_named(&rt.page, root, key) {
            catpaw_web::AllResult::Empty => Ok(JsValue::null()),
            catpaw_web::AllResult::Single(id) => Ok(rt.wrap_node(id, ctx)),
            catpaw_web::AllResult::Many(id) => rt.wrap_object(id, ctx),
        }
    });
    let args = [function(ctx, lookup, "lookup", 2, false).into()];
    let api = extension_call(ctx, include_str!("extensions/all.js"), &args)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    *rt.html_all.borrow_mut() = Some(api.clone());
    Ok(api)
}

fn document_all(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let document = this_node(this, I::Document, ctx)?;
    if let Some(value) = cached(this, "all", ctx) {
        return Ok(value);
    }
    let rt = runtime(ctx);
    let api = html_all_api(ctx)?;
    let make = api
        .get(js_string!("make"), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?;
    let list = rt.wrap_object(catpaw_web::all_elements(&rt.page, document), ctx)?;
    let parts = make
        .call(&JsValue::undefined(), &[this.clone(), list], ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let target = parts
        .get(js_string!("caller"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let handler = parts
        .get(js_string!("handler"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let collection: JsValue =
        boa_engine::builtins::proxy::Proxy::html_all_collection(target, handler, ctx)?.into();
    parts
        .get(js_string!("register"), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(
            &JsValue::undefined(),
            std::slice::from_ref(&collection),
            ctx,
        )?;
    cache(this, "all", &collection, ctx);
    Ok(collection)
}

fn validation_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.validation.borrow().clone() {
        return Ok(api);
    }
    fn node(value: &JsValue, ctx: &mut Context) -> JsResult<NodeId> {
        let id = node_from_js(value, I::HTMLElement, ctx)?;
        let ok = with_cx(ctx, |cx| {
            cx.dom().element(id).is_some_and(|e| {
                e.form_associated
                    || matches!(
                        &*e.name.local,
                        "input"
                            | "select"
                            | "button"
                            | "textarea"
                            | "fieldset"
                            | "output"
                            | "object"
                    )
            })
        });
        if !ok {
            return Err(type_error("Expected a form control"));
        }
        Ok(id)
    }
    let read = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = node(arg(args, 0), ctx)?;
        let state = with_cx(ctx, |cx| catpaw_web::validation::state(cx, id))
            .map_err(|e| exception_to_js(e, ctx))?;
        Ok(JsArray::from_iter(
            [
                JsValue::from(state.candidate),
                state.flags.into(),
                JsString::from(state.message.as_str()).into(),
                state.value.into(),
                state.step.unwrap_or(f64::NAN).into(),
                state.base.into(),
            ],
            ctx,
        )
        .into())
    });
    let check = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = node(arg(args, 0), ctx)?;
        ret(
            with_cx(ctx, |cx| catpaw_web::validation::check(cx, id)),
            ctx,
        )
    });
    let custom = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = node(arg(args, 0), ctx)?;
        let value = string_from_js(arg(args, 1), ctx)?;
        ret(
            with_cx(ctx, |cx| catpaw_web::validation::set_custom(cx, id, value)),
            ctx,
        )
    });
    let args = [
        function(ctx, read, "validity", 1, false).into(),
        function(ctx, check, "checkValidity", 1, false).into(),
        function(ctx, custom, "setCustomValidity", 2, false).into(),
    ];
    let api = extension_call(ctx, include_str!("extensions/validity.js"), &args)?
        .as_object()
        .ok_or_else(|| type_error("Missing validity API"))?;
    *rt.validation.borrow_mut() = Some(api.clone());
    Ok(api)
}

const STREAM_NAMES: &[&str] = &[
    "ReadableStream",
    "ReadableStreamDefaultReader",
    "ReadableStreamDefaultController",
    "ReadableByteStreamController",
    "ReadableStreamBYOBRequest",
    "ReadableStreamBYOBReader",
    "WritableStream",
    "WritableStreamDefaultController",
    "WritableStreamDefaultWriter",
    "TransformStream",
    "TransformStreamDefaultController",
    "CountQueuingStrategy",
    "ByteLengthQueuingStrategy",
];

pub fn socket_protocols(
    arg: &JsValue,
    ctx: &mut Context,
) -> JsResult<catpaw_web::generated::StringOrStringSequence> {
    use catpaw_web::generated::StringOrStringSequence as Protocols;
    let value = if let Some(obj) = arg.as_object()
        && !is_iterable(arg, ctx)?
    {
        obj.get(js_string!("protocols"), ctx)?
    } else {
        arg.clone()
    };
    if value.is_undefined() {
        Ok(Protocols::StringSequence(Vec::new()))
    } else {
        Protocols::from_js(&value, ctx)
    }
}

fn init_legacy_event(
    iface: I,
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let id = this_object(this, iface, ctx)?;
    let mouse = iface == I::MouseEvent;
    require_args(
        args,
        1,
        if mouse {
            "initMouseEvent"
        } else {
            "initUIEvent"
        },
    )?;
    let name = string_from_js(&args[0], ctx)?;
    let mut init = catpaw_web::generated::MouseEventInit::from_js(&JsValue::undefined(), ctx)?;
    init.bubbles = arg(args, 1).to_boolean();
    init.cancelable = arg(args, 2).to_boolean();
    if !arg(args, 3).is_null_or_undefined() {
        init.view = Some(window_from_js(&args[3], ctx)?);
    }
    init.detail = arg(args, 4).to_i32(ctx)?;
    if mouse {
        init.screen_x = f64::from(arg(args, 5).to_i32(ctx)?);
        init.screen_y = f64::from(arg(args, 6).to_i32(ctx)?);
        init.client_x = f64::from(arg(args, 7).to_i32(ctx)?);
        init.client_y = f64::from(arg(args, 8).to_i32(ctx)?);
        init.ctrl_key = arg(args, 9).to_boolean();
        init.alt_key = arg(args, 10).to_boolean();
        init.shift_key = arg(args, 11).to_boolean();
        init.meta_key = arg(args, 12).to_boolean();
        init.button = arg(args, 13).to_int16(ctx)?;
        if !arg(args, 14).is_null_or_undefined() {
            init.related_target = Some(event_target_from_js(&args[14], ctx)?);
        }
    }
    let result = with_cx(ctx, |cx| {
        catpaw_web::initialize_ui(cx, id, name, init, mouse)
    });
    ret(result, ctx)
}

pub fn structured_clone(args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    BoaHost::new(ctx, rt).clone_js(&args[..args.len().min(2)])
}

pub fn post_local(args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    require_args(args, 1, "Window.postMessage")?;
    let rt = runtime(ctx);
    let second = arg(args, 1);
    let (target, options) = if second.is_object() || second.is_null_or_undefined() {
        let options = second.as_object().unwrap_or_else(|| new_plain_object(ctx));
        let origin = options.get(js_string!("targetOrigin"), ctx)?;
        let target = if origin.is_undefined() {
            "/".into()
        } else {
            string_from_js(&origin, ctx)?
        };
        (target, options)
    } else {
        let options = new_plain_object(ctx);
        options.create_data_property_or_throw(js_string!("transfer"), arg(args, 2).clone(), ctx)?;
        (string_from_js(second, ctx)?, options)
    };
    let target = catpaw_web::frames::checked_target_origin(&rt.page, target)
        .map_err(|e| exception_to_js(e, ctx))?;
    let (data, ports) =
        BoaHost::new(ctx, rt.clone()).clone_message(args[0].clone(), options.into())?;
    catpaw_web::frames::post_local_cloned(&rt.page, &target, Value::Opaque(root(data)), ports);
    Ok(JsValue::undefined())
}

#[derive(Clone)]
struct FrameBindings {
    global: JsObject,
    dom_exception: JsObject,
    quota_error: JsObject,
}

fn frame_bindings(
    ctx: &mut Context,
    rt: &Runtime,
    doc: NodeId,
    window: &JsValue,
) -> JsResult<FrameBindings> {
    if let Some(view) = rt.frame_intrinsics.borrow().get(&doc) {
        return Ok(view.clone());
    }
    let realm = ctx.create_realm()?;
    let old = ctx.enter_realm(realm);
    let result = (|| -> JsResult<FrameBindings> {
        let global = ctx.global_object();
        let inputs = prelude_inputs(ctx)?;
        let Prelude {
            dom_exception,
            quota_error,
            ..
        } = build_prelude(ctx, &inputs)?;
        for (key, ctor) in [
            ("DOMException", &dom_exception),
            ("QuotaExceededError", &quota_error),
        ] {
            global.insert_property(intern_str(key), hidden_descriptor(ctor.clone()));
        }
        Ok(FrameBindings {
            global,
            dom_exception,
            quota_error,
        })
    })();
    ctx.enter_realm(old);
    let bindings = result?;
    let document = rt.wrap_node(doc, ctx);
    bindings
        .global
        .create_data_property_or_throw(js_string!("document"), document, ctx)?;
    for key in ["window", "self"] {
        bindings
            .global
            .create_data_property_or_throw(JsString::from(key), window.clone(), ctx)?;
    }
    let mut views = rt.frame_intrinsics.borrow_mut();
    views.retain(|&id, _| rt.page.frames.document_owner(id).is_some());
    views.insert(doc, bindings.clone());
    Ok(bindings)
}

/// Same-origin document views use wrappers from the owning DOM arena.
/// Language constructors come from a distinct Boa realm per view. Never
/// install a handle to the child page's live context into the parent.
fn install_frame_properties(ctx: &mut Context, proto: &JsObject) {
    const LANG: &[&str] = &[
        "Object",
        "Function",
        "Array",
        "ArrayBuffer",
        "DataView",
        "String",
        "Boolean",
        "Number",
        "BigInt",
        "Symbol",
        "Date",
        "RegExp",
        "Promise",
        "Map",
        "Set",
        "WeakMap",
        "WeakSet",
        "WeakRef",
        "FinalizationRegistry",
        "Iterator",
        "Proxy",
        "ShadowRealm",
        "DisposableStack",
        "AsyncDisposableStack",
        "Error",
        "SuppressedError",
        "EvalError",
        "TypeError",
        "RangeError",
        "ReferenceError",
        "SyntaxError",
        "URIError",
        "AggregateError",
        "Int8Array",
        "Uint8Array",
        "Uint8ClampedArray",
        "Int16Array",
        "Uint16Array",
        "Int32Array",
        "Uint32Array",
        "Float16Array",
        "Float32Array",
        "Float64Array",
        "BigInt64Array",
        "BigUint64Array",
        "JSON",
        "Math",
        "Reflect",
        "Intl",
        "Temporal",
        "SharedArrayBuffer",
        "Atomics",
        "DOMException",
        "QuotaExceededError",
    ];
    const WEB: &[&str] = &[
        "Selection",
        "Range",
        "Text",
        "Comment",
        "getComputedStyle",
        "CustomEvent",
        "EventTarget",
        "MutationObserver",
        "StaticRange",
        "Response",
        "Headers",
        "DOMParser",
        "Element",
        "HTMLElement",
        "Node",
        "Document",
        "Event",
        "MouseEvent",
        "URL",
        "URLSearchParams",
        "File",
        "Blob",
        "FileReader",
        "TextEncoder",
        "TextDecoder",
    ];
    for &name in LANG.iter().chain(WEB) {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let id = this_object(this, I::CatPawRemoteWindow, ctx)?;
            let Some(doc) = with_cx(ctx, |cx| catpaw_web::frames::window_document(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?
            else {
                return Ok(JsValue::undefined());
            };
            let rt = runtime(ctx);
            if matches!(name, "DOMParser" | "Text" | "Comment" | "getComputedStyle") {
                if let Some(method) = rt.frame_methods.borrow().get(&(doc, name)).cloned() {
                    return Ok(method.into());
                }
            }
            if name == "getComputedStyle" {
                let func = function(
                    ctx,
                    NativeFunction::from_copy_closure(move |_, args, ctx| {
                        require_args(args, 1, "getComputedStyle")?;
                        let node = node_from_js(arg(args, 0), I::Element, ctx)?;
                        let pseudo = if arg(args, 1).is_null_or_undefined() {
                            None
                        } else {
                            Some(string_from_js(arg(args, 1), ctx)?)
                        };
                        let pseudo_is_element = pseudo.as_ref().is_none_or(|s| !s.starts_with(':'));
                        let result = with_cx(ctx, |cx| {
                            if catpaw_web::frames::window_document(cx, id)? != Some(doc) {
                                return Err(catpaw_js::Exception::security("Inactive frame"));
                            }
                            <catpaw_web::Web as catpaw_web::generated::WindowImpl>::get_computed_style(cx,node,pseudo)
                        });
                        let value = ret(result, ctx)?;
                        if pseudo_is_element {
                            cache(&value, "[[FrameStyleElement]]", arg(args, 0), ctx);
                        }
                        Ok(value)
                    }),
                    name,
                    1,
                    false,
                );
                let mut methods = rt.frame_methods.borrow_mut();
                methods.retain(|(d, _), _| rt.page.frames.document_owner(*d).is_some());
                methods.insert((doc, name), func.clone());
                return Ok(func.into());
            }
            if matches!(name, "Text" | "Comment") {
                let interface = if name == "Text" { I::Text } else { I::Comment };
                rt.ensure(interface, ctx)?;
                let ctor = function(
                    ctx,
                    NativeFunction::from_copy_closure(move |new_target, args, ctx| {
                        if new_target.is_undefined() {
                            return Err(type_error("Constructor requires new"));
                        }
                        let data = if arg(args, 0).is_undefined() {
                            String::new()
                        } else {
                            string_from_js(arg(args, 0), ctx)?
                        };
                        let node = with_cx(ctx, |cx| {
                            use catpaw_web::{Web, generated::DocumentImpl};
                            if catpaw_web::frames::window_document(cx, id)? != Some(doc) {
                                return Err(catpaw_js::Exception::security("Inactive frame"));
                            }
                            if name == "Text" {
                                Web::create_text_node(cx, doc, data)
                            } else {
                                Web::create_comment(cx, doc, data)
                            }
                        })
                        .map_err(|e| exception_to_js(e, ctx))?;
                        Ok(runtime(ctx).wrap_node(node, ctx))
                    }),
                    name,
                    0,
                    true,
                );
                ctor.insert_property(
                    js_string!("prototype"),
                    PropertyDescriptor::builder()
                        .value(rt.proto(interface).ok_or_else(illegal_invocation)?)
                        .writable(false)
                        .configurable(false)
                        .enumerable(false)
                        .build(),
                );
                let mut methods = rt.frame_methods.borrow_mut();
                methods.retain(|(d, _), _| rt.page.frames.document_owner(*d).is_some());
                methods.insert((doc, name), ctor.clone());
                return Ok(ctor.into());
            }
            if name == "DOMParser" {
                rt.ensure(I::DOMParser, ctx)?;
                let ctor = function(
                    ctx,
                    NativeFunction::from_copy_closure(move |new_target, _, ctx| {
                        if new_target.is_undefined() {
                            return Err(type_error("DOMParser requires new"));
                        }
                        let id = with_cx(ctx, |cx| catpaw_web::parser_for_document(cx, doc))
                            .map_err(|e| exception_to_js(e, ctx))?;
                        runtime(ctx).wrap_object(id, ctx)
                    }),
                    "DOMParser",
                    0,
                    true,
                );
                let proto = rt.proto(I::DOMParser).ok_or_else(illegal_invocation)?;
                ctor.insert_property(
                    js_string!("prototype"),
                    PropertyDescriptor::builder()
                        .value(proto)
                        .writable(false)
                        .configurable(false)
                        .enumerable(false)
                        .build(),
                );
                let mut methods = rt.frame_methods.borrow_mut();
                methods.retain(|(d, _), _| rt.page.frames.document_owner(*d).is_some());
                methods.insert((doc, name), ctor.clone());
                return Ok(ctor.into());
            }
            if WEB.contains(&name) {
                let Some(def) = crate::generated::INTERFACES
                    .iter()
                    .find(|def| def.name == name)
                else {
                    return Ok(JsValue::undefined());
                };
                rt.ensure(def.id, ctx)?;
                return Ok(rt.constructors.borrow()[def.id as usize]
                    .clone()
                    .map(Into::into)
                    .unwrap_or_default());
            }
            let object = frame_bindings(ctx, &rt, doc, this)?.global;
            object.get(JsString::from(name), ctx)
        });
        proto.insert_property(
            JsString::from(name),
            PropertyDescriptor::builder()
                .get(function(ctx, get, name, 0, false))
                .configurable(true)
                .enumerable(false)
                .build(),
        );
    }
}

const TRACK_TYPES: &[&str] = &[
    "VTTCue",
    "VTTRegion",
    "TextTrackCue",
    "TextTrackCueList",
    "TrackEvent",
];

fn tracks_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.tracks_api.borrow().clone() {
        return Ok(api);
    }
    let notify = NativeFunction::from_copy_closure(|_, args, ctx| {
        let owner = node_from_js(arg(args, 0), I::HTMLMediaElement, ctx)?;
        let track = node_from_js(arg(args, 1), I::HTMLTrackElement, ctx)?;
        let pending = arg(args, 2).to_boolean();
        with_cx(ctx, |cx| {
            catpaw_web::media_elements::track_loading(cx, owner, track, pending)
        });
        Ok(JsValue::undefined())
    });
    let notify = function(ctx, notify, "trackLoading", 3, false);
    let api = extension_call(ctx, include_str!("extensions/tracks.js"), &[notify.into()])?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    *rt.tracks_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

pub(crate) fn track_call(ctx: &mut Context, key: &str, args: &[JsValue]) -> JsResult<JsValue> {
    tracks_api(ctx)?
        .get(JsString::from(key), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), args, ctx)
}

fn caret_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.caret_api.borrow().clone() {
        return Ok(api);
    }
    let hit = NativeFunction::from_copy_closure(|_, args, ctx| {
        let doc = node_from_js(arg(args, 0), I::Document, ctx)?;
        let x = arg(args, 1).to_number(ctx)?;
        let y = arg(args, 2).to_number(ctx)?;
        if !x.is_finite() || !y.is_finite() {
            return Err(type_error("Expected finite coordinates"));
        }
        let roots = sequence_from_js(arg(args, 3), ctx, |item, ctx| {
            node_from_js(item, I::ShadowRoot, ctx)
        })?;
        let rt = runtime(ctx);
        let Some((node, offset)) =
            catpaw_web::caret_position(&rt.page, doc, x as f32, y as f32, &roots)
        else {
            return Ok(JsValue::null());
        };
        Ok(JsArray::from_iter([rt.wrap_node(node, ctx), JsValue::from(offset)], ctx).into())
    });
    let bounds = NativeFunction::from_copy_closure(|_, args, ctx| {
        let node = node_from_js(arg(args, 0), I::Element, ctx)?;
        let offset = arg(args, 1).to_u32(ctx)?;
        let rt = runtime(ctx);
        if let Some(id) = catpaw_web::control_caret_rect(&rt.page, node, offset) {
            rt.wrap_object(id, ctx)
        } else {
            Ok(JsValue::null())
        }
    });
    let args = [
        function(ctx, hit, "caretAt", 4, false).into(),
        function(ctx, bounds, "controlCaretRect", 2, false).into(),
    ];
    let api = extension_call(ctx, include_str!("extensions/caret.js"), &args)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    *rt.caret_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

fn highlight_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.highlight_api.borrow().clone() {
        return Ok(api);
    }
    let host = NativeFunction::from_copy_closure(|_, args, ctx| {
        let rt = runtime(ctx);
        let range = |v: &JsValue, ctx: &mut Context| object_from_js(v, I::AbstractRange, ctx);
        match string_from_js(arg(args, 0), ctx)?.as_str() {
            "check" => {
                range(arg(args, 1), ctx)?;
            }
            "update" => {
                let entries = sequence_from_js(arg(args, 1), ctx, |v, ctx| {
                    let row = v
                        .as_object()
                        .ok_or_else(|| type_error("Invalid highlight registration"))?;
                    let name = string_from_js(&row.get(0u32, ctx)?, ctx)?;
                    let priority = row.get(1u32, ctx)?.to_i32(ctx)?;
                    let ranges = sequence_from_js(&row.get(2u32, ctx)?, ctx, range)?;
                    Ok(catpaw_web::Highlight {
                        name,
                        priority,
                        ranges,
                    })
                })?;
                catpaw_web::update_highlights(&rt.page, entries);
            }
            "hit" => {
                let id = range(arg(args, 1), ctx)?;
                let x = arg(args, 2).to_number(ctx)? as f32;
                let y = arg(args, 3).to_number(ctx)? as f32;
                return Ok(catpaw_web::highlight_hit(&rt.page, id, x, y).into());
            }
            _ => return Err(type_error("Unknown highlight operation")),
        }
        Ok(JsValue::undefined())
    });
    let args = [function(ctx, host, "highlights", 4, false).into()];
    let api = extension_call(ctx, include_str!("extensions/highlights.js"), &args)?
        .as_object()
        .ok_or_else(|| type_error("Missing highlight API"))?;
    *rt.highlight_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

pub(crate) fn navigation_ready(rt: &Runtime) -> bool {
    rt.builtins.borrow().contains_key(navigation::CACHE)
}

pub(crate) fn view_call(ctx: &mut Context, key: &str, args: &[JsValue]) -> JsResult<JsValue> {
    let api = if key.starts_with("history") {
        navigation::api(ctx)?
    } else {
        view_api(ctx)?
    };
    api.get(JsString::from(key), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), args, ctx)
}

fn view_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.view_api.borrow().clone() {
        return Ok(api);
    }
    let host = NativeFunction::from_copy_closure(|_, args, ctx| {
        use catpaw_web::view_transitions;
        let op = string_from_js(arg(args, 0), ctx)?;
        if op == "activation" {
            let source = runtime(ctx).page.navigation_source.borrow().clone();
            let Some((previous, kind)) = source else {
                return Ok(JsValue::null());
            };
            return Ok(JsArray::from_iter(
                [
                    JsValue::from(JsString::from(previous.as_str())),
                    JsValue::from(JsString::from(kind)),
                ],
                ctx,
            )
            .into());
        }
        let root = node_from_js(arg(args, 1), I::Element, ctx)?;
        let page = &runtime(ctx).page;
        match op.as_str() {
            "types" => {
                let types = sequence_from_js(arg(args, 2), ctx, string_from_js)?;
                view_transitions::set_types(page, root, Some(types));
            }
            "valid" => return Ok(view_transitions::valid_scope(page, root).into()),
            "obscured" => return Ok(view_transitions::obscured(page, root).into()),
            "capture" => return Ok(view_transitions::capture(page, root).into()),
            "play" => {
                return Ok(view_transitions::play(page, root, arg(args, 2).to_number(ctx)?).into());
            }
            "clear" => view_transitions::clear(page, root),
            _ => return Err(type_error("Unknown transition operation")),
        }
        Ok(JsValue::undefined())
    });
    let args = [function(ctx, host, "viewTransition", 3, false).into()];
    let api = extension_call(ctx, include_str!("extensions/view-transitions.js"), &args)?
        .as_object()
        .ok_or_else(|| type_error("Missing view transition API"))?;
    *rt.view_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

fn motion_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.motion_api.borrow().clone() {
        return Ok(api);
    }
    let read = NativeFunction::from_copy_closure(|_, _, ctx| {
        let rt = runtime(ctx);
        let all = catpaw_web::animation_info(&rt.page);
        let mut rows = Vec::<JsValue>::with_capacity(all.len());
        for a in all {
            let target = rt.wrap_node(a.node, ctx);
            let mut steps = Vec::<JsValue>::new();
            for (offset, easing, css) in a.keyframes {
                let values = [
                    JsValue::from(offset),
                    JsString::from(easing.as_str()).into(),
                    JsString::from(css.as_str()).into(),
                ];
                steps.push(JsArray::from_iter(values, ctx).into());
            }
            let data = [
                target,
                (a.slot as u32).into(),
                a.transition.into(),
                JsString::from(a.name.as_str()).into(),
                a.start_ms.into(),
                a.duration_ms.into(),
                a.delay_ms.into(),
                a.iterations.into(),
                a.paused_at.map(JsValue::from).unwrap_or_else(JsValue::null),
                JsString::from(a.direction.as_str()).into(),
                JsString::from(a.fill.as_str()).into(),
                JsString::from(a.easing.as_str()).into(),
                a.script_id.map(JsValue::from).unwrap_or_else(JsValue::null),
                JsArray::from_iter(steps, ctx).into(),
            ];
            rows.push(JsArray::from_iter(data, ctx).into());
        }
        Ok(JsArray::from_iter(rows, ctx).into())
    });
    let update = NativeFunction::from_copy_closure(|_, args, ctx| {
        let node = node_from_js(arg(args, 0), I::Element, ctx)?;
        let slot = arg(args, 1).to_u32(ctx)? as usize;
        let time = if arg(args, 3).is_null() {
            None
        } else {
            Some(arg(args, 3).to_number(ctx)?)
        };
        Ok(catpaw_web::control_animation(
            &runtime(ctx).page,
            node,
            slot,
            arg(args, 2).to_boolean(),
            time,
            arg(args, 4).to_boolean(),
            arg(args, 5).to_boolean(),
        )
        .into())
    });
    let clock =
        NativeFunction::from_copy_closure(|_, _, ctx| Ok(runtime(ctx).page.clock.peek().into()));
    let create = NativeFunction::from_copy_closure(|_, args, ctx| {
        let node = node_from_js(arg(args, 0), I::Element, ctx)?;
        let id = arg(args, 1).to_u32(ctx)?;
        let frames = sequence_from_js(arg(args, 2), ctx, |pair, ctx| {
            let row = pair
                .as_object()
                .ok_or_else(|| type_error("Invalid keyframe"))?;
            let offset = row.get(0, ctx)?.to_number(ctx)?;
            if !(0. ..=1.).contains(&offset) {
                return Err(type_error("Keyframe offset must be between zero and one"));
            }
            let text = string_from_js(&row.get(1, ctx)?, ctx)?;
            Ok((offset as f32, text))
        })?;
        let timing = string_from_js(arg(args, 3), ctx)?;
        Ok(catpaw_web::add_effect(
            &runtime(ctx).page,
            node,
            id,
            frames,
            &timing,
            arg(args, 4).to_boolean(),
        )
        .into())
    });
    let event_fields = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::Event, ctx)?;
        let data = runtime(ctx)
            .page
            .try_with(id, |event: &mut catpaw_web::events::Event| {
                match &event.data {
                    catpaw_web::events::EventData::Motion {
                        transition,
                        name,
                        pseudo,
                        elapsed,
                    } => Some([
                        JsValue::from(*transition),
                        JsString::from(name.as_str()).into(),
                        JsString::from(pseudo.as_str()).into(),
                        JsValue::from(*elapsed),
                    ]),
                    _ => None,
                }
            })
            .flatten()
            .ok_or_else(illegal_invocation)?;
        Ok(JsArray::from_iter(data, ctx).into())
    });
    rt.ensure(I::Event, ctx)?;
    let base = rt.constructors.borrow()[I::Event as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    let sampler = NativeFunction::from_copy_closure(|_, args, ctx| {
        let value = arg(args, 0);
        let callback = if value.is_null() {
            None
        } else {
            Some(callback_from_js(value, CallbackKind::Function, ctx)?)
        };
        catpaw_web::event_loop::set_timeline_sampler(&runtime(ctx).page, callback);
        Ok(JsValue::undefined())
    });
    let args = [
        function(ctx, read, "effects", 0, false).into(),
        function(ctx, update, "seek", 5, false).into(),
        function(ctx, clock, "clock", 0, false).into(),
        function(ctx, create, "create", 5, false).into(),
        function(ctx, event_fields, "eventFields", 1, false).into(),
        base.into(),
        function(ctx, sampler, "installSampler", 1, false).into(),
    ];
    let api = extension_call(ctx, include_str!("extensions/motion.js"), &args)?
        .as_object()
        .ok_or_else(|| type_error("Missing animation API"))?;
    *rt.motion_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

fn stream_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.stream_api.borrow().clone() {
        return Ok(api);
    }
    rt.ensure(I::ReadableStream, ctx)?;
    let native = rt.constructors.borrow()[I::ReadableStream as usize]
        .clone()
        .ok_or_else(|| type_error("Missing native stream constructor"))?;
    // Load the private CommonJS export only on first use in this realm.
    let api = extension_call(
        ctx,
        concat!(
            "((native) => { const api = {}; (function(exports,module,define){\n",
            include_str!("extensions/web-streams/ponyfill.js"),
            "\n})(api,{},undefined); return (",
            include_str!("extensions/stream-bridge.js"),
            ")(native,api); })"
        ),
        &[native.into()],
    )?
    .as_object()
    .ok_or_else(|| type_error("Missing stream API"))?;
    *rt.stream_api.borrow_mut() = Some(api.clone());
    Ok(api)
}

fn stream_call(key: &str, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    stream_api(ctx)?
        .get(JsString::from(key), ctx)?
        .as_callable()
        .ok_or_else(|| type_error("Invalid stream adapter"))?
        .call(&JsValue::undefined(), args, ctx)
}

pub fn imported_readable(v: &JsValue, ctx: &mut Context) -> JsResult<Option<ObjectId>> {
    if !v.is_object() || runtime(ctx).stream_api.borrow().is_none() {
        return Ok(None);
    }
    let native = stream_call("fromJS", std::slice::from_ref(v), ctx)?;
    if native.is_undefined() {
        return Ok(None);
    }
    object_from_js(&native, I::ReadableStream, ctx).map(Some)
}

pub fn body_stream(v: JsValue, used: bool, ctx: &mut Context) -> JsResult<JsValue> {
    if v.is_null_or_undefined() {
        return Ok(v);
    }
    stream_call("wrap", &[v, used.into()], ctx)
}

fn existing_stream(id: ObjectId, ctx: &mut Context) -> JsResult<Option<JsValue>> {
    if runtime(ctx).stream_api.borrow().is_none() {
        return Ok(None);
    }
    let stream = with_cx(ctx, |cx| catpaw_web::existing_body_stream(cx, id))
        .map_err(|e| exception_to_js(e, ctx))?;
    stream
        .map(|stream| runtime(ctx).wrap_object(stream, ctx))
        .transpose()
}

pub fn body_used(id: ObjectId, ctx: &mut Context) -> JsResult<bool> {
    use catpaw_web::{Web, generated::BodyImpl};
    if with_cx(ctx, |cx| Web::body_used(cx, id)).map_err(|e| exception_to_js(e, ctx))? {
        return Ok(true);
    }
    let Some(stream) = existing_stream(id, ctx)? else {
        return Ok(false);
    };
    Ok(stream_call("disturbed", &[stream], ctx)?.to_boolean())
}

/// Acquire the script-facing reader synchronously. Reading and teeing the
/// original Rust source directly would bypass locks or queued BYOB data.
pub fn reserve_body(id: ObjectId, ctx: &mut Context) -> JsResult<()> {
    let Some(stream) = existing_stream(id, ctx)? else {
        return Ok(());
    };
    let reserved = stream_call("reserve", &[stream], ctx)?;
    if !reserved.is_undefined() {
        let native = object_from_js(&reserved, I::ReadableStream, ctx)?;
        with_cx(ctx, |cx| catpaw_web::set_body_stream(cx, id, native))
            .map_err(|e| exception_to_js(e, ctx))?;
    }
    Ok(())
}

/// Preserve a script-visible request body until all options are valid.
/// A successful move locks that stream and exposes a distinct destination.
pub fn make_request(
    input: catpaw_web::generated::RequestOrString,
    init: catpaw_web::generated::RequestInit,
    ctx: &mut Context,
) -> JsResult<ObjectId> {
    use catpaw_web::{
        Web,
        generated::{RequestImpl, RequestOrString},
    };
    let source = match &input {
        RequestOrString::Request(id) if init.body.is_none() => existing_stream(*id, ctx)?,
        _ => None,
    };
    if let Some(stream) = &source {
        stream_call("check", std::slice::from_ref(stream), ctx)?;
    }
    let id = with_cx(ctx, |cx| <Web as RequestImpl>::constructor(cx, input, init))
        .map_err(|e| exception_to_js(e, ctx))?;
    if let Some(stream) = source {
        let moved = stream_call("move", &[stream], ctx)?;
        if !moved.is_undefined() {
            let native = object_from_js(&moved, I::ReadableStream, ctx)?;
            with_cx(ctx, |cx| catpaw_web::set_body_stream(cx, id, native))
                .map_err(|e| exception_to_js(e, ctx))?;
        }
    }
    Ok(id)
}

/// Web IDL converts argument and validation errors to rejected promises
/// for promise-returning operations.
pub fn fetch(args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::{
        Web,
        generated::{RequestInit, RequestOrString, WindowOrWorkerGlobalScopeImpl},
    };
    let result = (|| {
        require_args(args, 1, "fetch")?;
        let mut input = RequestOrString::from_js(arg(args, 0), ctx)?;
        let mut init = RequestInit::from_js(arg(args, 1), ctx)?;
        if matches!(input, RequestOrString::Request(_))
            && init.body.is_none()
            && runtime(ctx).stream_api.borrow().is_some()
        {
            input = RequestOrString::Request(make_request(input, init, ctx)?);
            init = RequestInit::from_js(&JsValue::undefined(), ctx)?;
        }
        let result = with_cx(ctx, |cx| Web::fetch(cx, input, init));
        ret(result, ctx)
    })();
    match result {
        Err(e) if e.as_engine().is_none() => Ok(JsPromise::reject(e, ctx)?.into()),
        other => other,
    }
}

pub fn clone_body(
    id: ObjectId,
    ctx: &mut Context,
    clone: fn(&mut Cx<'_>, ObjectId) -> Fallible<ObjectId>,
) -> JsResult<JsValue> {
    if let Some(stream) = existing_stream(id, ctx)?
        && let Some(branches) = stream_call("tee", &[stream], ctx)?.as_object()
    {
        let first = object_from_js(&branches.get(0, ctx)?, I::ReadableStream, ctx)?;
        let second = object_from_js(&branches.get(1, ctx)?, I::ReadableStream, ctx)?;
        let result = with_cx(ctx, |cx| catpaw_web::clone_with_tee(cx, id, first, second));
        return ret(result, ctx);
    }
    let result = with_cx(ctx, |cx| clone(cx, id));
    ret(result, ctx)
}

pub fn consume_body(
    id: ObjectId,
    ctx: &mut Context,
    consume: fn(&mut Cx<'_>, ObjectId) -> Fallible<PromiseRef>,
) -> JsResult<JsValue> {
    if let Err(error) = reserve_body(id, ctx) {
        if error.as_engine().is_some() {
            return Err(error);
        }
        return Ok(JsPromise::reject(error, ctx)?.into());
    }
    let result = with_cx(ctx, |cx| consume(cx, id));
    ret(result, ctx)
}

fn string_list_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.string_lists.borrow().clone() {
        return Ok(api);
    }
    let api = ctx
        .eval(boa_engine::Source::from_bytes(include_str!(
            "extensions/string-list.js"
        )))?
        .as_object()
        .ok_or_else(|| type_error("Missing DOMStringList"))?;
    rt.string_lists.replace(Some(api.clone()));
    Ok(api)
}

pub(crate) fn position_changed(ctx: &mut Context) -> JsResult<()> {
    let api = runtime(ctx).storage_manager.borrow().clone();
    if let Some(api) = api
        && let Some(notify) = api.get(js_string!("positionChanged"), ctx)?.as_callable()
    {
        notify.call(&JsValue::undefined(), &[], ctx)?;
    }
    Ok(())
}

fn storage_manager_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(value) = rt.storage_manager.borrow().clone() {
        return Ok(value);
    }
    let native = NativeFunction::from_copy_closure(|_, _, ctx| {
        let Some((usage, quota)) = runtime(ctx).page.storage_estimate() else {
            return Ok(JsValue::null());
        };
        Ok(boa_engine::object::builtins::JsArray::from_iter(
            [JsValue::from(usage as f64), JsValue::from(quota as f64)],
            ctx,
        )
        .into())
    });
    let measure = function(ctx, native, "measure", 0, false);
    let access = NativeFunction::from_copy_closure(|_, args, ctx| {
        let rt = runtime(ctx);
        let Some((permissions, origin)) = rt
            .page
            .config
            .permissions
            .as_ref()
            .zip(rt.page.storage_origin())
        else {
            return Ok(JsValue::null());
        };
        if !rt.page.storage_api_available() || rt.page.config.sandbox_origin {
            return Ok(JsValue::null());
        }
        let op = arg(args, 0)
            .as_string()
            .map(|s| s.to_std_string_lossy())
            .unwrap_or_default();
        let value = arg(args, 1)
            .as_string()
            .map(|s| s.to_std_string_lossy())
            .unwrap_or_default();
        match op.as_str() {
            "state" => Ok(JsString::from(permissions.state(origin, &value)).into()),
            "read" => Ok(permissions
                .read_text(origin)
                .map(|s| JsString::from(s.as_str()).into())
                .unwrap_or_else(JsValue::null)),
            "write" => Ok(JsValue::from(permissions.write_text(origin, value))),
            "position" => Ok(match permissions.position(origin) {
                Some(point) => {
                    boa_engine::object::builtins::JsArray::from_iter(point.map(JsValue::from), ctx)
                        .into()
                }
                None => JsValue::null(),
            }),
            _ => Ok(JsValue::null()),
        }
    });
    let access = function(ctx, access, "access", 2, false);
    let api = extension_call(
        ctx,
        include_str!("extensions/storage.js"),
        &[
            measure.into(),
            (rt.realm.get() == Realm::Window).into(),
            access.into(),
            rt.page.config.permissions.is_some().into(),
        ],
    )?
    .as_object()
    .ok_or_else(|| type_error("Missing storage manager"))?;
    rt.storage_manager.replace(Some(api.clone()));
    Ok(api)
}

fn service_api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(value) = rt.service.borrow().clone() {
        return Ok(value);
    }
    let create = NativeFunction::from_copy_closure(|_, args, ctx| {
        let script = string_from_js(arg(args, 0), ctx)?;
        let scope = string_from_js(arg(args, 1), ctx)?;
        let options = catpaw_web::generated::WorkerOptions::from_js(arg(args, 2), ctx)?;
        let id = with_cx(ctx, |cx| {
            catpaw_web::workers::register_service(cx, &script, &scope, options)
        })
        .map_err(|e| exception_to_js(e, ctx))?;
        runtime(ctx).wrap_object(id, ctx)
    });
    let ctor = function(ctx, create, "register", 3, false);
    let resource = NativeFunction::from_copy_closure(|_, args, ctx| {
        let f = arg(args, 0);
        let callback = if f.is_null_or_undefined() {
            None
        } else {
            Some(callback_from_js(f, CallbackKind::Function, ctx)?)
        };
        runtime(ctx).page.workers.set_resource_hook(callback);
        Ok(JsValue::undefined())
    });
    let resource = function(ctx, resource, "setResourceHook", 1, false);
    let script_input = NativeFunction::from_copy_closure(|_, args, ctx| {
        let text = trusted_types::sink(
            arg(args, 0),
            2,
            "ServiceWorkerContainer register",
            false,
            ctx,
        )?;
        Ok(JsString::from(text).into())
    });
    let script_input = function(ctx, script_input, "scriptInput", 1, false);
    let api = extension_call(
        ctx,
        include_str!("extensions/service-client.js"),
        &[ctor.into(), resource.into(), script_input.into()],
    )?
    .as_object()
    .ok_or_else(|| type_error("Missing service interfaces"))?;
    *rt.service.borrow_mut() = Some(api.clone());
    Ok(api)
}

/// Extract from actual platform objects without invoking author-defined
/// URL getters, string coercion or property traps.
fn read_origin(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::generated::URLImpl;
    let value = arg(args, 0);
    let rt = runtime(ctx);
    let url = if let Some(text) = value.as_string() {
        url::Url::parse(&text.to_std_string_lossy()).ok()
    } else if value
        .as_object()
        .is_some_and(|obj| JsObject::equals(&obj, &ctx.global_object()))
    {
        Some(rt.page.url.borrow().clone())
    } else {
        match value.as_object().and_then(|obj| rt.native_of(&obj, ctx)) {
            Some(Native::Object(id, I::URL)) => {
                let href = with_cx(ctx, |cx| catpaw_web::Web::href(cx, id))
                    .map_err(|e| exception_to_js(e, ctx))?;
                url::Url::parse(&href).ok()
            }
            Some(Native::Node(id, _)) => {
                let href = {
                    let dom = rt.page.dom.borrow();
                    dom.element(id).and_then(|el| {
                        if (el.is_html() && matches!(&*el.name.local, "a" | "area"))
                            || (el.name.ns == catpaw_dom::ns!(svg) && &*el.name.local == "a")
                        {
                            el.attr("href")
                                .or_else(|| {
                                    el.attrs
                                        .iter()
                                        .find(|a| {
                                            a.name.ns == catpaw_dom::ns!(xlink)
                                                && &*a.name.local == "href"
                                        })
                                        .map(|a| a.value.as_str())
                                })
                                .map(str::to_owned)
                        } else {
                            None
                        }
                    })
                };
                href.and_then(|s| rt.page.resolve_url(&s))
            }
            _ => None,
        }
    }
    .ok_or_else(|| type_error("Cannot extract an origin from this value"))?;
    let keys = match catpaw_web::origin_keys(&url) {
        Some((origin, site)) => [
            JsValue::from(JsString::from(origin)),
            JsValue::from(JsString::from(site)),
        ],
        None => [JsValue::null(), JsValue::null()],
    };
    Ok(JsArray::from_iter(keys, ctx).into())
}

const CSS_GROUPS: &[&str] = &[
    "CSSImportRule",
    "CSSPageRule",
    "CSSKeyframesRule",
    "CSSPropertyRule",
    "CSSViewTransitionRule",
    "CSSPositionTryRule",
    "CSSPositionTryDescriptors",
    "CSSKeyframeRule",
    "CSSCounterStyleRule",
    "CSSConditionRule",
    "CSSMediaRule",
    "CSSSupportsRule",
    "CSSContainerRule",
    "CSSLayerBlockRule",
    "CSSScopeRule",
    "CSSStartingStyleRule",
];

fn group_class(ctx: &mut Context, name: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(ctor) = rt.builtins.borrow().get(name).cloned() {
        return Ok(ctor);
    }
    rt.ensure(I::CSSGroupingRule, ctx)?;
    let base = rt.constructors.borrow()[I::CSSGroupingRule as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    let read = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::CSSGroupingRule, ctx)?;
        if let Some(end) = args.get(1) {
            let result = with_cx(ctx, |cx| {
                catpaw_web::cssom::scope_bound(cx, id, end.to_boolean())
            });
            return ret(result, ctx);
        }
        let result = with_cx(ctx, |cx| catpaw_web::cssom::condition_text(cx, id));
        ret(result, ctx)
    });
    let read = function(ctx, read, "conditionText", 1, false);
    let media = NativeFunction::from_copy_closure(|_, args, ctx| {
        let value = arg(args, 0);
        let id = object_from_js(value, I::CSSGroupingRule, ctx)?;
        if let Some(existing) = cached(value, "media", ctx) {
            return Ok(existing);
        }
        let result = with_cx(ctx, |cx| catpaw_web::cssom::rule_media(cx, id));
        let obj = ret(result, ctx)?;
        cache(value, "media", &obj, ctx);
        Ok(obj)
    });
    let media = function(ctx, media, "media", 1, false);
    let counter = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::CSSRule, ctx)?;
        let key = string_from_js(arg(args, 1), ctx)?;
        let value = args.get(2).map(|v| string_from_js(v, ctx)).transpose()?;
        let result = with_cx(ctx, |cx| {
            catpaw_web::cssom::counter_descriptor(cx, id, &key, value.as_deref())
        });
        ret(result, ctx)
    });
    let counter = function(ctx, counter, "counterDescriptor", 2, false);
    let property = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::CSSRule, ctx)?;
        let key = string_from_js(arg(args, 1), ctx)?;
        let result = with_cx(ctx, |cx| {
            catpaw_web::cssom::property_descriptor(cx, id, &key)
        });
        ret(result, ctx)
    });
    let property = function(ctx, property, "propertyDescriptor", 2, false);
    let keyframe = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::CSSRule, ctx)?;
        let op = string_from_js(arg(args, 1), ctx)?;
        let value = args.get(2).map(|v| string_from_js(v, ctx)).transpose()?;
        let result = with_cx(ctx, |cx| {
            catpaw_web::cssom::keyframe_operation(cx, id, &op, value)
        });
        ret(result, ctx)
    });
    let keyframe = function(ctx, keyframe, "keyframe", 2, false);
    let rule = rt.constructors.borrow()[I::CSSRule as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    rt.ensure(I::CSSStyleDeclaration, ctx)?;
    let declaration = rt.constructors.borrow()[I::CSSStyleDeclaration as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    let import = NativeFunction::from_copy_closure(|_, args, ctx| {
        let value = arg(args, 0);
        let id = object_from_js(value, I::CSSRule, ctx)?;
        let key = string_from_js(arg(args, 1), ctx)?;
        if key == "media"
            && let Some(old) = cached(value, "media", ctx)
        {
            return Ok(old);
        }
        let result = with_cx(ctx, |cx| catpaw_web::cssom::import_property(cx, id, &key));
        let output = ret(result, ctx)?;
        if key == "media" {
            cache(value, "media", &output, ctx);
        }
        Ok(output)
    });
    let import = function(ctx, import, "importProperty", 2, false);
    let classes = extension_call(
        ctx,
        include_str!("extensions/css-rules.js"),
        &[
            base.into(),
            read.into(),
            media.into(),
            rule.into(),
            counter.into(),
            keyframe.into(),
            property.into(),
            declaration.into(),
            import.into(),
        ],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for &key in CSS_GROUPS {
        let ctor = classes.get(JsString::from(key), ctx)?;
        rt.builtins.borrow_mut().insert(key, ctor);
    }
    let ctor = rt
        .builtins
        .borrow()
        .get(name)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(ctor)
}

/// Access the private canvas transfer slots without publishing a helper
/// to page script. Loading the clone codec alone does not load canvas.
pub(crate) fn geometry_codec(ctx: &mut Context) -> JsValue {
    typed::geometry_codec(ctx)
}

pub(crate) fn files_codec(ctx: &mut Context) -> JsValue {
    let helper = NativeFunction::from_copy_closure(|_, args, ctx| {
        let data = arg(args, 0);
        if let Ok(list) = object_from_js(data, I::FileList, ctx) {
            let ids = with_cx(ctx, |cx| catpaw_web::snapshot_files(cx, list))
                .map_err(|e| exception_to_js(e, ctx))?;
            return Value::Array(ids.into_iter().map(Value::Object).collect()).into_js(ctx);
        }
        let files = sequence_from_js(data, ctx, |v, ctx| object_from_js(v, I::File, ctx))?;
        let list = with_cx(ctx, |cx| catpaw_web::cloned_file_list(cx, files));
        runtime(ctx).wrap_object(list, ctx)
    });
    helper.to_js_function(ctx.realm()).into()
}

pub(crate) fn canvas_codec(ctx: &mut Context) -> JsValue {
    let helper = NativeFunction::from_copy_closure(|_, args, ctx| {
        let rt = runtime(ctx);
        match arg(args, 0)
            .as_string()
            .map(|s| s.to_std_string_escaped())
            .as_deref()
        {
            Some("pixels") => {
                use catpaw_web::{Web, generated::ImageDataImpl};
                let image = arg(args, 1);
                let Ok(id) = this_object(image, I::ImageData, ctx) else {
                    return Ok(JsValue::undefined());
                };
                let (w, h, space, format) = with_cx(ctx, |cx| -> catpaw_js::Fallible<_> {
                    Ok((
                        Web::width(cx, id)?,
                        Web::height(cx, id)?,
                        Web::color_space(cx, id)?,
                        catpaw_web::canvas::image_format(cx, id)?,
                    ))
                })
                .map_err(|e| exception_to_js(e, ctx))?;
                let data = image_data_getter(image, &[], ctx)?;
                return Ok(JsArray::from_iter(
                    [
                        data,
                        JsValue::from(w),
                        JsValue::from(h),
                        JsString::from(space.as_str()).into(),
                        JsString::from(format.as_str()).into(),
                    ],
                    ctx,
                )
                .into());
            }
            Some("image") => {
                rt.ensure(I::ImageData, ctx)?;
                let ctor = rt.constructors.borrow()[I::ImageData as usize]
                    .clone()
                    .ok_or_else(illegal_invocation)?;
                return ctor.construct(&args[1..], None, ctx).map(JsValue::from);
            }
            _ => (),
        }
        if !rt.builtins.borrow().contains_key("canvasTransfer") {
            ctx.global_object()
                .get(js_string!("OffscreenCanvas"), ctx)?;
        }
        let transfer = rt
            .builtins
            .borrow()
            .get("canvasTransfer")
            .and_then(|v| v.as_callable())
            .ok_or_else(|| type_error("Canvas transport unavailable"))?;
        transfer.call(&JsValue::undefined(), args, ctx)
    });
    helper.to_js_function(ctx.realm()).into()
}

fn transfer_class(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(value) = rt.builtins.borrow().get(key).cloned() {
        return Ok(value);
    }
    let update = NativeFunction::from_copy_closure(|_, args, ctx| {
        let target = this_object(arg(args, 0), I::DataTransfer, ctx)?;
        let files = if args.len() > 1 {
            Some(sequence_from_js(&args[1], ctx, |v, ctx| {
                object_from_js(v, I::File, ctx)
            })?)
        } else {
            None
        };
        ret(
            with_cx(ctx, |cx| {
                catpaw_web::change_transfer_files(cx, target, files)
            }),
            ctx,
        )
    });
    let update = function(ctx, update, "changeFiles", 2, false);
    let api = extension_call(
        ctx,
        include_str!("extensions/transfer-items.js"),
        &[update.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for field in ["DataTransferItem", "DataTransferItemList", "list"] {
        let v = api.get(JsString::from(field), ctx)?;
        rt.builtins.borrow_mut().insert(
            if field == "list" {
                "[[transferItems]]"
            } else {
                field
            },
            v,
        );
    }
    Ok(rt.builtins.borrow().get(key).cloned().unwrap_or_default())
}

const EXTRA_EVENTS: &[&str] = &[
    "CompositionEvent",
    "TextEvent",
    "DeviceMotionEvent",
    "DeviceOrientationEvent",
    "GamepadEvent",
];

fn extra_event_class(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(value) = rt.builtins.borrow().get(key).cloned() {
        return Ok(value);
    }
    rt.ensure(I::UIEvent, ctx)?;
    let constructor = |id: I| {
        rt.constructors.borrow()[id as usize]
            .clone()
            .ok_or_else(illegal_invocation)
    };
    let base = constructor(I::Event)?;
    let ui = constructor(I::UIEvent)?;
    let active = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::Event, ctx)?;
        Ok(runtime(ctx)
            .page
            .try_with::<catpaw_web::events::Event, _>(id, |e| e.dispatching)
            .unwrap_or(false)
            .into())
    });
    let active = function(ctx, active, "dispatching", 1, false);
    let classes = extension_call(
        ctx,
        include_str!("extensions/extra-events.js"),
        &[base.into(), ui.into(), active.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for &name in EXTRA_EVENTS {
        let value = classes.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().insert(name, value);
    }
    Ok(rt.builtins.borrow().get(key).cloned().unwrap_or_default())
}

fn lifecycle_class(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(cached) = rt.builtins.borrow().get(key).cloned() {
        return Ok(cached);
    }
    let access = NativeFunction::from_copy_closure(|_, args, ctx| {
        use catpaw_web::events::{Event, EventData};
        let event = this_object(arg(args, 0), I::Event, ctx)?;
        let operation = arg(args, 1)
            .as_string()
            .ok_or_else(illegal_invocation)?
            .to_std_string_lossy();
        let value = arg(args, 2).as_string().map(|s| s.to_std_string_lossy());
        runtime(ctx)
            .page
            .try_with(event, |event: &mut Event| {
                match (&mut event.data, operation.as_str()) {
                    (EventData::BeforeUnload(text), "get") => {
                        Some(JsValue::from(JsString::from(text.as_str())))
                    }
                    (EventData::BeforeUnload(text), "set") => {
                        *text = value.unwrap_or_default();
                        Some(JsValue::undefined())
                    }
                    (EventData::ContentVisibility(skipped), "skipped") => {
                        Some(JsValue::from(*skipped))
                    }
                    (EventData::PageTransition { persisted }, "persisted") => {
                        Some(JsValue::from(*persisted))
                    }
                    _ => None,
                }
            })
            .flatten()
            .ok_or_else(illegal_invocation)
    });
    let access = function(ctx, access, "access", 2, false);
    let props = extension_call(
        ctx,
        include_str!("extensions/lifecycle.js"),
        &[access.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for name in [
        "BeforeUnloadEvent",
        "PageTransitionEvent",
        "ContentVisibilityAutoStateChangeEvent",
    ] {
        let ctor = props.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().insert(name, ctor);
    }
    Ok(rt.builtins.borrow().get(key).cloned().unwrap_or_default())
}

const BAR_PROPERTIES: &[&str] = &[
    "BarProp",
    "locationbar",
    "menubar",
    "personalbar",
    "scrollbars",
    "statusbar",
    "toolbar",
];

fn is_math_element(rt: &Runtime, id: NodeId) -> bool {
    rt.page
        .dom
        .borrow()
        .element(id)
        .is_some_and(|el| &*el.name.ns == "http://www.w3.org/1998/Math/MathML")
}

fn is_math_link(rt: &Runtime, id: NodeId) -> bool {
    rt.page
        .dom
        .borrow()
        .element(id)
        .is_some_and(|e| e.name.ns == catpaw_dom::ns!(mathml) && &*e.name.local == "a")
}

fn math_link_class(ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    const KEY: &str = "intrinsic:MathMLAnchorElement";
    if let Some(class) = rt.builtins.borrow().get(KEY).cloned() {
        return Ok(class);
    }
    let base = math_element_class(ctx)?;
    let call = NativeFunction::from_copy_closure(|_, args, ctx| {
        use catpaw_web::{Web, generated::HyperlinkElementUtilsImpl as Parts, reflect};
        let id = this_node(arg(args, 0), I::Element, ctx)?;
        if !is_math_link(&runtime(ctx), id) {
            return Err(illegal_invocation());
        }
        let name = string_from_js(arg(args, 1), ctx)?;
        if let Some(input) = args.get(2) {
            let value = string_from_js(input, ctx)?;
            let result = with_cx(ctx, |cx| match name.as_str() {
                "href" | "target" => reflect::set_string(cx, id, &name, value),
                "protocol" => <Web as Parts>::set_protocol(cx, id, value),
                "username" => <Web as Parts>::set_username(cx, id, value),
                "password" => <Web as Parts>::set_password(cx, id, value),
                "host" => <Web as Parts>::set_host(cx, id, value),
                "hostname" => <Web as Parts>::set_hostname(cx, id, value),
                "port" => <Web as Parts>::set_port(cx, id, value),
                "pathname" => <Web as Parts>::set_pathname(cx, id, value),
                "search" => <Web as Parts>::set_search(cx, id, value),
                "hash" => <Web as Parts>::set_hash(cx, id, value),
                _ => Err(catpaw_js::Exception::type_error("Invalid link member")),
            });
            ret(result, ctx)
        } else {
            let result = with_cx(ctx, |cx| match name.as_str() {
                "href" => reflect::get_url(cx, id, "href"),
                "target" => reflect::get_string(cx, id, "target"),
                "origin" => <Web as Parts>::origin(cx, id),
                "protocol" => <Web as Parts>::protocol(cx, id),
                "username" => <Web as Parts>::username(cx, id),
                "password" => <Web as Parts>::password(cx, id),
                "host" => <Web as Parts>::host(cx, id),
                "hostname" => <Web as Parts>::hostname(cx, id),
                "port" => <Web as Parts>::port(cx, id),
                "pathname" => <Web as Parts>::pathname(cx, id),
                "search" => <Web as Parts>::search(cx, id),
                "hash" => <Web as Parts>::hash(cx, id),
                _ => Err(catpaw_js::Exception::type_error("Invalid link member")),
            });
            ret(result, ctx)
        }
    });
    let call = function(ctx, call, "mathLink", 2, false);
    let class = extension_call(
        ctx,
        include_str!("extensions/math-link.js"),
        &[base, call.into()],
    )?;
    rt.builtins.borrow_mut().insert(KEY, class.clone());
    Ok(class)
}

/// The shared Web IDL mixins also apply to foreign-content MathML. Keep
/// the intrinsic class separate from a script assignment to window.MathMLElement.
fn math_element_class(ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    const KEY: &str = "intrinsic:MathMLElement";
    if let Some(class) = rt.builtins.borrow().get(KEY).cloned() {
        return Ok(class);
    }
    rt.ensure(I::Element, ctx)?;
    let base = rt.constructors.borrow()[I::Element as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    let call = NativeFunction::from_copy_closure(|_, args, ctx| {
        use catpaw_web::{Web, generated as web};
        let owner = arg(args, 0);
        let id = this_node(owner, I::Element, ctx)?;
        if !is_math_element(&runtime(ctx), id) {
            return Err(illegal_invocation());
        }
        let op = string_from_js(arg(args, 1), ctx)?;
        match op.as_str() {
            "dataset" | "style" => {
                let name = if op == "dataset" { "dataset" } else { "style" };
                if let Some(value) = cached(owner, name, ctx) {
                    return Ok(value);
                }
                let value = if name == "dataset" {
                    let result = with_cx(ctx, |cx| {
                        <Web as web::HTMLOrSVGOrMathMLElementImpl>::dataset(cx, id)
                    });
                    ret(result, ctx)?
                } else {
                    let result = with_cx(ctx, |cx| {
                        <Web as web::ElementCSSInlineStyleImpl>::style(cx, id)
                    });
                    ret(result, ctx)?
                };
                cache(owner, name, &value, ctx);
                Ok(value)
            }
            "focus" => {
                let options = web::FocusOptions::from_js(arg(args, 2), ctx)?;
                let result = with_cx(ctx, |cx| {
                    <Web as web::HTMLOrSVGOrMathMLElementImpl>::focus(cx, id, options)
                });
                ret(result, ctx)
            }
            "blur" => {
                let result = with_cx(ctx, |cx| {
                    <Web as web::HTMLOrSVGOrMathMLElementImpl>::blur(cx, id)
                });
                ret(result, ctx)
            }
            "tabIndex" => {
                let result = with_cx(ctx, |cx| {
                    catpaw_web::reflect::get_long(cx, id, "tabindex", -1, "none")
                });
                ret(result, ctx)
            }
            _ => Err(illegal_invocation()),
        }
    });
    let call = function(ctx, call, "mathElement", 2, false);
    let class = extension_call(
        ctx,
        include_str!("extensions/math-element.js"),
        &[base.into(), call.into()],
    )?;
    rt.builtins.borrow_mut().insert(KEY, class.clone());
    crate::host::install_math_events(ctx, class.clone())?;
    Ok(class)
}

const IDLE_TYPES: &[&str] = &["IdleDeadline", "requestIdleCallback", "cancelIdleCallback"];

fn idle_api(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let host = NativeFunction::from_copy_closure(|_, args, ctx| {
        let page = runtime(ctx).page.clone();
        let op = string_from_js(arg(args, 0), ctx)?;
        match op.as_str() {
            "enqueue" => {
                let cb = callback_from_js(arg(args, 1), CallbackKind::Function, ctx)?;
                let timeout = arg(args, 2).to_u32(ctx)?;
                Ok(catpaw_web::idle::request(&page, cb, timeout).into())
            }
            "cancel" => {
                catpaw_web::idle::cancel(&page, arg(args, 1).to_u32(ctx)?);
                Ok(JsValue::undefined())
            }
            "remaining" => {
                let end = arg(args, 1).to_number(ctx)?;
                Ok(catpaw_web::idle::remaining(&page, end).into())
            }
            _ => Err(illegal_invocation()),
        }
    });
    let host = function(ctx, host, "idle", 3, false);
    let api = extension_call(ctx, include_str!("extensions/idle.js"), &[host.into()])?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let rt = runtime(ctx);
    for &name in IDLE_TYPES {
        let value = api.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().entry(name).or_insert(value);
    }
    let result = rt
        .builtins
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(result)
}

const TASK_TYPES: &[&str] = &[
    "Scheduler",
    "TaskController",
    "TaskSignal",
    "TaskPriorityChangeEvent",
];

fn scheduling_api(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let priority = NativeFunction::from_copy_closure(|_, args, ctx| {
        let target = event_target_from_js(arg(args, 0), ctx)?;
        let event = object_from_js(arg(args, 1), I::Event, ctx)?;
        runtime(ctx)
            .page
            .with::<catpaw_web::events::Event, _>(event, |e| e.trusted = true)
            .map_err(|e| exception_to_js(e, ctx))?;
        Ok(with_cx(ctx, |cx| catpaw_web::events::dispatch(cx, target, event)).into())
    });
    let emit = function(ctx, priority, "changePriority", 2, false);
    let api = extension_call(ctx, include_str!("extensions/scheduler.js"), &[emit.into()])?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let rt = runtime(ctx);
    for &name in TASK_TYPES.iter().chain(["scheduler"].iter()) {
        let value = api.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().entry(name).or_insert(value);
    }
    let value = rt
        .builtins
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(value)
}

const WEBGL_INTERFACES: &[&str] = &[
    "WebGLObject",
    "WebGLBuffer",
    "WebGLFramebuffer",
    "WebGLProgram",
    "WebGLRenderbuffer",
    "WebGLShader",
    "WebGLTexture",
    "WebGLUniformLocation",
    "WebGLActiveInfo",
    "WebGLShaderPrecisionFormat",
    "WebGLRenderingContext",
    "WebGLContextEvent",
    "WebGLQuery",
    "WebGLSampler",
    "WebGLSync",
    "WebGLTransformFeedback",
    "WebGLVertexArrayObject",
    "WebGL2RenderingContext",
];

/// One set of private brands per realm, independent of global lookup order.
fn extension_api(
    ctx: &mut Context,
    key: &'static str,
    make: impl FnOnce(&mut Context) -> JsResult<JsValue>,
) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get(key).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let api = make(ctx)?.as_object().ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(key, api.clone().into());
    Ok(api)
}

fn touch_api(ctx: &mut Context) -> JsResult<JsObject> {
    extension_api(ctx, "[[Touch]]", |ctx| {
        crate::host::extension(
            ctx,
            concat!(
                "((globalThis) => { globalThis.TouchEvent = (",
                include_str!("extensions/touch.js"),
                "); return globalThis; })({})"
            ),
        )
    })
}

fn intrinsic_constructor(ctx: &mut Context, iface: I) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    rt.ensure(iface, ctx)?;
    rt.constructors.borrow()[iface as usize]
        .clone()
        .map(Into::into)
        .ok_or_else(illegal_invocation)
}

fn window_events(ctx: &mut Context) -> JsResult<JsObject> {
    extension_api(ctx, "[[WindowEvents]]", |ctx| {
        let tracks = tracks_api(ctx)?;
        let validity = validation_api(ctx)?.get(js_string!("ValidityState"), ctx)?;
        let cue = tracks.get(js_string!("TextTrackCue"), ctx)?;
        let list = tracks.get(js_string!("TextTrackCueList"), ctx)?;
        let track = intrinsic_constructor(ctx, I::TextTrack)?;
        crate::host::window_events(ctx, cue, list, track, validity)
    })
}

const PARENT_HTML: &[&str] = &[
    "setHTML",
    "setHTMLUnsafe",
    "appendHTML",
    "appendHTMLUnsafe",
    "prependHTML",
    "prependHTMLUnsafe",
];
const CHILD_HTML: &[&str] = &[
    "beforeHTML",
    "beforeHTMLUnsafe",
    "afterHTML",
    "afterHTMLUnsafe",
    "replaceWithHTML",
    "replaceWithHTMLUnsafe",
];

fn positional_api(ctx: &mut Context) -> JsResult<JsObject> {
    extension_api(ctx, "[[Positional]]", |ctx| {
        let sinks = JsObject::with_null_proto();
        for iface in [I::Element, I::ShadowRoot, I::CharacterData] {
            let holder = JsObject::with_null_proto();
            if iface != I::CharacterData {
                sanitizer::install(ctx, &holder, iface, PARENT_HTML);
            }
            if iface != I::ShadowRoot {
                sanitizer::install(ctx, &holder, iface, CHILD_HTML);
            }
            sinks.insert_property(intern_str(iface.name()), hidden_descriptor(holder));
        }
        // Ordinary insertion must not pay for the streams implementation.
        let stream = NativeFunction::from_copy_closure(|_, _, ctx| {
            stream_api(ctx)?.get(js_string!("WritableStream"), ctx)
        });
        let args = [
            sinks.into(),
            intrinsic_constructor(ctx, I::Element)?,
            intrinsic_constructor(ctx, I::ShadowRoot)?,
            intrinsic_constructor(ctx, I::CharacterData)?,
            intrinsic_constructor(ctx, I::HTMLTemplateElement)?,
            function(ctx, stream, "getWritableStream", 0, false).into(),
        ];
        crate::host::positional(ctx, args)
    })
}

fn install_positional(ctx: &Context, proto: &JsObject, iface: I) {
    let install = |name: &'static str, length| {
        let method = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let holder = positional_api(ctx)?
                .get(intern_str(iface.name()), ctx)?
                .as_object()
                .ok_or_else(illegal_invocation)?;
            holder
                .get(intern_str(name), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?
                .call(this, args, ctx)
        });
        proto.insert_property(
            intern_str(name),
            method_descriptor(function_js(ctx, method, intern_str(name), length, false)),
        );
    };
    if iface != I::CharacterData {
        for &name in &PARENT_HTML[2..] {
            install(name, 1);
        }
        for name in [
            "streamHTML",
            "streamHTMLUnsafe",
            "streamAppendHTML",
            "streamAppendHTMLUnsafe",
            "streamPrependHTML",
            "streamPrependHTMLUnsafe",
        ] {
            install(name, 0);
        }
    }
    if iface != I::ShadowRoot {
        for &name in CHILD_HTML {
            install(name, 1);
        }
        for name in [
            "streamBeforeHTML",
            "streamBeforeHTMLUnsafe",
            "streamAfterHTML",
            "streamAfterHTMLUnsafe",
            "streamReplaceWithHTML",
            "streamReplaceWithHTMLUnsafe",
        ] {
            install(name, 0);
        }
    }
}

fn eval_lazy_builtin(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    // A running Boa inline cache can remember the getter slot. Never
    // replace that slot with a data value while executing the getter.
    if let Some(value) = rt.builtins.borrow().get(key).cloned() {
        return Ok(value);
    }
    let value = match key {
            "DOMException" | "QuotaExceededError" => {
                rt.ensure_prelude(ctx)?;
                let prelude = rt.prelude.borrow();
                let p = prelude.as_ref().ok_or_else(illegal_invocation)?;
                if key == "DOMException" {
                    p.dom_exception.clone().into()
                } else {
                    p.quota_error.clone().into()
                }
            }
            key if key == "scheduler" || TASK_TYPES.contains(&key) => {
                return scheduling_api(ctx, key);
            }
            "CookieStore" | "CookieChangeEvent" => {
                cookie_api::api(ctx)?.get(JsString::from(key), ctx)?
            }
            key if IDLE_TYPES.contains(&key) => return idle_api(ctx, key),
            key if key == "TrustedHTMLParserOptions" || trusted_types::NAMES.contains(&key) => {
                trusted_types::get(ctx, key)?
            }
            "External" | "external" => {
                let api = extension_call(ctx, include_str!("extensions/external.js"), &[])?
                    .as_object()
                    .ok_or_else(illegal_invocation)?;
                for name in ["External", "external"] {
                    let value = api.get(JsString::from(name), ctx)?;
                    rt.builtins.borrow_mut().entry(name).or_insert(value);
                }
                return rt
                    .builtins
                    .borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(illegal_invocation);
            }
            "VideoFrame" => video_frame::api(ctx)?.get(js_string!("VideoFrame"), ctx)?,
            key if media_data::NAMES.contains(&key) => {
                media_data::api(ctx)?.get(JsString::from(key), ctx)?
            }
            "Sanitizer" => sanitizer::api(ctx)?.get(js_string!("Sanitizer"), ctx)?,
            key if WEBGL_INTERFACES.contains(&key) => {
                rt.ensure(I::Event, ctx)?;
                let base = rt.constructors.borrow()[I::Event as usize]
                    .clone()
                    .ok_or_else(illegal_invocation)?;
                let api = extension_call(ctx, include_str!("extensions/webgl.js"), &[base.into()])?
                    .as_object()
                    .ok_or_else(illegal_invocation)?;
                for &name in WEBGL_INTERFACES {
                    let value = api.get(JsString::from(name), ctx)?;
                    rt.builtins.borrow_mut().insert(name, value);
                }
                return rt
                    .builtins
                    .borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(illegal_invocation);
            }
            key if offline_audio::NAMES.contains(&key) => {
                offline_audio::api(ctx)?.get(JsString::from(key), ctx)?
            }
            key if webnn::NAMES.contains(&key) => webnn::api(ctx)?.get(JsString::from(key), ctx)?,
            "Lock" | "LockManager" => web_locks::api(ctx)?.get(JsString::from(key), ctx)?,
            key if indexed_db::NAMES.contains(&key) => indexed_db::get(ctx, key)?,
            key if svg_values::NAMES.contains(&key) => {
                svg_values::api(ctx)?.get(JsString::from(key), ctx)?
            }
            "MathMLElement" => math_element_class(ctx)?,
            "MathMLAnchorElement" => math_link_class(ctx)?,
            key if BAR_PROPERTIES.contains(&key) => {
                let read = NativeFunction::from_copy_closure(|_, _, ctx| {
                    Ok(runtime(ctx).page.frames.bars_visible().into())
                });
                let read = function(ctx, read, "visible", 0, false);
                let props =
                    extension_call(ctx, include_str!("extensions/barprops.js"), &[read.into()])?
                        .as_object()
                        .ok_or_else(|| type_error("Missing BarProp object"))?;
                for &name in BAR_PROPERTIES {
                    let obj = props.get(JsString::from(name), ctx)?;
                    rt.builtins.borrow_mut().insert(name, obj);
                }
                return Ok(rt.builtins.borrow().get(key).cloned().unwrap_or_default());
            }
            "OffscreenCanvas"
            | "ImageBitmap"
            | "ImageBitmapRenderingContext"
            | "createImageBitmap" => {
                let allocate = NativeFunction::from_copy_closure(|_, args, ctx| {
                    if let Some(blob) = args.first() {
                        let blob = object_from_js(blob, I::Blob, ctx)?;
                        let node = with_cx(ctx, |cx| catpaw_web::canvas::decode_blob(cx, blob))
                            .map_err(|e| exception_to_js(e, ctx))?;
                        return Ok(runtime(ctx).wrap_node(node, ctx));
                    }
                    let rt = runtime(ctx);
                    let id = rt
                        .page
                        .dom
                        .borrow_mut()
                        .create_html_element("canvas", vec![]);
                    Ok(rt.wrap_node(id, ctx))
                });
                let clear = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let id = node_from_js(arg(args, 0), I::HTMLCanvasElement, ctx)?;
                    runtime(ctx).page.canvases.clear_pixels(id);
                    Ok(JsValue::undefined())
                });
                let state = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let node = node_from_js(arg(args, 0), I::HTMLCanvasElement, ctx)?;
                    let rt = runtime(ctx);
                    let canvases = &rt.page.canvases;
                    match string_from_js(arg(args, 1), ctx)?.as_str() {
                        "clean" => Ok(canvases.origin_clean(node).into()),
                        "float" => Ok(canvases.float_canvas(node).into()),
                        "space" => {
                            Ok(JsString::from(canvases.snapshot_space(node).as_str()).into())
                        }
                        "taint" => {
                            canvases.taint(node);
                            Ok(JsValue::undefined())
                        }
                        _ => Ok(canvases.has_context(node).into()),
                    }
                });
                let state = function(ctx, state, "canvasState", 2, false);
                let make = function(ctx, allocate, "makeCanvas", 0, false);
                let clear = function(ctx, clear, "clearPixels", 1, false);
                let get = NativeFunction::from_copy_closure(|this, args, ctx| {
                    use catpaw_web::{Web, generated::HTMLCanvasElementImpl};
                    let node = this_node(this, I::HTMLCanvasElement, ctx)?;
                    let kind = string_from_js(arg(args, 0), ctx)?;
                    let options = value_from_js(arg(args, 1), ctx)?;
                    let result = with_cx(ctx, |cx| Web::get_context(cx, node, kind, options));
                    ret(result, ctx)
                });
                let get = function(ctx, get, "canvasContext", 2, false);
                let api = extension_call(
                    ctx,
                    include_str!("offscreen.js"),
                    &[make.into(), clear.into(), state.into(), get.into()],
                )?
                .as_object()
                .ok_or_else(|| type_error("Canvas factory"))?;
                for name in [
                    "canvasTransfer",
                    "OffscreenCanvas",
                    "ImageBitmap",
                    "ImageBitmapRenderingContext",
                    "createImageBitmap",
                ] {
                    let value = api.get(JsString::from(name), ctx)?;
                    rt.builtins.borrow_mut().entry(name).or_insert(value);
                }
                return rt
                    .builtins
                    .borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(|| type_error("Missing canvas interface"));
            }
            "BeforeUnloadEvent"
            | "PageTransitionEvent"
            | "ContentVisibilityAutoStateChangeEvent" => return lifecycle_class(ctx, key),
            "DataTransferItem" | "DataTransferItemList" => return transfer_class(ctx, key),
            "ToggleEvent" | "CommandEvent" => return overlay_api::event_class(ctx, key),
            "CustomStateSet" | "ElementInternals" => return internals_api::builtin(ctx, key),
            key if EXTRA_EVENTS.contains(&key) => return extra_event_class(ctx, key),
            key if CSS_GROUPS.contains(&key) => return group_class(ctx, key),
            "Origin" => {
                let read = function(
                    ctx,
                    NativeFunction::from_fn_ptr(read_origin),
                    "extractOrigin",
                    1,
                    false,
                );
                extension_call(ctx, include_str!("extensions/origin.js"), &[read.into()])?
            }
            "OffscreenCanvasRenderingContext2D" => ctx
                .global_object()
                .get(js_string!("CanvasRenderingContext2D"), ctx)?,
            "visualViewport" => ctx.eval(boa_engine::Source::from_bytes(include_str!(
                "extensions/viewport.js"
            )))?,
            "CSS" => {
                let def = crate::generated::NAMESPACES
                    .iter()
                    .find(|def| def.name == key)
                    .ok_or_else(|| type_error("Missing CSS namespace"))?;
                namespace_object(ctx, def).into()
            }
            "WebAssembly" => return wasm::namespace(ctx),
            "FileReaderSync" => {
                let read = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let id = object_from_js(arg(args, 0), I::Blob, ctx)?;
                    let method = string_from_js(arg(args, 1), ctx)?;
                    let label = if arg(args, 2).is_undefined() {
                        None
                    } else {
                        Some(string_from_js(arg(args, 2), ctx)?)
                    };
                    let result = with_cx(ctx, |cx| catpaw_web::read_sync(cx, id, &method, label));
                    ret(result, ctx)
                });
                let read = function(ctx, read, "read", 3, false);
                extension_call(
                    ctx,
                    include_str!("extensions/file-reader.js"),
                    &[read.into()],
                )?
            }
            "CompressionStream" | "DecompressionStream" => {
                return compression::constructor(ctx, key);
            }
            "TextEncoderStream" | "TextDecoderStream" => {
                let exports = ctx
                    .eval(boa_engine::Source::from_bytes(include_str!(
                        "extensions/codec-streams.js"
                    )))?
                    .as_object()
                    .ok_or_else(|| type_error("Missing stream constructors"))?;
                for name in ["TextEncoderStream", "TextDecoderStream"] {
                    let value = exports.get(JsString::from(name), ctx)?;
                    rt.builtins.borrow_mut().entry(name).or_insert(value);
                }
                return rt
                    .builtins
                    .borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(|| type_error("Missing encoding stream"));
            }
            "ServiceWorker" | "ServiceWorkerContainer" | "ServiceWorkerRegistration" => {
                service_api(ctx)?.get(JsString::from(key), ctx)?
            }
            "HTMLAllCollection" => html_all_api(ctx)?.get(js_string!("HTMLAllCollection"), ctx)?,
            "ValidityState" => {
                window_events(ctx)?;
                validation_api(ctx)?.get(js_string!("ValidityState"), ctx)?
            }
            "EventSource" => {
                // Fresh browser events in the receiving realm. The factory
                // keeps the native dispatcher private.
                let emit = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let target = event_target_from_js(arg(args, 0), ctx)?;
                    let kind = string_from_js(arg(args, 1), ctx)?;
                    if args.len() == 2 {
                        with_cx(ctx, |cx| {
                            catpaw_web::events::fire(cx, target, &kind, false, false)
                        });
                    } else {
                        let data = string_from_js(arg(args, 2), ctx)?;
                        let origin = string_from_js(arg(args, 3), ctx)?;
                        let last = string_from_js(arg(args, 4), ctx)?;
                        with_cx(ctx, |cx| {
                            catpaw_web::events::server_message(cx, target, kind, data, origin, last)
                        });
                    }
                    Ok(JsValue::undefined())
                });
                let emit = function(ctx, emit, "deliverServerEvent", 5, false);
                let resolve = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let input = string_from_js(arg(args, 0), ctx)?;
                    let url = runtime(ctx)
                        .page
                        .resolve_document_url(&input)
                        .ok_or_else(|| type_error("Invalid URL"))?;
                    Ok(JsString::from(url.as_str()).into())
                });
                let resolve = function(ctx, resolve, "resolveEventSourceURL", 1, false);
                extension_call(
                    ctx,
                    include_str!("extensions/event-source.js"),
                    &[emit.into(), resolve.into()],
                )?
            }
            "SharedWorker" => {
                let connect = NativeFunction::from_copy_closure(|_, args, ctx| {
                    let url = trusted_types::sink(
                        arg(args, 0),
                        2,
                        "SharedWorker constructor",
                        false,
                        ctx,
                    )?;
                    let opts = catpaw_web::generated::WorkerOptions::from_js(arg(args, 1), ctx)?;
                    let (worker, port) =
                        with_cx(ctx, |cx| catpaw_web::workers::open_shared(cx, url, opts))
                            .map_err(|e| exception_to_js(e, ctx))?;
                    let host = runtime(ctx);
                    let w = host.wrap_object(worker, ctx)?;
                    let p = host.wrap_object(port, ctx)?;
                    Ok(JsArray::from_iter([w.into(), p.into()], ctx).into())
                });
                let connect = function(ctx, connect, "connect", 2, false);
                extension_call(ctx, include_str!("extensions/shared.js"), &[connect.into()])?
            }
            "DOMStringList" => string_list_api(ctx)?.get(js_string!("DOMStringList"), ctx)?,
            "StorageManager" | "Permissions" | "PermissionStatus" => {
                storage_manager_api(ctx)?.get(JsString::from(key), ctx)?
            }
            "NodeFilter" => ctx.eval(boa_engine::Source::from_bytes(include_str!(
                "extensions/filter.js"
            )))?,
            "URLPattern" => crate::host::extension(ctx, include_str!("extensions/urlpattern.js"))?,
            "Touch" | "TouchList" | "TouchEvent" => touch_api(ctx)?.get(intern_str(key), ctx)?,
            "UserActivation" | "CloseWatcher" | "VisibilityStateEntry" => {
                window_events(ctx)?.get(intern_str(key), ctx)?
            }
            "CaretPosition" => caret_api(ctx)?.get(js_string!("CaretPosition"), ctx)?,
            "Highlight" | "HighlightRegistry" => {
                highlight_api(ctx)?.get(JsString::from(key), ctx)?
            }
            key if navigation::NAMES.contains(&key) || key == "navigation" => {
                navigation::api(ctx)?.get(JsString::from(key), ctx)?
            }
            "PageSwapEvent" | "PageRevealEvent" | "ViewTransition" | "ViewTransitionTypeSet" => {
                view_api(ctx)?.get(JsString::from(key), ctx)?
            }
            "Animation" | "CSSAnimation" | "CSSTransition" | "AnimationEvent"
            | "AnimationEffect" | "KeyframeEffect" | "TransitionEvent" | "AnimationTimeline"
            | "DocumentTimeline" | "ScrollTimeline" | "ViewTimeline" => {
                motion_api(ctx)?.get(JsString::from(key), ctx)?
            }
            key if TRACK_TYPES.contains(&key) => {
                window_events(ctx)?;
                tracks_api(ctx)?.get(JsString::from(key), ctx)?
            }
            key if STREAM_NAMES.contains(&key) => stream_api(ctx)?.get(JsString::from(key), ctx)?,
            _ => legacy_constructor(ctx, key)?,
        };
        rt.builtins.borrow_mut().insert(key, value.clone());
        Ok(value)
}

fn lazy_builtin(ctx: &mut Context, key: &'static str) {
    let getter = NativeFunction::from_copy_closure(move |_, _, ctx| eval_lazy_builtin(ctx, key));
    let setter = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let receiver = this.as_object().unwrap_or_else(|| ctx.global_object());
        if JsObject::equals(&receiver, &ctx.global_object()) {
            runtime(ctx)
                .builtins
                .borrow_mut()
                .insert(key, arg(args, 0).clone());
            return Ok(JsValue::undefined());
        }
        receiver.define_property_or_throw(
            intern_str(key),
            hidden_descriptor(arg(args, 0).clone()),
            ctx,
        )?;
        Ok(JsValue::undefined())
    });
    if matches!(key, "external" | "scheduler") || BAR_PROPERTIES[1..].contains(&key) {
        let setter = NativeFunction::from_copy_closure(move |this, args, ctx| {
            replace_property(this, key, arg(args, 0), ctx)?;
            Ok(JsValue::undefined())
        });
        ctx.global_object().insert_property(
            intern_str(key),
            PropertyDescriptor::builder()
                .get(function_js(ctx, getter, intern_get(key), 0, false))
                .set(function_js(ctx, setter, intern_set(key), 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
        return;
    }
    let initializer = if matches!(key, "CookieStore" | "CookieChangeEvent")
        || matches!(key, "Lock" | "LockManager")
        || TASK_TYPES.contains(&key)
        || trusted_types::NAMES.contains(&key)
        || IDLE_TYPES.contains(&key)
        || navigation::NAMES.contains(&key)
        || key != "indexedDB" && indexed_db::NAMES.contains(&key)
        || matches!(
            key,
            "WebAssembly"
                | "TextEncoderStream"
                | "TextDecoderStream"
                | "CompressionStream"
                | "DecompressionStream"
        ) {
        getter.deferred_global()
    } else {
        getter
    };
    lazy_property(
        ctx,
        &ctx.global_object(),
        intern_str(key),
        initializer,
        setter,
    );
}

#[derive(Clone, Copy)]
enum LazyScope {
    Any,
    WindowOnly,
    WorkerOnly,
    WindowService,
    StorageWindow,
    StorageAny,
    Interface(Exposure, bool),
    Typed(&'static str),
}

#[derive(Clone, Copy)]
enum LazyKind {
    Interface(I),
    Builtin(&'static str),
    Typed(&'static str),
}

#[derive(Clone, Copy)]
struct LazyEntry {
    scope: LazyScope,
    kind: LazyKind,
}

impl LazyEntry {
    fn exposed(&self, realm: Realm, allows_service: bool, storage_api: bool) -> bool {
        match self.scope {
            LazyScope::Any => true,
            LazyScope::WindowOnly => realm == Realm::Window,
            LazyScope::WorkerOnly => realm == Realm::Worker,
            LazyScope::WindowService => realm == Realm::Window && allows_service,
            LazyScope::StorageWindow => realm == Realm::Window && storage_api,
            LazyScope::StorageAny => storage_api,
            LazyScope::Interface(exp, wcanvas) => exp.includes(realm) || wcanvas,
            LazyScope::Typed(name) => {
                !(realm == Realm::Worker
                    && (name.starts_with("StylePropertyMap") || name == "WebKitCSSMatrix"))
            }
        }
    }
}

struct LazyGlobalTable {
    map: rustc_hash::FxHashMap<JsString, LazyEntry>,
    order: Vec<(JsString, LazyEntry)>,
}

impl LazyGlobalTable {
    fn build() -> Self {
        let mut map = rustc_hash::FxHashMap::default();
        let mut order = Vec::with_capacity(512);
        let mut push = |name: &'static str, entry: LazyEntry| {
            let key = intern_str(name);
            if map.insert(key.clone(), entry).is_none() {
                order.push((key, entry));
            }
        };
        for def in crate::generated::INTERFACES {
            if def.global {
                continue;
            }
            push(
                def.name,
                LazyEntry {
                    scope: LazyScope::Interface(def.exposed, worker_canvas(def.name)),
                    kind: LazyKind::Interface(def.id),
                },
            );
        }
        for def in crate::generated::NAMESPACES {
            if def.name == "CSS" {
                push(
                    "CSS",
                    LazyEntry {
                        scope: LazyScope::Interface(def.exposed, false),
                        kind: LazyKind::Builtin("CSS"),
                    },
                );
            }
        }
        for &name in CSS_GROUPS
            .iter()
            .chain(TRACK_TYPES)
            .chain(std::iter::once(&BAR_PROPERTIES[0]))
            .chain(EXTRA_EVENTS)
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::WindowOnly,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for name in [
            "DOMException",
            "QuotaExceededError",
            "URLPattern",
            "NodeFilter",
            "BeforeUnloadEvent",
            "PageTransitionEvent",
        ] {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::Any,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in [
            "ContentVisibilityAutoStateChangeEvent",
            "PageSwapEvent",
            "PageRevealEvent",
        ]
        .iter()
        .chain(navigation::NAMES)
        .chain(IDLE_TYPES)
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::WindowOnly,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in [
            "DataTransferItem",
            "DataTransferItemList",
            "ToggleEvent",
            "CommandEvent",
            "ElementInternals",
            "CustomStateSet",
        ]
        .iter()
        .chain(STREAM_NAMES)
        .chain(trusted_types::NAMES)
        .chain(WEBGL_INTERFACES)
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::Any,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in typed::CORE_NAMES
            .iter()
            .chain(typed::GEOMETRY)
            .chain(typed::TRANSFORMS)
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::Typed(name),
                    kind: LazyKind::Typed(name),
                },
            );
        }
        for name in [
            "Animation",
            "AnimationEffect",
            "KeyframeEffect",
            "AnimationTimeline",
            "DocumentTimeline",
            "ScrollTimeline",
            "ViewTimeline",
            "CSSAnimation",
            "CSSTransition",
            "AnimationEvent",
            "TransitionEvent",
            "ViewTransition",
            "ViewTransitionTypeSet",
            "Highlight",
            "HighlightRegistry",
            "CaretPosition",
            "Sanitizer",
            "Touch",
            "TouchList",
            "TouchEvent",
            "UserActivation",
            "CloseWatcher",
            "VisibilityStateEntry",
            "Image",
            "Audio",
            "Option",
        ] {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::WindowOnly,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for name in [
            "ServiceWorker",
            "ServiceWorkerRegistration",
            "ServiceWorkerContainer",
        ] {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::WindowService,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for name in ["CookieStore", "CookieChangeEvent"] {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::StorageWindow,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in webnn::NAMES.iter().chain(&[
            "StorageManager",
            "Permissions",
            "PermissionStatus",
            "Lock",
            "LockManager",
        ]) {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::StorageAny,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in std::iter::once(&"VideoFrame")
            .chain(media_data::NAMES)
            .chain(indexed_db::NAMES.iter().filter(|&&n| n != "indexedDB"))
            .chain(std::iter::once(&"SharedWorker"))
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::Any,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in [
            "ValidityState",
            "HTMLAllCollection",
            "External",
            "DOMStringList",
            "MathMLElement",
            "MathMLAnchorElement",
            "TrustedHTMLParserOptions",
        ]
        .iter()
        .chain(offline_audio::NAMES)
        .chain(svg_values::NAMES)
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::WindowOnly,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        for &name in ["Origin", "EventSource"]
            .iter()
            .chain(TASK_TYPES)
            .chain(&[
                "CompressionStream",
                "DecompressionStream",
                "TextEncoderStream",
                "TextDecoderStream",
                "WebAssembly",
                "OffscreenCanvas",
                "OffscreenCanvasRenderingContext2D",
                "ImageBitmap",
                "ImageBitmapRenderingContext",
                "createImageBitmap",
            ])
        {
            push(
                name,
                LazyEntry {
                    scope: LazyScope::Any,
                    kind: LazyKind::Builtin(name),
                },
            );
        }
        push(
            "FileReaderSync",
            LazyEntry {
                scope: LazyScope::WorkerOnly,
                kind: LazyKind::Builtin("FileReaderSync"),
            },
        );
        Self { map, order }
    }
}

thread_local! {
    static LAZY_GLOBALS: LazyGlobalTable = LazyGlobalTable::build();
}

pub(crate) fn resolve_lazy_global(name: &JsString, ctx: &mut Context) -> JsResult<bool> {
    let Some(rt) = try_runtime(ctx) else {
        return Ok(false);
    };
    if !rt.deleted_globals.borrow().is_empty() && rt.deleted_globals.borrow().contains(name) {
        return Ok(false);
    }
    let entry = LAZY_GLOBALS.with(|t| t.map.get(name).copied());
    let Some(entry) = entry else {
        return Ok(false);
    };
    if !entry.exposed(rt.realm.get(), rt.allows_service.get(), rt.storage_api.get()) {
        return Ok(false);
    }
    if rt.resolving_globals.borrow().iter().any(|k| k == name) {
        return Ok(false);
    }
    rt.resolving_globals.borrow_mut().push(name.clone());
    let res = match entry.kind {
        LazyKind::Interface(id) => rt.ensure(id, ctx).and_then(|()| {
            rt.constructors.borrow()[id as usize]
                .clone()
                .map(JsValue::from)
                .ok_or_else(|| type_error("Unavailable interface"))
        }),
        LazyKind::Builtin(key) => eval_lazy_builtin(ctx, key),
        LazyKind::Typed(key) => typed::member(ctx, key),
    };
    rt.resolving_globals.borrow_mut().pop();
    let value = res?;
    let global = ctx.global_object();
    let key = PropertyKey::String(name.clone());
    if !global.borrow().properties().contains_key(&key) {
        global.insert_property(name.clone(), hidden_descriptor(value));
    }
    Ok(true)
}

pub(crate) fn delete_lazy_global(name: &JsString, ctx: &mut Context) -> bool {
    let Some(rt) = try_runtime(ctx) else {
        return false;
    };
    let entry = LAZY_GLOBALS.with(|t| t.map.get(name).copied());
    let Some(entry) = entry else {
        return false;
    };
    if !entry.exposed(rt.realm.get(), rt.allows_service.get(), rt.storage_api.get()) {
        return false;
    }
    rt.deleted_globals.borrow_mut().insert(name.clone());
    true
}

pub(crate) fn lazy_global_keys(ctx: &mut Context) -> Vec<JsString> {
    let Some(rt) = try_runtime(ctx) else {
        return Vec::new();
    };
    let realm = rt.realm.get();
    let allows_service = rt.allows_service.get();
    let storage_api = rt.storage_api.get();
    let deleted = rt.deleted_globals.borrow();
    LAZY_GLOBALS.with(|t| {
        t.order
            .iter()
            .filter(|(k, e)| {
                e.exposed(realm, allows_service, storage_api)
                    && (deleted.is_empty() || !deleted.contains(k))
            })
            .map(|(k, _)| k.clone())
            .collect()
    })
}

fn worker_canvas(name: &str) -> bool {
    matches!(
        name,
        "CanvasRenderingContext2D"
            | "CanvasGradient"
            | "CanvasPattern"
            | "ImageData"
            | "Path2D"
            | "TextMetrics"
            | "DOMMatrix"
            | "DOMMatrixReadOnly"
    )
}

/// Installs the interfaces and namespaces exposed in `realm` into the
/// context's global.
pub(crate) fn install(ctx: &mut Context, rt: &Runtime, realm: Realm) -> JsResult<()> {
    let weak_ref = ctx.intrinsics().constructors().weak_ref();
    let (weak_constructor, weak_prototype) = (weak_ref.constructor(), weak_ref.prototype());
    if let Some(deref) = weak_prototype.get(js_string!("deref"), ctx)?.as_object() {
        *rt.weak_ref.borrow_mut() = Some((weak_constructor, deref));
    }

    rt.realm.set(realm);
    let allows_service =
        matches!(realm, Realm::Window) && catpaw_web::workers::allows_service(&rt.page);
    let storage_api = rt.page.storage_api_available();
    rt.allows_service.set(allows_service);
    rt.storage_api.set(storage_api);
    let global = ctx.global_object();
    // Only global interfaces participate in boot. Keep the generated
    // installation order while avoiding a full scan for every realm.
    static GLOBALS: std::sync::OnceLock<Vec<&'static InterfaceDef>> = std::sync::OnceLock::new();
    let globals = GLOBALS.get_or_init(|| {
        crate::generated::INTERFACES
            .iter()
            .copied()
            .filter(|def| def.global)
            .collect()
    });
    for def in globals {
        if def.exposed.includes(realm) || worker_canvas(def.name) {
            rt.ensure(def.id, ctx)?;
        }
    }
    for def in crate::generated::NAMESPACES {
        if def.exposed.includes(realm) && def.name != "CSS" {
            global.insert_property(
                intern_str(def.name),
                hidden_descriptor(namespace_object(ctx, def)),
            );
        }
    }
    if realm == Realm::Window {
        for &name in &BAR_PROPERTIES[1..] {
            lazy_builtin(ctx, name);
        }
        navigation::install(ctx);
        if !global.borrow().properties().contains_key(&PropertyKey::String(js_string!("visualViewport"))) {
            lazy_builtin(ctx, "visualViewport");
        }
        if storage_api {
            let get = NativeFunction::from_copy_closure(|_, _, ctx| {
                cookie_api::api(ctx)?.get(js_string!("cookieStore"), ctx)
            });
            let get = function(ctx, get, "get cookieStore", 0, false);
            global.insert_property(
                js_string!("cookieStore"),
                PropertyDescriptor::builder()
                    .get(get)
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
        lazy_builtin(ctx, "external");
    }
    let trusted_get =
        NativeFunction::from_copy_closure(|_, _, ctx| trusted_types::get(ctx, "trustedTypes"));
    let trusted_get = function(ctx, trusted_get, "get trustedTypes", 0, false);
    global.insert_property(
        js_string!("trustedTypes"),
        PropertyDescriptor::builder()
            .get(trusted_get)
            .enumerable(true)
            .configurable(true)
            .build(),
    );
    lazy_builtin(ctx, "indexedDB");
    lazy_builtin(ctx, "scheduler");
    Ok(())
}

/// A short description of a platform object for the console, or `None`
/// for ordinary script objects.
pub(crate) fn describe_native(obj: &JsObject, ctx: &mut Context) -> Option<String> {
    let rt = runtime(ctx);
    match rt.native_of(obj, ctx)? {
        Native::Window => Some("[object Window]".to_string()),
        Native::Object(_, iface) => Some(format!("[object {}]", iface.name())),
        Native::Node(id, iface) => {
            let dom = rt.page.dom.borrow();
            let Some(el) = dom.element(id) else {
                return Some(match dom.get(id).and_then(|n| n.as_text()) {
                    Some(text) => format!("#text {text:?}"),
                    None => format!("[object {}]", iface.name()),
                });
            };
            let mut out = format!("<{}", el.name.local);
            for attr in el.attrs.iter().take(8) {
                out.push_str(&format!(" {}=\"{}\"", attr.name.local, attr.value));
            }
            out.push('>');
            Some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_page() -> crate::BoaPage {
        let url = url::Url::parse("https://example.org/").unwrap();
        crate::BoaPage::new(Rc::new(PageState::new(url, Default::default()))).unwrap()
    }

    #[test]
    fn evaluation_has_an_independent_private_bridge() {
        let mut page = test_page();
        page.eval("globalThis.eval = JSON.stringify = Promise.resolve = null;")
            .unwrap();
        page.eval_json("42").unwrap();
        assert!(page.runtime().evaluator.borrow().is_some());
        assert!(page.runtime().prelude.borrow().is_none());
    }

    #[test]
    fn lazy_exceptions_use_realm_intrinsics_and_preserve_deleted_globals() {
        let mut page = test_page();
        page.eval(
            r#"
                WeakMap.prototype.get = WeakMap.prototype.set = null;
                globalThis.WeakMap = globalThis.Error = globalThis.String = null;
                globalThis.Reflect = null;
                Object.hasOwn = null;
            "#,
        )
        .unwrap();
        assert!(page.runtime().prelude.borrow().is_none());
        let result = page.eval(
            r#"
                const Original = DOMException;
                const error = new QuotaExceededError("test", {quota: 13});
                delete globalThis.DOMException;
                error instanceof Original && error.code === 22 && error.quota === 13 &&
                    new Original("x", "SyntaxError").code === 12 &&
                    new Original("y", "toString").code === 0 &&
                    !("DOMException" in globalThis)
            "#,
        ).unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn event_init_observes_inheritance_getter_order_and_detail_identity() {
        let mut page = test_page();
        let result = page.eval(
            r#"
                Object.prototype.bubbles = true;
                const detail = {};
                const plain = new CustomEvent("plain", {detail});
                let order = "";
                const event = new CustomEvent("observed", {
                    get bubbles() { order += "b"; return false; },
                    get cancelable() { order += "c"; return true; },
                    get composed() { order += "m"; return false; },
                    get detail() { order += "d"; return 3; }
                });
                plain.bubbles && plain.detail === detail &&
                    order === "bcmd" && !event.bubbles && event.cancelable &&
                    !event.composed && event.detail === 3
            "#,
        ).unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn window_handler_access_preserves_key_order_and_respects_deletion() {
        let mut page = test_page();
        let result = page
            .eval(
                r#"
            const names = Object.getOwnPropertyNames(window);
            const d = Object.getOwnPropertyDescriptor(window, "onclick");
            const listener = () => {};
            window.onclick = listener;
            const reflected = names.join() === Object.getOwnPropertyNames(window).join() &&
                names.filter(n => n === 'onclick').length === 1 &&
                d.get.name === "get onclick" && d.set.name === "set onclick" &&
                d.enumerable && d.configurable && window.onclick === listener;
            delete window.onclick;
            delete window.onblur;
            Object.defineProperty(window, 'onfocus', {value: 42});
            reflected && !('onclick' in window) && !('onblur' in window)
                && window.onfocus === 42 && ('onerror' in window)
                && Object.keys(window).includes('onload')
                && !Object.getOwnPropertyNames(window).includes('onblur')
        "#,
            )
            .unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn delegated_listener_keeps_the_original_path_and_dispatch_state() {
        let mut page = test_page();
        let result = page.eval(r#"
            const root = document.createElement('main');
            const host = root.appendChild(document.createElement('div'));
            const row = host.appendChild(document.createElement('span'));
            const event = new CustomEvent('change-row', {bubbles:true, cancelable:true, detail: 12});
            const seen = [];
            host.addEventListener('change-row', e => {
                seen.push(e === event && window.event === e && e.target === row &&
                    e.currentTarget === host && e.eventPhase === 3 && e.detail === 12);
                host.remove();
                root.addEventListener('change-row', next => {
                    seen.push(next.composedPath()[2] === root && next.currentTarget === root);
                    next.preventDefault();
                });
            });
            !row.dispatchEvent(event) && seen.length === 2 && seen.every(Boolean) &&
                event.currentTarget === null && event.eventPhase === 0 &&
                event.target === row && event.composedPath().length === 0
        "#).unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn cloned_template_children_keep_identity_through_adoption_and_live_edits() {
        let mut page = test_page();
        let result = page
            .eval(
                r#"
            const t = document.createElement("template");
            t.innerHTML = "<div><span>x</span><b>y</b></div>";
            const row = t.content.firstChild.cloneNode(true);
            const span = row.firstChild, text = span.firstChild;
            const f = document.createDocumentFragment();
            const before = row.ownerDocument;
            f.appendChild(row);
            const children = row.children, snapshot = row.querySelectorAll("span,b");
            const observer = new MutationObserver(() => {});
            observer.observe(row, {childList: true, subtree: true, characterData: true});
            const range = document.createRange();
            range.setStart(text, 1);
            text.nodeValue = "𝟙";
            row.appendChild(document.createElement("i"));
            const records = observer.takeRecords();
            before !== document && span.ownerDocument === document &&
                text.ownerDocument === document && row.firstChild === span &&
                children.length === 3 && children[0].firstChild === text &&
                Array.from(snapshot).length === 2 && snapshot[0] === span &&
                records.length === 2 && records[0].target === text &&
                range.startOffset === 0 && f.textContent === "𝟙y"
        "#,
            )
            .unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn indexed_reads_observe_replaced_length_getters() {
        let mut page = test_page();
        let result = page
            .eval(
                r#"
            const root = document.createElement("div");
            root.innerHTML = "<span></span><b></b>";
            const list = root.querySelectorAll("*"), live = root.children;
            const before = Array.from(list).length + live.length;
            let count = 0;
            for (const proto of [NodeList.prototype, HTMLCollection.prototype]) {
                Object.defineProperty(proto, "length", {
                    get() { ++count; return 1; }, enumerable:true, configurable:true
                });
            }
            let seen = 0;
            for (const el of list) seen++;
            before === 4 && seen === 1 && live.length === 1 && count === 3
        "#,
            )
            .unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn recognises_array_indices() {
        assert_eq!(array_index("0"), Some(0));
        assert_eq!(array_index("42"), Some(42));
        assert_eq!(array_index("4294967294"), Some(4_294_967_294));
        assert_eq!(array_index("4294967295"), None);
        assert_eq!(array_index("01"), None);
        assert_eq!(array_index("-1"), None);
        assert_eq!(array_index("1.5"), None);
        assert_eq!(array_index(""), None);
        assert_eq!(array_index("length"), None);
    }
}
