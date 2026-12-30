//! ECMAScript modules: the loader behind `import` and `import()`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use crate::rt;
use boa_engine::module::{Module, ModuleLoader, ModuleRequest, Referrer};
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::{
    Context, JsNativeError, JsObject, JsResult, JsString, NativeFunction, Source, js_string,
};
use catpaw_web::PageState;
use catpaw_web::generated::{CSSStyleSheetImpl, CSSStyleSheetInit, MediaListOrString};
use catpaw_web::net::{NetRequest, RequestKind};
use catpaw_web::scripting::resolve_module_specifier;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ModuleType {
    JavaScript,
    Json,
    Text,
    Bytes,
    Css,
}

impl ModuleType {
    fn requested(request: &ModuleRequest) -> JsResult<Self> {
        if request
            .attributes()
            .iter()
            .any(|a| a.key().to_std_string_lossy() != "type")
        {
            return Err(load_error("Unsupported import attribute".into()));
        }
        match request
            .get_attribute("type")
            .map(JsString::to_std_string_lossy)
            .as_deref()
        {
            None => Ok(Self::JavaScript),
            Some("json") => Ok(Self::Json),
            Some("css") => Ok(Self::Css),
            Some("text") => Ok(Self::Text),
            Some("bytes") => Ok(Self::Bytes),
            Some(other) => Err(load_error(format!("Unsupported module type: {other}"))),
        }
    }

    fn accepts(self, mime: &str) -> bool {
        let essence = mime
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match self {
            Self::JavaScript => {
                catpaw_web::scripting::JAVASCRIPT_MIME_TYPES.contains(&essence.as_str())
            }
            Self::Json => catpaw_web::scripting::json_mime(&essence),
            Self::Css => essence == "text/css",
            Self::Text | Self::Bytes => true,
        }
    }
}

/// A module map is keyed by both the resolved URL and the requested type.
/// A successful JSON import must not satisfy a JavaScript import of that URL.
pub struct PageModuleLoader {
    page: Rc<PageState>,
    service: std::cell::Cell<bool>,
    blobs: RefCell<HashMap<(String, ModuleType), catpaw_web::net::NetResult>>,
    errors: RefCell<HashMap<(String, ModuleType), boa_engine::JsError>>,
    fetch_errors: RefCell<Vec<JsObject>>,
    modules: RefCell<HashMap<(String, ModuleType), Module>>,
    /// The loads under way, by URL: an import of a URL being loaded for
    /// another waits for that load (see [`LoadResult`]).
    loading: RefCell<HashMap<(String, ModuleType), Rc<LoadSlot>>>,
    /// The URLs started ahead (see [`PageModuleLoader::prefetch_imports`]).
    prefetched: RefCell<HashSet<String>>,
}

/// Where a load under way leaves its outcome for the imports waiting on
/// it: the module, or why there is none.
type LoadSlot = RefCell<Option<JsResult<Module>>>;

/// The outcome of a load under way, for an import that waits for it; like
/// the response it waits for, it is polled again rather than woken.
struct LoadResult(Rc<LoadSlot>);

impl std::future::Future for LoadResult {
    type Output = JsResult<Module>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<JsResult<Module>> {
        match &*self.0.borrow() {
            Some(result) => std::task::Poll::Ready(result.clone()),
            None => std::task::Poll::Pending,
        }
    }
}

/// The most modules a page's loader starts ahead.
const MAX_PREFETCHED: usize = 4096;

/// The specifiers of a module's static imports and re-exports
/// (`import … from "x"`, `import "x"`, `export … from "x"`) that name a
/// URL or a path, found by a scan of the source rather than a parse: a
/// string that only looks like one costs a request, nothing more.
/// `import("x")` is left out: it may never run.
fn static_imports(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    for keyword in ["from", "import"] {
        let mut start = 0;
        while let Some(found) = source[start..].find(keyword) {
            let at = start + found;
            start = at + keyword.len();
            let before = at.checked_sub(1).map(|i| bytes[i]);
            if before.is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'.'))
            {
                continue;
            }
            let mut i = start;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let Some(&quote) = bytes.get(i).filter(|&&b| b == b'"' || b == b'\'') else {
                continue;
            };
            let Some(len) = source[i + 1..].find(quote as char) else {
                continue;
            };
            // Let the typed loader validate an attribute clause before
            // starting a request. Other imports in the file can preload.
            let suffix = source[i + len + 2..].trim_start();
            if suffix.starts_with("with") || suffix.starts_with("assert") {
                continue;
            }
            let specifier = &source[i + 1..i + 1 + len];
            // A bare specifier (`"@scope/lib"`) is kept for the import map to
            // resolve; one it does not know is dropped there.
            if !specifier.is_empty()
                && specifier.len() < 2048
                && !specifier.contains(|c: char| c.is_whitespace())
            {
                out.push(specifier.to_string());
            }
        }
    }
    out
}

fn load_error(message: String) -> boa_engine::JsError {
    JsNativeError::typ().with_message(message).into()
}

impl PageModuleLoader {
    pub fn new(page: Rc<PageState>) -> Self {
        Self {
            page,
            service: std::cell::Cell::new(false),
            blobs: RefCell::default(),
            errors: RefCell::default(),
            fetch_errors: RefCell::default(),
            modules: RefCell::new(HashMap::new()),
            loading: RefCell::new(HashMap::new()),
            prefetched: RefCell::new(HashSet::new()),
        }
    }

    /// Records the module a script element was evaluated as, so that an
    /// import of the same URL does not load it a second time.
    pub fn register(&self, url: &str, module: Module) {
        if catpaw_web::scripting::inline_module(&self.page)
            || self.page.url.borrow().as_str() == url
        {
            return;
        }
        self.modules
            .borrow_mut()
            .entry((url.to_string(), ModuleType::JavaScript))
            .or_insert(module);
    }

    pub(crate) fn service_scope(&self) {
        self.service.set(true);
    }

    pub(crate) fn cached_root(&self, url: &str) -> Option<JsResult<Module>> {
        if catpaw_web::scripting::inline_module(&self.page)
            || self.page.url.borrow().as_str() == url
        {
            return None;
        }
        let key = (url.to_string(), ModuleType::JavaScript);
        self.modules
            .borrow()
            .get(&key)
            .cloned()
            .map(Ok)
            .or_else(|| self.errors.borrow().get(&key).cloned().map(Err))
    }

    pub(crate) fn remember_parse_error(&self, url: &str, error: boa_engine::JsError) {
        if !catpaw_web::scripting::inline_module(&self.page)
            && self.page.url.borrow().as_str() != url
        {
            self.errors
                .borrow_mut()
                .insert((url.to_owned(), ModuleType::JavaScript), error);
        }
    }

    fn remember_error(
        &self,
        key: (String, ModuleType),
        error: boa_engine::JsError,
        fetch: bool,
        ctx: &mut Context,
    ) -> boa_engine::JsError {
        // Convert a native exception once so repeated imports reject with
        // the original exception object from the importing realm.
        let Ok(value) = error.clone().into_opaque(ctx) else {
            return error;
        };
        if fetch && let Some(obj) = value.as_object() {
            let mut failures = self.fetch_errors.borrow_mut();
            if failures.len() >= 128 {
                failures.remove(0);
            }
            failures.push(obj);
        }
        let error = boa_engine::JsError::from_opaque(value);
        // Network and MIME failures leave no module record. A later
        // import retries them. Parse failures belong to the module map.
        if !fetch {
            self.errors.borrow_mut().insert(key, error.clone());
        }
        error
    }

    pub(crate) fn fetch_failed(&self, reason: &boa_engine::JsValue) -> bool {
        reason.as_object().is_some_and(|obj| {
            self.fetch_errors
                .borrow()
                .iter()
                .any(|e| JsObject::equals(e, &obj))
        })
    }

    fn request(&self, url: &Url) -> NetRequest {
        let mut request = NetRequest::get(url.clone(), RequestKind::Script);
        request.referrer = Some(self.page.url.borrow().clone());
        request.follow_redirects = false;
        request.credentials = self.page.url.borrow().origin() == url.origin();
        request
    }

    /// Starts loading the modules `source` (the module at `url`) imports
    /// statically, so that they are on their way while the engine asks
    /// for them one by one.
    pub fn prefetch_imports(&self, url: &Url, source: &str) {
        if !catpaw_web::scripting::may_prefetch_module(&self.page, url) {
            return;
        }
        let mut prefetched = self.prefetched.borrow_mut();
        for specifier in static_imports(source) {
            if prefetched.len() >= MAX_PREFETCHED {
                return;
            }
            let Some(target) = resolve_module_specifier(&self.page, &specifier, url) else {
                continue;
            };
            if self
                .modules
                .borrow()
                .contains_key(&(target.to_string(), ModuleType::JavaScript))
                || !prefetched.insert(target.to_string())
            {
                continue;
            }
            if target.origin() == self.page.url.borrow().origin()
                && !self.page.config.sandbox_origin
            {
                catpaw_web::net::prefetch(&self.page, self.request(&target));
            }
        }
    }

    /// Fetches a module's source. Awaited inside the engine's job
    /// executor, which brings responses in while the imports of a module
    /// are all on their way.
    async fn fetch(&self, base: &Url, url: &Url, kind: ModuleType) -> JsResult<Vec<u8>> {
        let destination = match kind {
            ModuleType::Json => "json",
            ModuleType::Text => "text",
            ModuleType::Bytes => "bytes",
            ModuleType::Css => "style",
            ModuleType::JavaScript => "script",
        };
        let mut request = self.request(url);
        request.referrer = Some(base.clone());
        request.credentials = catpaw_web::scripting::module_credentials(&self.page, url, url);
        let snapshot = self.blobs.borrow_mut().remove(&(url.to_string(), kind));
        let response = match snapshot {
            Some(result) => result,
            None => catpaw_web::net::fetch_pending(&self.page, request, destination).await,
        }
        .map_err(|reason| load_error(format!("Failed to fetch module {url}: {reason}")))?;
        if !response.is_success() {
            return Err(load_error(format!(
                "Failed to fetch module {url}: HTTP {}",
                response.status
            )));
        }
        let mime = response.header("content-type").unwrap_or_default();
        if !kind.accepts(mime) {
            return Err(load_error(format!(
                "Invalid {kind:?} module MIME type at {url}: {mime}"
            )));
        }
        if let Some(value) = response.header("referrer-policy") {
            catpaw_web::scripting::module_response_policy(&self.page, url, value);
        }
        // Keep the body intact until we know how it will be consumed.
        Ok(response.body)
    }
}

impl PageModuleLoader {
    /// Fetches, parses and keeps the module at `url`.
    async fn load_fresh(
        &self,
        base: &Url,
        url: &Url,
        kind: ModuleType,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let source = self.fetch(base, url, kind).await.map_err(|e| {
            self.remember_error((url.to_string(), kind), e, true, &mut context.borrow_mut())
        })?;
        let module = self.instantiate(url, kind, source, context)?;
        self.modules
            .borrow_mut()
            .insert((url.to_string(), kind), module.clone());
        Ok(module)
    }

    fn instantiate(
        &self,
        url: &Url,
        kind: ModuleType,
        source: Vec<u8>,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        // Byte imports preserve the exact payload, including a leading
        // byte order mark and malformed UTF-8. Decode text only on demand.
        fn text(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
            let raw = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
            String::from_utf8_lossy(raw)
        }
        let module = match kind {
            ModuleType::Bytes => {
                let ctx = &mut **context.borrow_mut();
                let block =
                    boa_engine::builtins::array_buffer::ArrayBuffer::immutable_bytes(&source, ctx)?;
                let bytes =
                    boa_engine::object::builtins::JsUint8Array::from_array_buffer(block, ctx)?;
                Module::from_value_as_default(bytes.into(), ctx)
            }
            ModuleType::Json => {
                let text = text(&source);
                Module::parse_json(JsString::from(text.as_ref()), &mut context.borrow_mut())?
            }
            ModuleType::Text => {
                let text = text(&source);
                let value = boa_engine::JsValue::from(JsString::from(text.as_ref()));
                Module::from_value_as_default(value, &mut context.borrow_mut())
            }
            ModuleType::Css => {
                let text = text(&source);
                let ctx = &mut **context.borrow_mut();
                let sheet = rt::with_cx(ctx, |cx| {
                    if cx.page.workers.role().is_some() {
                        return Err(catpaw_js::Exception::type_error(
                            "CSS modules require a document",
                        ));
                    }
                    let id = <catpaw_web::Web as CSSStyleSheetImpl>::constructor(
                        cx,
                        CSSStyleSheetInit {
                            base_url: Some(url.to_string()),
                            media: MediaListOrString::String(String::new()),
                            disabled: false,
                        },
                    )?;
                    <catpaw_web::Web as CSSStyleSheetImpl>::replace_sync(
                        cx,
                        id,
                        text.into_owned(),
                    )?;
                    Ok(id)
                })
                .map_err(|e| rt::exception_to_js(e, ctx))?;
                let value = rt::runtime(ctx).wrap_object(sheet, ctx)?;
                Module::from_value_as_default(value, ctx)
            }
            ModuleType::JavaScript => {
                let text = text(&source);
                self.prefetch_imports(url, &text);
                let _span =
                    catpaw_web::profile::span_bytes("compile", || url.to_string(), text.len());
                Module::parse(
                    Source::from_bytes(text.as_bytes()).with_path(Path::new(url.as_str())),
                    None,
                    &mut context.borrow_mut(),
                )?
            }
        };
        Ok(module)
    }
}

impl ModuleLoader for PageModuleLoader {
    fn prepare_dynamic_import(
        self: Rc<Self>,
        referrer: &Referrer,
        request: &ModuleRequest,
    ) -> JsResult<()> {
        let kind = ModuleType::requested(request)?;
        if self.service.get() {
            return Err(load_error(
                "Dynamic imports are unavailable in service workers".into(),
            ));
        }
        if kind == ModuleType::Css && self.page.workers.role().is_some() {
            return Err(load_error("CSS modules require a document".into()));
        }
        let specifier = request.specifier().to_std_string_lossy();
        let base = referrer
            .path()
            .and_then(Path::to_str)
            .and_then(|s| Url::parse(s).ok())
            .unwrap_or_else(|| self.page.base_url());
        let Some(url) = resolve_module_specifier(&self.page, &specifier, &base) else {
            return Err(load_error("Unresolvable module specifier".into()));
        };
        if url.scheme() == "blob" {
            let key = (url.to_string(), kind);
            if !self.modules.borrow().contains_key(&key)
                && !self.errors.borrow().contains_key(&key)
                && !self.loading.borrow().contains_key(&key)
                && let std::collections::hash_map::Entry::Vacant(entry) =
                    self.blobs.borrow_mut().entry(key)
                && let Some(snapshot) = catpaw_web::net::local_response(&self.page, &url)
            {
                entry.insert(snapshot);
            }
        }
        Ok(())
    }

    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        // Dynamic import validates options in prepare_dynamic_import.
        // An unsupported static attribute is a syntax error before resolution.
        if request
            .attributes()
            .iter()
            .any(|a| a.key().to_std_string_lossy() != "type")
        {
            return Err(JsNativeError::syntax()
                .with_message("Unsupported import attribute")
                .into());
        }
        let specifier = request.specifier().to_std_string_lossy();
        // Scripts and modules are compiled with their URL as their path.
        let base = referrer
            .path()
            .and_then(Path::to_str)
            .and_then(|path| Url::parse(path).ok())
            .unwrap_or_else(|| self.page.base_url());
        let url = resolve_module_specifier(&self.page, &specifier, &base).ok_or_else(|| {
            load_error(format!(
                "Failed to resolve module specifier \"{specifier}\""
            ))
        })?;

        let kind = ModuleType::requested(&request)?;
        if kind == ModuleType::Css && self.page.workers.role().is_some() {
            return Err(load_error("CSS modules require a document".into()));
        }
        catpaw_web::scripting::module_credentials(&self.page, &base, &url);
        let owner = match &referrer {
            Referrer::Module(m) => m.realm(),
            Referrer::Script(s) => s.realm(),
            Referrer::Realm(r) => r,
        };
        if owner.is_shadow() {
            if kind == ModuleType::Css {
                return Err(load_error("CSS modules require a document".into()));
            }
            let id = format!("{kind:?}|{url}");
            if let Some(cached) = owner.shadow_import(&id) {
                return cached;
            }
            let bytes = self.fetch(&base, &url, kind).await?;
            // Concurrent loads can complete while the network is pending.
            // Parse once, and never hold a context borrow over an await.
            if let Some(cached) = owner.shadow_import(&id) {
                return cached;
            }
            let previous = context.borrow_mut().enter_realm(owner.clone());
            let result = self.instantiate(&url, kind, bytes, context);
            context.borrow_mut().enter_realm(previous);
            owner.remember_shadow_import(id, &result);
            return result;
        }
        let key = (url.to_string(), kind);
        if let Some(error) = self.errors.borrow().get(&key) {
            return Err(error.clone());
        }
        let cached = self.modules.borrow().get(&key).cloned();
        if let Some(module) = cached {
            return Ok(module);
        }

        // Imports load side by side: one of the same URL, under way for
        // another import (of this module or another), is waited for, so
        // that a URL is one module.
        let slot = {
            let mut loading = self.loading.borrow_mut();
            match loading.get(&key) {
                Some(theirs) => Err(theirs.clone()),
                None => {
                    let mine = Rc::new(RefCell::new(None));
                    loading.insert(key.clone(), mine.clone());
                    Ok(mine)
                }
            }
        };
        let slot = match slot {
            Ok(mine) => mine,
            Err(theirs) => return LoadResult(theirs).await,
        };
        let result = self
            .load_fresh(&base, &url, kind, context)
            .await
            .map_err(|error| {
                if error
                    .as_opaque()
                    .is_some_and(|value| self.fetch_failed(value))
                {
                    error
                } else {
                    self.remember_error(key.clone(), error, false, &mut context.borrow_mut())
                }
            });
        self.loading.borrow_mut().remove(&key);
        *slot.borrow_mut() = Some(result.clone());
        result
    }

    fn init_import_meta(
        self: Rc<Self>,
        import_meta: &JsObject,
        module: &Module,
        context: &mut Context,
    ) {
        if let Some(url) = module.path().and_then(Path::to_str) {
            let _ = import_meta.create_data_property_or_throw(
                js_string!("url"),
                JsString::from(url),
                context,
            );
            let resolve = NativeFunction::from_copy_closure_with_captures(
                |_, args, base, ctx| {
                    let specifier = rt::string_from_js(rt::arg(args, 0), ctx)?;
                    let base = Url::parse(&base.to_std_string_lossy())
                        .map_err(|_| load_error("Invalid module URL".into()))?;
                    let page = &rt::runtime(ctx).page;
                    let found =
                        resolve_module_specifier(page, &specifier, &base).ok_or_else(|| {
                            load_error(format!("Unresolved module specifier: {specifier}"))
                        })?;
                    Ok(JsString::from(found.as_str()).into())
                },
                JsString::from(url),
            );
            let function = FunctionObjectBuilder::new(context.realm(), resolve)
                .name(js_string!("resolve"))
                .length(1)
                .constructor(false)
                .build();
            let _ =
                import_meta.create_data_property_or_throw(js_string!("resolve"), function, context);
        }
    }
}
