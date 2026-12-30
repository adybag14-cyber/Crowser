//! Reusable compilation of short, static browser setup expressions.
//!
//! A template has a detached empty global scope. Its code is never run.
//! All JS values, contexts, environments and object shapes are created
//! by the target realm. No source supplied at runtime can be registered.

use super::{Inner, Script, ScriptPhase, SourceText};
use crate::{
    Context, HostDefined, JsResult,
    vm::{CodeBlock, Constant, InlineCache, opcode::RecordLayout},
};
use boa_ast::scope::{Scope, ScopeCopy};
use boa_gc::{Gc, GcRefCell};
use boa_parser::Source;
use std::{cell::RefCell, path::Path};

type Key = (Option<&'static str>, &'static str);
struct Template {
    key: Key,
    source: SourceText,
    code: Gc<CodeBlock>,
}

thread_local! {
    static SOURCES:RefCell<Vec<Key>>=const {RefCell::new(Vec::new())};
    // Initialized only after the VM and thread-local collector are live.
    static COMPILED:RefCell<Vec<Template>>=const {RefCell::new(Vec::new())};
}

fn fresh(code: &CodeBlock, scopes: &mut ScopeCopy) -> Gc<CodeBlock> {
    let mut copy = code.clone();
    copy.debug_id = CodeBlock::get_next_codeblock_id();
    copy.leaf = std::cell::OnceCell::new();
    for entry in &mut copy.ic {
        *entry = InlineCache::new(entry.name.clone());
    }
    for locator in &mut copy.bindings {
        scopes.relocate(locator);
    }
    for constant in &mut copy.constants {
        match constant {
            Constant::Scope(scope) => *scope = scopes.copy_scope(scope),
            Constant::Function(body) => *body = fresh(body, scopes),
            Constant::Record(record) => **record = RecordLayout::new(record.fields.clone()),
            Constant::BigInt(_) | Constant::String(_) | Constant::Cases(_) => {}
        }
    }
    Gc::new(copy)
}

impl Script {
    /// Opt in a static, non-user-supplied expression such as the realm
    /// bootstrap. Only exact source and path matches can reuse compilation.
    pub fn register_host_expression(path: Option<&'static str>, source: &'static str) {
        if source.len() > 32768 || source.as_bytes().contains(&b'`') {
            return;
        }
        let key = (path, source);
        SOURCES.with(|sources| {
            let mut sources = sources.borrow_mut();
            if sources.len() < 8 && !sources.contains(&key) {
                sources.push(key);
            }
        });
    }

    /// Compile a registered, isolated host expression. Any other source,
    /// context with global bindings, or different compiler mode follows
    /// the normal parser. Every evaluation creates its own closures.
    pub fn parse_host_expression(
        source: &str,
        path: Option<&str>,
        ctx: &mut Context,
    ) -> JsResult<Self> {
        let parse = |ctx: &mut Context| {
            let src = Source::from_bytes(source);
            let src = match path {
                Some(p) => src.with_path(Path::new(p)),
                None => src,
            };
            Self::parse(src, None, ctx)
        };
        if ctx.is_strict()
            || ctx.optimizer_options() != crate::optimizer::OptimizerOptions::OPTIMIZE_ALL
            || cfg!(any(feature = "trace", feature = "fuzz"))
        {
            return parse(ctx);
        }
        let Some(key) = SOURCES.with(|s| {
            s.borrow()
                .iter()
                .find(|&&(p, t)| p == path && t == source)
                .copied()
        }) else {
            return parse(ctx);
        };
        let Some(mut scopes) = ScopeCopy::new(ctx.realm().scope().clone()) else {
            return parse(ctx);
        };
        let cached = COMPILED.with(|c| {
            c.borrow()
                .iter()
                .find(|t| t.key == key)
                .map(|t| (t.code.clone(), t.source.clone()))
        });
        if let Some((code, source_text)) = cached {
            let _ = ctx.next_parser_identifier();
            let code = fresh(&code, &mut scopes);
            return Ok(Self {
                inner: Gc::new(Inner {
                    realm: ctx.realm().clone(),
                    phase: GcRefCell::new(ScriptPhase::Codeblock(code)),
                    source_text,
                    loaded_modules: GcRefCell::default(),
                    host_defined: HostDefined::default(),
                    muted_errors: std::cell::Cell::new(false),
                    path: path.map(Into::into),
                }),
            });
        }
        let script = parse(ctx)?;
        if script.is_single_expression() && ctx.realm().scope().num_bindings() == 0 {
            let block = script.codeblock(ctx)?;
            if block.global_lexs.is_empty()
                && block.global_fns.is_empty()
                && block.global_vars.is_empty()
            {
                let mut detached = ScopeCopy::new(Scope::new_global()).expect("new empty scope");
                let template = Template {
                    key,
                    source: script.get_source(),
                    code: fresh(&block, &mut detached),
                };
                COMPILED.with(|c| c.borrow_mut().push(template));
            }
        }
        Ok(script)
    }
}
