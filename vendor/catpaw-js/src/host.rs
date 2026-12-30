//! What the web platform implementation needs from a JavaScript engine.

use crate::exception::{Exception, Fallible};
use crate::value::{Callback, ObjectId, PromiseRef, Value};

/// A place in script source: where a timer was set or a request made.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceSite {
    /// The URL that labels the script.
    pub url: String,
    pub line: u32,
    pub column: u32,
    /// The function the call was made in (empty at a script's top level).
    pub function: String,
}

impl std::fmt::Display for SourceSite {
    /// `app.js:1203` (the last path segment of the URL), with the function
    /// when there is one: `poll (app.js:1203)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = self.url.split(['?', '#']).next().unwrap_or("");
        let file = path.rsplit('/').find(|s| !s.is_empty()).unwrap_or(path);
        let file = if file.is_empty() { "script" } else { file };
        if self.function.is_empty() {
            write!(f, "{file}:{}", self.line)
        } else {
            write!(f, "{} ({file}:{})", self.function, self.line)
        }
    }
}

/// The engine, as seen from engine-neutral code. One instance exists per
/// page; it is handed to implementations inside `catpaw_web::Cx`.
///
/// Calling into script can run arbitrary code, including code that re-enters
/// the platform implementation. Callers must not hold borrows of page state
/// across any method that may run script (`call`, `eval_script`,
/// `run_microtasks`, promise settlement).
pub trait ScriptHost {
    /// Run a readable peer's synchronous navigation notification, when
    /// the scripting backend can enter that document now.
    fn notify_before_unload(&mut self, _target: ObjectId) {}

    /// Whether a page has observed the Navigation API in this realm.
    fn has_navigation_api(&self) -> bool {
        false
    }

    /// Build or complete a navigation transition in the current realm.
    fn navigation_lifecycle(&mut self, _step: &str, _args: &[Value]) -> Fallible<Value> {
        Ok(Value::Undefined)
    }

    /// Invokes a callback. For callback interfaces the `handleEvent` method
    /// is looked up now. A thrown exception comes back as `Err`.
    fn call(&mut self, callback: &Callback, this: &Value, args: &[Value]) -> Fallible<Value>;

    /// Whether two callbacks are the same script object.
    fn same_callback(&mut self, a: &Callback, b: &Callback) -> bool;

    /// Whether `callback` can be constructed with `new`.
    fn is_constructor(&mut self, callback: &Callback) -> bool;

    /// Constructs an object: `new callback(...args)`.
    fn construct(&mut self, callback: &Callback, args: &[Value]) -> Fallible<Value>;

    /// Reads a property of a script object (`object[name]`). Non-objects
    /// read as `undefined`.
    fn get_property(&mut self, object: &Value, name: &str) -> Fallible<Value>;

    /// The value as a callback, if it is callable.
    fn as_callback(&mut self, value: &Value) -> Option<Callback>;

    /// WebIDL `sequence<DOMString>` conversion.
    fn to_string_sequence(&mut self, value: &Value) -> Fallible<Vec<String>>;

    /// The bytes of an `ArrayBuffer` or a view of one; `None` for anything
    /// else.
    fn buffer_bytes(&mut self, value: &Value) -> Option<Vec<u8>>;

    /// Arranges for the page's settlement handler to be called with
    /// `token` once `value` settles: at once (as a microtask) for a value
    /// that is not a promise, with the value as the fulfillment.
    fn react(&mut self, value: &Value, token: u64);

    /// Update the realm's WebVTT cue state for a media lifecycle change.
    fn track_update(&mut self, action: &str, args: &[Value]) -> Fallible<()>;

    /// Evaluates a classic script. `url` and `line` label the source in
    /// stack traces.
    fn eval_script(&mut self, source: &str, url: &str, line: u32) -> Fallible<Value>;

    /// Evaluates a module script: parses `source` as the module at `url`,
    /// loads its imports and evaluates the graph. An error in loading,
    /// linking or evaluation comes back as `Err`.
    fn eval_module(&mut self, source: &str, url: &str) -> Fallible<()>;

    /// Compiles `body` as the body of a function with the given parameter
    /// names (used for `onclick="..."` content attributes and string timer
    /// handlers).
    fn compile_function(&mut self, params: &[&str], body: &str, url: &str) -> Fallible<Callback>;

    /// Compile a content event handler in the document, optional form
    /// owner, and element scopes, ordered from outermost to innermost.
    fn compile_event_handler(
        &mut self,
        _name: &str,
        params: &[&str],
        body: &str,
        url: &str,
        _scope: &[Value],
    ) -> Fallible<Callback> {
        self.compile_function(params, body, url)
    }

    /// Performs a microtask checkpoint.
    fn run_microtasks(&mut self);

    /// Queues `callback` as a microtask.
    fn queue_microtask(&mut self, callback: Callback);

    fn new_promise(&mut self) -> PromiseRef;
    fn resolve_promise(&mut self, promise: &PromiseRef, value: Value);
    /// Resolve a private transport read. The public stream adapter creates
    /// its own iterator result when script reads a chunk.
    fn resolve_stream_read(&mut self, promise: &PromiseRef, value: Value, done: bool) {
        self.resolve_promise(
            promise,
            Value::Record(vec![
                ("value".into(), value),
                ("done".into(), Value::Bool(done)),
            ]),
        );
    }
    fn reject_promise(&mut self, promise: &PromiseRef, error: Exception);

    /// The script value an exception is thrown as: the `DOMException` or
    /// error object for exceptions raised by Rust, the thrown value itself
    /// otherwise.
    fn exception_value(&mut self, exception: &Exception) -> Value;

    /// Associate an error location with its actual script exception, so
    /// a caught exception cannot affect the next uncaught one.
    fn remember_exception_site(&mut self, _value: &Value, _site: SourceSite) {}
    fn exception_site(&mut self, _exception: &Exception) -> Option<SourceSite> {
        None
    }

    /// A human-readable rendering of an exception (message and, when the
    /// engine has one, a stack).
    fn describe_exception(&mut self, exception: &Exception) -> String;

    /// Formats values the way `console.log` would.
    fn display(&mut self, values: &[Value]) -> String;

    /// WebIDL `DOMString` conversion of an arbitrary value.
    fn to_dom_string(&mut self, value: &Value) -> Fallible<String>;

    /// `JSON.parse`.
    fn parse_json(&mut self, text: &str) -> Fallible<Value>;

    /// `JSON.stringify`; `None` when the value is not serializable.
    fn stringify_json(&mut self, value: &Value) -> Fallible<Option<String>>;

    /// The structured clone algorithm, within one realm.
    fn structured_clone(&mut self, value: &Value) -> Fallible<Value>;

    /// Structured serialization for history and database storage rejects
    /// values that can only travel in memory between active realms.
    fn clone_for_storage(&mut self, value: &Value) -> Fallible<Value> {
        self.structured_clone(value)
    }
    fn clone_with_transfer(
        &mut self,
        value: &Value,
        transfer: Vec<Value>,
    ) -> Fallible<(Value, Vec<ObjectId>)>;
    fn encode_message(
        &mut self,
        value: &Value,
        transfer: Vec<Value>,
    ) -> Fallible<(crate::MessagePacket, Vec<ObjectId>)>;
    fn decode_message(
        &mut self,
        packet: crate::MessagePacket,
        ports: &[ObjectId],
    ) -> Fallible<Value>;

    /// Keeps the script wrapper of a platform object alive (and its identity
    /// stable) until [`ScriptHost::unroot_object`]. Used while Rust has
    /// pending work for the object: an event being dispatched, a request in
    /// flight.
    fn root_object(&mut self, id: ObjectId);
    fn unroot_object(&mut self, id: ObjectId);

    /// Requests a garbage collection (tests and leak checks).
    fn collect_garbage(&mut self);

    /// Where the script running now is: the innermost script frame's source
    /// and position. `None` when no script is running or the engine cannot
    /// tell.
    fn caller_site(&mut self) -> Option<SourceSite> {
        None
    }
}
