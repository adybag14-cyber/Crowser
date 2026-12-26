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
            Self::Json => {
                matches!(essence.as_str(), "application/json" | "text/json")
                    || (essence.contains('/') && essence.ends_with("+json"))
            }
            Self::Css => essence == "text/css",
        }
    }
}

/// A module map is keyed by both the resolved URL and the requested type.
/// A successful JSON import must not satisfy a JavaScript import of that URL.
pub struct PageModuleLoader {
    page: Rc<PageState>,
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
            modules: RefCell::new(HashMap::new()),
            loading: RefCell::new(HashMap::new()),
            prefetched: RefCell::new(HashSet::new()),
        }
    }

    /// Records the module a script element was evaluated as, so that an
    /// import of the same URL does not load it a second time.
    pub fn register(&self, url: &str, module: Module) {
        self.modules
            .borrow_mut()
            .entry((url.to_string(), ModuleType::JavaScript))
            .or_insert(module);
    }

    fn request(&self, url: &Url) -> NetRequest {
        let mut request = NetRequest::get(url.clone(), RequestKind::Script);
        request.referrer = Some(self.page.url.borrow().clone());
        request
    }

    /// Starts loading the modules `source` (the module at `url`) imports
    /// statically, so that they are on their way while the engine asks
    /// for them one by one.
    pub fn prefetch_imports(&self, url: &Url, source: &str) {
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
            catpaw_web::net::prefetch(&self.page, self.request(&target));
        }
    }

    /// Fetches a module's source. Awaited inside the engine's job
    /// executor, which brings responses in while the imports of a module
    /// are all on their way.
    async fn fetch(&self, url: &Url, kind: ModuleType) -> JsResult<String> {
        let request = self.request(url);
        let response = catpaw_web::net::fetch_pending(&self.page, request)
            .await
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
        // Modules are always UTF-8.
        let text = String::from_utf8_lossy(&response.body);
        Ok(text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string())
    }
}

impl PageModuleLoader {
    /// Fetches, parses and keeps the module at `url`.
    async fn load_fresh(
        &self,
        url: &Url,
        kind: ModuleType,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let text = self.fetch(url, kind).await?;
        let module = match kind {
            ModuleType::Json => {
                Module::parse_json(JsString::from(text.as_str()), &mut context.borrow_mut())?
            }
            ModuleType::Css => {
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
                    <catpaw_web::Web as CSSStyleSheetImpl>::replace_sync(cx, id, text)?;
                    Ok(id)
                })
                .map_err(|e| rt::exception_to_js(e, ctx))?;
                let value = rt::runtime(ctx).wrap_object(sheet, ctx)?;
                Module::from_value_as_default(value, ctx)
            }
            ModuleType::JavaScript => {
                self.prefetch_imports(url, &text);
                let _span =
                    catpaw_web::profile::span_bytes("compile", || url.to_string(), text.len());
                Module::parse(
                    Source::from_bytes(&text).with_path(Path::new(url.as_str())),
                    None,
                    &mut context.borrow_mut(),
                )?
            }
        };
        self.modules
            .borrow_mut()
            .insert((url.to_string(), kind), module.clone());
        Ok(module)
    }
}

impl ModuleLoader for PageModuleLoader {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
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
        let key = (url.to_string(), kind);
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
        let result = self.load_fresh(&url, kind, context).await;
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
