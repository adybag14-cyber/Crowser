//! A page's WebAssembly values. Only validated binary modules reach the
//! interpreter. Only bindings supplied by the page can be imported.
use super::*;

#[path = "wasm_references.rs"]
mod references;
use wasmi::{
    Config, EnforcedLimits, Engine, ExternType, Instance, Module, ResourceLimiter, ResumableCall,
    Store, Val, ValType,
};

// Wasmi payloads never contain JS values. Keep callbacks in traced storage
// on the instance, outside the native interpreter.
#[derive(Trace, Finalize, JsData)]
struct Compiled {
    #[unsafe_ignore_trace]
    module: Module,
    #[unsafe_ignore_trace]
    tags: Vec<TagBinding>,
    #[unsafe_ignore_trace]
    bytes: Vec<u8>,
    constants: Option<JsString>,
}

#[derive(Trace, Finalize, JsData)]
struct Running {
    memories: Vec<MemoryView>,
    globals: Vec<GlobalView>,
    tables: Vec<TableView>,
    lookup_func: JsObject,
    table_writes: bool,
    refs: boa_gc::GcRefCell<Vec<ExternalValue>>,
    wrap_func: JsObject,
    imports: boa_gc::GcRefCell<Vec<Option<CallTarget>>>,
    #[unsafe_ignore_trace]
    store: RefCell<Store<Execution>>,
    #[unsafe_ignore_trace]
    // Imported tables can keep functions alive even if a later segment
    // traps. Only a successful instantiation exposes named exports.
    instance: Option<Instance>,
}

#[derive(Clone, Trace, Finalize)]
enum CallTarget {
    JavaScript(JsObject),
    WebAssembly(JsObject, String),
    Gc(JsObject, String),
}

#[derive(Trace, Finalize)]
struct ExternalValue {
    value: JsValue,
    #[unsafe_ignore_trace]
    reference: wasmi::ExternRef,
}

#[derive(Trace, Finalize, JsData)]
struct FuncReference {
    owner: JsObject,
    #[unsafe_ignore_trace]
    func: wasmi::Func,
}

fn owner(object: &JsObject) -> JsObject {
    object
        .downcast_ref::<FuncReference>()
        .map_or_else(|| object.clone(), |r| r.owner.clone())
}

fn guest_function(object: &JsObject, name: &str) -> JsResult<(wasmi::Func, wasmi::FuncType)> {
    if let Some(reference) = object.downcast_ref::<FuncReference>() {
        let running = reference
            .owner
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        return Ok((reference.func, reference.func.ty(&*running.store.borrow())));
    }
    let running = object
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    let store = running.store.borrow();
    let func = running
        .instance
        .ok_or_else(illegal_invocation)?
        .get_func(&*store, name)
        .ok_or_else(illegal_invocation)?;
    Ok((func, func.ty(&*store)))
}

struct Execution {
    bytes: usize,
    pending_growth: usize,
    callback: Option<(usize, Vec<Val>)>,
}

const MAX_BYTES: usize = 16 * 1024 * 1024;
const FUEL: u64 = 10_000_000;

const MAX_MEMORIES: usize = 16;

// Charge the whole instance against the browser's existing byte budget.
// A failed grow must release its reservation before the next request.
impl ResourceLimiter for Execution {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, wasmi::errors::LimiterError> {
        self.pending_growth = 0;
        let delta = desired.saturating_sub(current);
        if maximum.is_some_and(|max| desired > max)
            || self.bytes.saturating_add(delta)
                > boa_engine::builtins::array_buffer::ArrayBuffer::WASM_LIMIT as usize
        {
            return Ok(false);
        }
        self.pending_growth = delta;
        self.bytes += delta;
        Ok(true)
    }

    fn memory_grow_failed(
        &mut self,
        _: &wasmi::errors::MemoryError,
    ) -> Result<(), wasmi::errors::LimiterError> {
        self.bytes -= std::mem::take(&mut self.pending_growth);
        Ok(())
    }

    fn table_growing(
        &mut self,
        _: usize,
        desired: usize,
        _: Option<usize>,
    ) -> Result<bool, wasmi::errors::LimiterError> {
        Ok(desired <= 65536)
    }

    fn instances(&self) -> usize {
        1
    }
    fn memories(&self) -> usize {
        MAX_MEMORIES
    }
    fn tables(&self) -> usize {
        8
    }
}

fn configured_engine(limits: EnforcedLimits) -> Engine {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .wasm_multi_memory(true)
        .wasm_extended_const(true)
        .wasm_tail_call(true)
        .wasm_simd(true)
        .wasm_relaxed_simd(true)
        .wasm_multi_value(true)
        .wasm_reference_types(true)
        .wasm_bulk_memory(true)
        .wasm_sign_extension(true)
        .wasm_mutable_global(true)
        .wasm_saturating_float_to_int(true)
        .wasm_memory64(true)
        .enforced_limits(limits);
    Engine::new(&config)
}

fn engine() -> Engine {
    configured_engine(EnforcedLimits::strict())
}

/// A dense collection of short exports can have a small fixed compilation
/// cost even when the average function body is only a handful of bytes.
/// Bound both the encoded input and the expanded counts (notably locals)
/// before allowing this separate resource class. Validation is still done
/// by Wasmi on the original binary, with fuel and store limits unchanged.
fn small_module(bytes: &[u8]) -> Option<()> {
    use wasmparser::{Encoding, Parser, Payload, TypeRef};
    if bytes.len() > 32 * 1024 {
        return None;
    }
    let mut funcs = 0u32;
    let mut globals = 0u32;
    let mut memories = 0u32;
    let mut tables = 0u32;
    let mut types = 0u32;
    let mut code = 0u32;
    let mut local_slots = 0u32;
    let mut sig_slots = 0usize;
    for item in Parser::new(0).parse_all(bytes) {
        match item.ok()? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            }
            | Payload::End(_)
            | Payload::CustomSection(_)
            | Payload::StartSection { .. } => {}
            Payload::TypeSection(s) => {
                types = types.checked_add(s.count())?;
                if types > 512 {
                    return None;
                }
                for ty in s.into_iter_err_on_gc_types() {
                    let ty = ty.ok()?;
                    let (a, b) = (ty.params().len(), ty.results().len());
                    if a > 256 || b > 256 {
                        return None;
                    }
                    sig_slots += a + b;
                    if sig_slots > 4096 {
                        return None;
                    }
                }
            }
            Payload::ImportSection(s) if s.count() <= 128 => {
                for entry in s {
                    match entry.ok()?.ty {
                        TypeRef::Func(_) => funcs += 1,
                        TypeRef::Table(_) => tables += 1,
                        TypeRef::Memory(_) => memories += 1,
                        TypeRef::Global(_) => globals += 1,
                        _ => return None,
                    }
                }
            }
            Payload::FunctionSection(s) => funcs = funcs.checked_add(s.count())?,
            Payload::TableSection(s) => tables = tables.checked_add(s.count())?,
            Payload::GlobalSection(s) => globals = globals.checked_add(s.count())?,
            Payload::MemorySection(s) => memories = memories.checked_add(s.count())?,
            Payload::ExportSection(s) if s.count() <= 1024 => {}
            Payload::ElementSection(s) if s.count() <= 128 => {}
            Payload::DataSection(s) if s.count() <= 256 => {}
            Payload::DataCountSection { count, .. } if count <= 256 => {}
            Payload::CodeSectionStart { count, size, .. } if count <= 512 && size <= 24 * 1024 => {
                code = count
            }
            Payload::CodeSectionEntry(body) => {
                code = code.checked_sub(1)?;
                let mut locals = 0u32;
                for group in body.get_locals_reader().ok()? {
                    locals = locals.checked_add(group.ok()?.0)?;
                    if locals > 1024 {
                        return None;
                    }
                }
                local_slots = local_slots.checked_add(locals)?;
                if local_slots > 8192 {
                    return None;
                }
            }
            _ => return None,
        }
        if funcs > 512 || globals > 256 || memories > MAX_MEMORIES as u32 || tables > 8 {
            return None;
        }
    }
    (code == 0 && (funcs > 0 || memories > 1)).then_some(())
}

fn checked_module<T>(
    engine: &Engine,
    bytes: &[u8],
    process: impl Fn(&Engine, &[u8]) -> Result<T, wasmi::Error>,
) -> Result<T, wasmi::Error> {
    use wasmi::errors::{EnforcedLimitsError, ErrorKind};
    match process(engine, bytes) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::UserLimits(
                    EnforcedLimitsError::MinAvgBytesPerFunction { .. }
                        | EnforcedLimitsError::TooManyMemories { .. }
                        | EnforcedLimitsError::TooManyParameters { .. }
                        | EnforcedLimitsError::TooManyResults { .. }
                )
            ) && small_module(bytes).is_some() =>
        {
            process(&configured_engine(EnforcedLimits::default()), bytes)
        }
        outcome => outcome,
    }
}

fn write_length(out: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        out.push((n as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

// Tags have their own index space. A module can define, import and
// re-export them without throwing or catching. Link those descriptors in
// JS and leave every instruction untouched for Wasmi to validate.
struct TagBinding {
    position: usize,
    module: Option<String>,
    name: String,
    index: u32,
    signature: String,
}

fn split_tags(bytes: &[u8]) -> Option<(Vec<u8>, Vec<TagBinding>)> {
    use wasmparser::{
        BinaryReader, Export, ExternalKind, Import, TagType, TypeRef, TypeSectionReader,
    };
    if bytes.len() > 32 * 1024 {
        return None;
    }
    let mut reader = BinaryReader::new(bytes.get(8..)?, 8);
    let mut out = bytes[..8].to_vec();
    let mut signatures = Vec::new();
    let mut tags = Vec::new();
    let mut bindings = Vec::new();
    while !reader.eof() {
        let start = reader.original_position();
        let id = reader.read_u8().ok()?;
        let mut section = reader.read_reader().ok()?;
        match id {
            1 => {
                for ty in TypeSectionReader::new(section)
                    .ok()?
                    .into_iter_err_on_gc_types()
                {
                    signatures.push(ty.ok()?);
                }
            }
            13 => {
                for _ in 0..section.read_var_u32().ok()? {
                    tags.push(section.read::<TagType>().ok()?.func_type_idx);
                }
                continue;
            }
            2 | 7 => {
                let count = section.read_var_u32().ok()? as usize;
                let mut kept = Vec::new();
                let mut n = 0;
                for position in 0..count {
                    let at = section.original_position();
                    let (module, name, index) = if id == 2 {
                        let entry = section.read::<Import>().ok()?;
                        let index = if let TypeRef::Tag(ty) = entry.ty {
                            tags.push(ty.func_type_idx);
                            Some(tags.len() as u32 - 1)
                        } else {
                            None
                        };
                        (Some(entry.module), entry.name, index)
                    } else {
                        let entry = section.read::<Export>().ok()?;
                        (
                            None,
                            entry.name,
                            (entry.kind == ExternalKind::Tag).then_some(entry.index),
                        )
                    };
                    if let Some(index) = index {
                        let ty = signatures.get(*tags.get(index as usize)? as usize)?;
                        if ty.params().len() > 256 || bindings.len() >= 128 {
                            return None;
                        }
                        let params = ty
                            .params()
                            .iter()
                            .map(|v| v.to_string())
                            .collect::<Vec<_>>();
                        if !params.iter().all(|s| {
                            matches!(
                                s.as_str(),
                                "i32" | "i64" | "f32" | "f64" | "externref" | "funcref" | "v128"
                            )
                        }) {
                            return None;
                        }
                        bindings.push(TagBinding {
                            position,
                            module: module.map(str::to_owned),
                            name: name.to_owned(),
                            index,
                            signature: params.join(","),
                        });
                    } else {
                        n += 1;
                        kept.extend_from_slice(&bytes[at..section.original_position()]);
                    }
                }
                let mut payload = Vec::new();
                write_length(&mut payload, n);
                payload.extend(kept);
                out.push(id);
                write_length(&mut out, payload.len());
                out.extend(payload);
                continue;
            }
            _ => {}
        }
        out.extend_from_slice(&bytes[start..reader.original_position()]);
    }
    (!tags.is_empty()).then_some((out, bindings))
}

// Wasmi already propagates the original thrown JS value through a host
// call. A legacy catch that only discards the payload and rethrows has no
// observable effect. A private, unexported tag cannot be raised by a host
// when the module contains no throw instruction. Preserve the label depth
// and result signature by lowering these transparent tries to plain blocks.
fn transparent_handlers(bytes: &[u8]) -> Option<Vec<u8>> {
    use wasmparser::{ExternalKind, Operator as Op, Parser, Payload, TypeRef};
    let mut out = bytes.to_vec();
    let mut changed = false;
    let mut private = true;
    for part in Parser::new(0).parse_all(bytes) {
        match part.ok()? {
            Payload::ImportSection(imports) => {
                for i in imports {
                    private &= !matches!(i.ok()?.ty, TypeRef::Tag(_));
                }
            }
            Payload::ExportSection(exports) => {
                for e in exports {
                    private &= e.ok()?.kind != ExternalKind::Tag;
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().ok()?;
                let mut inside = false;
                let mut handler = None;
                let mut rethrow = false;
                let mut unreachable = false;
                while !reader.eof() {
                    let start = reader.original_position();
                    let op = reader.read().ok()?;
                    match op {
                        Op::Try { .. } if !inside => {
                            inside = true;
                            out[start] = 0x02; // block, with the same block type
                            changed = true;
                        }
                        Op::Try { .. }
                        | Op::Delegate { .. }
                        | Op::TryTable { .. }
                        | Op::Throw { .. }
                        | Op::ThrowRef => return None,
                        Op::If { .. } | Op::Loop { .. } | Op::Block { .. } if inside => {
                            return None;
                        }
                        Op::Catch { .. } | Op::CatchAll if inside && handler.is_none() => {
                            handler = Some(start);
                            unreachable = private && matches!(op, Op::Catch { .. });
                        }
                        Op::Catch { .. } | Op::CatchAll => return None,
                        Op::End if inside => {
                            if let Some(begin) = handler.take() {
                                if !unreachable && !rethrow {
                                    return None;
                                }
                                out[begin..start].fill(0x01); // nop
                            }
                            inside = false;
                            rethrow = false;
                            unreachable = false;
                        }
                        Op::Rethrow { relative_depth: 0 } if handler.is_some() => rethrow = true,
                        Op::Drop | Op::Nop => {}
                        _ if handler.is_some() && !unreachable => return None,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    changed.then_some(out)
}

fn adapt_module(bytes: &[u8]) -> Option<(Vec<u8>, Vec<TagBinding>)> {
    if let Some(data) = references::adapt(bytes) {
        return Some((data, Vec::new()));
    }
    if bytes.len() > 32 * 1024 {
        return None;
    }
    let features =
        wasmparser::WasmFeatures::default() | wasmparser::WasmFeatures::LEGACY_EXCEPTIONS;
    wasmparser::Validator::new_with_features(features)
        .validate_all(bytes)
        .ok()?;
    if let Some(lowered) = transparent_handlers(bytes) {
        return split_tags(&lowered).or_else(|| Some((lowered, Vec::new())));
    }
    split_tags(bytes).or_else(|| lower_function_refs(bytes).map(|data| (data, Vec::new())))
}

// Wasmi has funcref but no typed function references. In a closed table
// and local block the extra type is purely a static constraint. Validate
// the original first and lower only those representations for which the
// interpreter can still enforce every dynamic check.
fn lower_function_refs(bytes: &[u8]) -> Option<Vec<u8>> {
    use wasmparser::{
        BinaryReader, BlockType, ExternalKind, HeapType, Operator, Parser, Payload, RefType,
        TypeRef,
    };
    let mut changes = Vec::new();
    let mut functions = Vec::new();
    let mut changed_results = Vec::new();
    let mut edits = Vec::new();
    let mut tables = 0;
    let mut internal = Vec::new();
    let mut indirect = std::collections::HashSet::new();
    let mut signatures = Vec::new();
    let mut static_tables = true;
    let mut targets = std::collections::HashSet::new();
    let mut initializers = Vec::new();
    let mut init_count = 0;
    let mut literals = Vec::new();
    let mut shifted_elements = false;
    for item in Parser::new(0).parse_all(bytes) {
        match item.ok()? {
            Payload::TypeSection(types) => {
                let start = types.original_position();
                let mut reader = BinaryReader::new(&bytes[start..types.range().end], start);
                for ty in types.into_iter_err_on_gc_types() {
                    let ty = ty.ok()?;
                    if reader.read_u8().ok()? != 0x60 {
                        return None;
                    }
                    for _ in 0..reader.read_var_u32().ok()? {
                        reader.read::<wasmparser::ValType>().ok()?;
                    }
                    let before = changes.len();
                    for _ in 0..reader.read_var_u32().ok()? {
                        let pos = reader.original_position();
                        if let wasmparser::ValType::Ref(r) = reader.read().ok()?
                            && matches!(r.heap_type(), HeapType::Concrete(_))
                        {
                            changes.push((pos..reader.original_position(), vec![0x70]));
                        }
                    }
                    changed_results.push(changes.len() != before);
                    if ty.params().len() > 256 || ty.results().len() > 256 {
                        return None;
                    }
                    signatures.push(ty);
                }
            }
            Payload::ImportSection(imports) => {
                for entry in imports {
                    match entry.ok()?.ty {
                        TypeRef::Func(i) => {
                            if *changed_results.get(i as usize)? {
                                return None;
                            }
                            functions.push(i)
                        }
                        TypeRef::Table(_) => {
                            tables += 1;
                            static_tables = false;
                        }
                        TypeRef::Global(_) => literals.push(None),
                        _ => {}
                    }
                }
            }
            Payload::FunctionSection(section) => {
                for index in section {
                    functions.push(index.ok()?);
                }
            }
            Payload::TableSection(section) => {
                for table in section.into_iter_with_offsets() {
                    let (at, table) = table.ok()?;
                    if let wasmparser::TableInit::Expr(expr) = table.init {
                        // An explicit ref.func initializer of a private table
                        // is equivalent to an active segment before all user
                        // segments, provided element indices aren't observed.
                        if table.ty.table64
                            || table.ty.shared
                            || table.ty.initial > 256
                            || init_count >= 8
                        {
                            return None;
                        }
                        let mut ops = expr.get_operators_reader();
                        let Operator::RefFunc { function_index } = ops.read().ok()? else {
                            return None;
                        };
                        if !matches!(ops.read().ok()?, Operator::End) || !ops.eof() {
                            return None;
                        }
                        targets.insert(function_index);
                        let mut decl = vec![0x70, u8::from(table.ty.maximum.is_some())];
                        write_length(&mut decl, table.ty.initial as usize);
                        if let Some(max) = table.ty.maximum {
                            write_length(&mut decl, max as usize);
                        }
                        changes.push((at..ops.original_position(), decl));
                        internal.push(tables);
                        initializers.push(2);
                        write_length(&mut initializers, tables as usize);
                        initializers.extend([0x41, 0, 0x0b, 0]);
                        write_length(&mut initializers, table.ty.initial as usize);
                        for _ in 0..table.ty.initial {
                            write_length(&mut initializers, function_index as usize);
                        }
                        init_count += 1;
                    } else if matches!(table.ty.element_type.heap_type(), HeapType::Concrete(_)) {
                        let mut r = BinaryReader::new(&bytes[at..], at);
                        r.read::<RefType>().ok()?;
                        changes.push((at..r.original_position(), vec![0x70]));
                        internal.push(tables);
                    }
                    tables += 1;
                }
            }
            Payload::GlobalSection(section) => {
                for g in section {
                    let g = g.ok()?;
                    let mut ops = g.init_expr.get_operators_reader();
                    let start = ops.original_position();
                    let literal = matches!(
                        ops.read().ok()?,
                        Operator::I32Const { .. } | Operator::I64Const { .. }
                    );
                    let end = ops.original_position();
                    literals.push(
                        (literal && !g.ty.mutable && matches!(ops.read().ok()?, Operator::End))
                            .then_some(start..end),
                    );
                }
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.ok()?;
                    if e.kind == ExternalKind::Table {
                        if internal.contains(&e.index) {
                            return None;
                        }
                        static_tables = false;
                    }
                    if e.kind == ExternalKind::Func
                        && *changed_results.get(*functions.get(e.index as usize)? as usize)?
                    {
                        return None;
                    }
                }
            }
            Payload::ElementSection(section) => {
                if init_count > 0 {
                    let mut prefix = Vec::new();
                    write_length(&mut prefix, section.count() as usize + init_count);
                    prefix.append(&mut initializers);
                    changes.push((section.range().start..section.original_position(), prefix));
                    shifted_elements = true;
                }
                for e in section.into_iter_with_offsets() {
                    let (at, elem) = e.ok()?;
                    if let wasmparser::ElementKind::Active { offset_expr, .. } = &elem.kind {
                        let mut ops = offset_expr.get_operators_reader();
                        while !ops.eof() {
                            let (op, pos) = ops.read_with_offset().ok()?;
                            if let Operator::GlobalGet { global_index } = op
                                && let Some(range) = literals.get(global_index as usize)?
                            {
                                changes.push((
                                    pos..ops.original_position(),
                                    bytes[range.clone()].to_vec(),
                                ));
                            }
                        }
                    }
                    if let wasmparser::ElementItems::Functions(items) = &elem.items {
                        for f in items.clone() {
                            targets.insert(f.ok()?);
                        }
                    } else if let wasmparser::ElementItems::Expressions(ty, items) = elem.items {
                        for item in items {
                            let expr = item.ok()?;
                            let mut ops = expr.get_operators_reader();
                            match ops.read().ok()? {
                                Operator::RefFunc { function_index } => {
                                    targets.insert(function_index);
                                }
                                Operator::RefNull { .. } => {}
                                _ => static_tables = false,
                            }
                            if !matches!(ops.read().ok()?, Operator::End) {
                                static_tables = false
                            }
                        }
                        if ty != RefType::FUNC && !matches!(ty.heap_type(), HeapType::Concrete(_)) {
                            continue;
                        }
                        let mut r = BinaryReader::new(&bytes[at..], at);
                        let flags = r.read_var_u32().ok()?;
                        if flags & 3 == 2 {
                            r.read_var_u32().ok()?;
                        }
                        if flags & 1 == 0 {
                            r.read::<wasmparser::ConstExpr>().ok()?;
                        }
                        let pos = r.original_position();
                        r.read::<RefType>().ok()?;
                        changes.push((pos..r.original_position(), vec![0x70]));
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut ops = body.get_operators_reader().ok()?;
                while !ops.eof() {
                    let (op, pos) = ops.read_with_offset().ok()?;
                    match op {
                        Operator::Block { blockty }
                        | Operator::Loop { blockty }
                        | Operator::If { blockty } => {
                            if let BlockType::Type(wasmparser::ValType::Ref(r)) = blockty
                                && matches!(r.heap_type(), HeapType::Concrete(_))
                            {
                                changes.push((pos + 1..ops.original_position(), vec![0x70]));
                            }
                        }
                        Operator::RefNull {
                            hty: HeapType::Concrete(_),
                        } => changes.push((pos + 1..ops.original_position(), vec![0x70])),
                        Operator::CallIndirect { type_index, .. }
                        | Operator::ReturnCallIndirect { type_index, .. } => {
                            indirect.insert(type_index);
                        }
                        Operator::TableInit { .. } | Operator::ElemDrop { .. }
                            if shifted_elements =>
                        {
                            return None;
                        }
                        Operator::TableInit { .. }
                        | Operator::TableSet { .. }
                        | Operator::TableGrow { .. }
                        | Operator::TableCopy { .. }
                        | Operator::TableFill { .. } => static_tables = false,
                        Operator::CallRef { .. } | Operator::ReturnCallRef { .. } => return None,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    // Erasing a result type must not make a different signature pass
    // an indirect call's runtime type check.
    if changes.is_empty() || !initializers.is_empty() {
        return None;
    }
    if !indirect.is_empty() && changed_results.contains(&true) {
        if !static_tables || targets.len() > 512 || indirect.len() > 128 {
            return None;
        }
        for index in indirect {
            let expected = signatures.get(index as usize)?;
            for target in &targets {
                let actual = signatures.get(*functions.get(*target as usize)? as usize)?;
                if actual != expected
                    && actual.params() == expected.params()
                    && actual.results().len() == expected.results().len()
                    && actual
                        .results()
                        .iter()
                        .zip(expected.results())
                        .all(|(a, b)| a == b || (a.is_reference_type() && b.is_reference_type()))
                {
                    return None;
                }
            }
        }
    }
    // Re-encode body and section lengths. All other bytes, including
    // immediates, names and custom sections, are copied untouched.
    let mut pending = changes.into_iter().peekable();
    let mut copy = |out: &mut Vec<u8>, mut start: usize, end: usize| -> Option<()> {
        while pending.peek().is_some_and(|(span, _)| span.start < end) {
            let (span, replacement) = pending.next()?;
            out.extend_from_slice(bytes.get(start..span.start)?);
            out.extend(replacement);
            start = span.end;
        }
        out.extend_from_slice(bytes.get(start..end)?);
        Some(())
    };
    let mut reader = BinaryReader::new(&bytes[8..], 8);
    edits.extend_from_slice(&bytes[..8]);
    while !reader.eof() {
        let id = reader.read_u8().ok()?;
        let size = reader.read_var_u32().ok()? as usize;
        let at = reader.original_position();
        let section = reader.read_bytes(size).ok()?;
        let mut payload = Vec::new();
        if id == 10 {
            let mut code = BinaryReader::new(section, at);
            let count = code.read_var_u32().ok()?;
            write_length(&mut payload, count as usize);
            for _ in 0..count {
                let size = code.read_var_u32().ok()? as usize;
                let start = code.original_position();
                code.read_bytes(size).ok()?;
                let mut body = Vec::new();
                copy(&mut body, start, start + size)?;
                write_length(&mut payload, body.len());
                payload.extend(body);
            }
        } else {
            copy(&mut payload, at, at + size)?;
        }
        edits.push(id);
        write_length(&mut edits, payload.len());
        edits.extend(payload);
    }
    (edits.len() <= 64 * 1024).then_some(edits)
}

fn signature(ty: &ExternType) -> (&'static str, usize) {
    match ty {
        ExternType::Func(f) => ("function", f.params().len()),
        ExternType::Global(_) => ("global", 0),
        ExternType::Memory(_) => ("memory", 0),
        ExternType::Table(_) => ("table", 0),
    }
}

fn record(
    name: &str,
    ty: &ExternType,
    module: Option<&str>,
    index: u32,
    slot: usize,
    ctx: &mut Context,
) -> JsValue {
    let (contents, mutable) = match ty {
        ExternType::Global(g) => {
            let name = match g.content() {
                ValType::I32 => "i32",
                ValType::I64 => "i64",
                ValType::F32 => "f32",
                ValType::F64 => "f64",
                ValType::FuncRef => "funcref",
                ValType::ExternRef => "externref",
                ValType::V128 => "v128",
            };
            (name, g.mutability().is_mut())
        }
        ExternType::Table(t) => (
            if t.element() == wasmi::RefType::Func {
                "anyfunc"
            } else {
                "externref"
            },
            false,
        ),
        _ => ("", false),
    };
    let (minimum, maximum, wide) = if let ExternType::Memory(memory) = ty {
        (memory.minimum(), memory.maximum(), memory.is_64())
    } else if let ExternType::Table(t) = ty {
        (t.minimum(), t.maximum(), t.is_64())
    } else {
        (0, None, false)
    };
    let (kind, arity) = signature(ty);
    JsArray::from_iter(
        [
            JsString::from(name).into(),
            JsString::from(kind).into(),
            JsValue::from(arity as u32),
            JsString::from(module.unwrap_or("")).into(),
            JsString::from(contents).into(),
            mutable.into(),
            minimum.into(),
            maximum.map_or_else(JsValue::undefined, JsValue::from),
            wide.into(),
            index.into(),
            (slot as u32).into(),
        ],
        ctx,
    )
    .into()
}

fn into_wasm(v: &JsValue, kind: ValType, ctx: &mut Context) -> JsResult<Val> {
    Ok(match kind {
        ValType::I32 => Val::I32(v.to_i32(ctx)?),
        ValType::I64 => Val::I64(v.to_big_int64(ctx)?),
        ValType::F32 => Val::F32((v.to_number(ctx)? as f32).into()),
        ValType::F64 => Val::F64(v.to_number(ctx)?.into()),
        ValType::FuncRef | ValType::ExternRef if v.is_null() => Val::default_for_ty(kind),
        _ => return Err(type_error("Unsupported WebAssembly argument type")),
    })
}

fn from_wasm(v: Val) -> JsResult<JsValue> {
    Ok(match v {
        Val::I32(n) => JsValue::from(n),
        Val::I64(n) => boa_engine::JsBigInt::from(n).into(),
        Val::F32(n) => JsValue::from(f32::from(n) as f64),
        Val::F64(n) => JsValue::from(f64::from(n)),
        Val::FuncRef(wasmi::Nullable::Null) | Val::ExternRef(wasmi::Nullable::Null) => {
            JsValue::null()
        }
        _ => return Err(type_error("Unsupported WebAssembly result type")),
    })
}

// Keep JS values in traced storage. Wasmi carries only the index into
// that storage, and never receives handles from another instance's store.
fn guest_arg(obj: &JsObject, v: &JsValue, ty: ValType, ctx: &mut Context) -> JsResult<Val> {
    if v.is_null() || !matches!(ty, ValType::FuncRef | ValType::ExternRef) {
        return into_wasm(v, ty, ctx);
    }
    let running = obj
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    if ty == ValType::ExternRef {
        let mut refs = running.refs.borrow_mut();
        return Ok(Val::from(external_value(
            &mut running.store.borrow_mut(),
            &mut refs,
            v,
        )?));
    }
    let source = lookup_function(&running.lookup_func, v, ctx)?;
    if JsObject::equals(obj, &owner(&source.0)) {
        return Ok(Val::from(source.2));
    }
    let mut imports = running.imports.borrow_mut();
    let func = import_function(&mut running.store.borrow_mut(), &mut imports, source)?;
    Ok(Val::from(func))
}

fn external_value(
    store: &mut Store<Execution>,
    refs: &mut Vec<ExternalValue>,
    v: &JsValue,
) -> JsResult<wasmi::ExternRef> {
    if let Some(entry) = refs.iter().find(|item| JsValue::same_value(&item.value, v)) {
        return Ok(entry.reference);
    }
    if refs.len() >= 65536 {
        return Err(type_error("WebAssembly external reference limit"));
    }
    let reference = wasmi::ExternRef::new(store, refs.len());
    refs.push(ExternalValue {
        value: v.clone(),
        reference,
    });
    Ok(reference)
}

type FunctionSource = (JsObject, String, wasmi::Func, wasmi::FuncType);

fn lookup_function(lookup: &JsObject, v: &JsValue, ctx: &mut Context) -> JsResult<FunctionSource> {
    let info = lookup
        .call(&JsValue::undefined(), std::slice::from_ref(v), ctx)?
        .as_object()
        .ok_or_else(|| type_error("expected a Wasm function"))?;
    let obj = info
        .get(js_string!("instance"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    let name = string_from_js(&info.get(js_string!("name"), ctx)?, ctx)?;
    let (func, ty) = guest_function(&obj, &name)?;
    Ok((obj, name, func, ty))
}

fn bridge(store: &mut Store<Execution>, signature: wasmi::FuncType, index: usize) -> wasmi::Func {
    wasmi::Func::new(store, signature, move |mut caller, inputs, _| {
        caller.data_mut().callback = Some((index, inputs.to_vec()));
        Err(wasmi::Error::new("JavaScript callback"))
    })
}

fn import_function(
    store: &mut Store<Execution>,
    imports: &mut Vec<Option<CallTarget>>,
    source: FunctionSource,
) -> JsResult<wasmi::Func> {
    let (callee, name, _, ty) = source;
    if imports.len() >= 65536
        || ty
            .params()
            .iter()
            .chain(ty.results())
            .any(|t| matches!(t, ValType::FuncRef | ValType::ExternRef))
    {
        return Err(type_error("unsupported cross-store function reference"));
    }
    let index = imports.len();
    imports.push(Some(CallTarget::WebAssembly(callee, name)));
    Ok(bridge(store, ty, index))
}

fn guest_result(obj: &JsObject, v: Val, ctx: &mut Context) -> JsResult<JsValue> {
    match v {
        Val::ExternRef(wasmi::Nullable::Val(r)) => {
            let running = obj
                .downcast_ref::<Running>()
                .ok_or_else(illegal_invocation)?;
            let store = running.store.borrow();
            let index = *r
                .data(&*store)
                .downcast_ref::<usize>()
                .ok_or_else(illegal_invocation)?;
            Ok(running
                .refs
                .borrow()
                .get(index)
                .ok_or_else(illegal_invocation)?
                .value
                .clone())
        }
        Val::FuncRef(wasmi::Nullable::Val(func)) => {
            let (wrap, arity) = {
                let running = obj
                    .downcast_ref::<Running>()
                    .ok_or_else(illegal_invocation)?;
                let arity = func.ty(&*running.store.borrow()).params().len();
                (running.wrap_func.clone(), arity)
            };
            let target = JsObject::from_proto_and_data(
                None,
                FuncReference {
                    owner: obj.clone(),
                    func,
                },
            );
            wrap.call(
                &JsValue::undefined(),
                &[target.into(), JsValue::from(arity as u32)],
                ctx,
            )
        }
        other => from_wasm(other),
    }
}

fn callback_results(
    obj: &JsObject,
    v: &JsValue,
    types: &[ValType],
    ctx: &mut Context,
) -> JsResult<Vec<Val>> {
    match types {
        [] => Ok(Vec::new()),
        [ty] => Ok(vec![guest_arg(obj, v, *ty, ctx)?]),
        many => {
            let values = sequence_from_js(v, ctx, |v, _| Ok(v.clone()))?;
            if values.len() != many.len() {
                return Err(type_error("Wrong result count from WebAssembly import"));
            }
            values
                .iter()
                .zip(many)
                .map(|(val, &ty)| guest_arg(obj, val, ty, ctx))
                .collect()
        }
    }
}

fn runtime_error<T>(ctor: &JsValue, message: &str, ctx: &mut Context) -> JsResult<T> {
    let ctor = ctor.as_object().ok_or_else(illegal_invocation)?;
    let exception = ctor.construct(&[JsString::from(message).into()], None, ctx)?;
    Err(boa_engine::JsError::from_opaque(exception.into()))
}

fn evaluate(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(illegal_invocation)?;
    let name = string_from_js(arg(args, 0), ctx)?;
    if let Some(instance) = object.downcast_ref::<references::GcInstance>() {
        return instance.invoke(&name, args, ctx);
    }
    let runtime_error_ctor = arg(args, 1);
    let (func, ty) = guest_function(&object, &name)?;
    let object = owner(&object);
    let params = ty
        .params()
        .iter()
        .enumerate()
        .map(|(i, &t)| guest_arg(&object, arg(args, i + 2), t, ctx))
        .collect::<JsResult<Vec<_>>>()?;
    let results = execute(&object, func, &ty, &params, runtime_error_ctor, 0, ctx)?;
    let mut values = results
        .into_iter()
        .map(|v| guest_result(&object, v, ctx))
        .collect::<JsResult<Vec<JsValue>>>()?;
    Ok(match values.len() {
        0 => JsValue::undefined(),
        1 => values.pop().expect("one result"),
        _ => JsArray::from_iter(values, ctx).into(),
    })
}

fn execute(
    object: &JsObject,
    func: wasmi::Func,
    ty: &wasmi::FuncType,
    params: &[Val],
    runtime_error_ctor: &JsValue,
    depth: u16,
    ctx: &mut Context,
) -> JsResult<Vec<Val>> {
    if depth >= 64 {
        return Err(JsNativeError::range()
            .with_message("Maximum WebAssembly link depth exceeded")
            .into());
    }
    let mut results: Vec<_> = ty
        .results()
        .iter()
        .copied()
        .map(Val::default_for_ty)
        .collect();
    let mut continuation: Option<(wasmi::ResumableCallHostTrap, Vec<Val>, u64)> = None;
    loop {
        // The interpreter stores only a numeric import index and unboxed
        // arguments. Drop all store and GC borrows before invoking author
        // code. A callback can synchronously reenter this same instance.
        synchronize(object, true, ctx)?;
        let (call, request, fuel) = {
            let running = object
                .downcast_ref::<Running>()
                .ok_or_else(illegal_invocation)?;
            let mut store = running.store.borrow_mut();
            let call = if let Some((trap, values, remaining)) = continuation.take() {
                store
                    .set_fuel(remaining)
                    .map_err(|e| type_error(&e.to_string()))?;
                trap.resume(&mut *store, &values, &mut results)
            } else {
                store
                    .set_fuel(FUEL)
                    .map_err(|e| type_error(&e.to_string()))?;
                func.call_resumable(&mut *store, params, &mut results)
            };
            let pending = store.data_mut().callback.take();
            let request = if let Some((index, inputs)) = pending {
                let target = running
                    .imports
                    .borrow()
                    .get(index)
                    .and_then(Clone::clone)
                    .ok_or_else(illegal_invocation)?;
                let signature = match &call {
                    Ok(ResumableCall::HostTrap(trap)) => trap.host_func().ty(&*store),
                    _ => ty.clone(),
                };
                Some((target, inputs, signature))
            } else {
                None
            };
            let fuel = store.get_fuel().map_err(|e| type_error(&e.to_string()))?;
            (call, request, fuel)
        };
        synchronize(object, false, ctx)?;
        if let Some((target, params, signature)) = request {
            let values = match &target {
                CallTarget::JavaScript(target) => {
                    let params = params
                        .into_iter()
                        .map(|v| guest_result(object, v, ctx))
                        .collect::<JsResult<Vec<_>>>()?;
                    let value = target.call(&JsValue::undefined(), &params, ctx)?;
                    callback_results(object, &value, signature.results(), ctx)?
                }
                CallTarget::Gc(callee, name) => {
                    let instance = callee
                        .downcast_ref::<references::GcInstance>()
                        .ok_or_else(illegal_invocation)?;
                    let Some(results) = instance.call_numeric(name, &params) else {
                        return runtime_error(
                            runtime_error_ctor,
                            "WebAssembly execution trapped",
                            ctx,
                        );
                    };
                    results
                }
                CallTarget::WebAssembly(callee, name) => {
                    // Do not round an f32 through a JS number, canonicalize
                    // NaNs, or try to represent a vector as a JS value.
                    let (func, ty) = guest_function(callee, name)?;
                    execute(
                        &owner(callee),
                        func,
                        &ty,
                        &params,
                        runtime_error_ctor,
                        depth + 1,
                        ctx,
                    )?
                }
            };
            if let Ok(ResumableCall::HostTrap(trap)) = call {
                continuation = Some((trap, values, fuel));
                continue;
            }
            // A direct export of a host function has no guest call stack.
            results = values;
            break;
        }
        match call {
            Ok(ResumableCall::Finished) => break,
            Ok(ResumableCall::OutOfFuel(_)) => {
                return runtime_error(
                    runtime_error_ctor,
                    "WebAssembly execution budget exhausted",
                    ctx,
                );
            }
            Ok(ResumableCall::HostTrap(trap)) => {
                return runtime_error(runtime_error_ctor, &trap.host_error().to_string(), ctx);
            }
            Err(e) if e.as_trap_code() == Some(wasmi::TrapCode::StackOverflow) => {
                // Use the realm's ordinary stack-exhaustion error class.
                return Err(JsNativeError::range()
                    .with_message("Maximum call stack size exceeded")
                    .into());
            }
            Err(e) => return runtime_error(runtime_error_ctor, &e.to_string(), ctx),
        }
    }
    Ok(results)
}

// Vectors can cross a module boundary in a global, but Global.value
// cannot represent one. Only the factory's private state holds this box.
#[derive(Trace, Finalize, JsData)]
struct VectorValue(#[unsafe_ignore_trace] wasmi::V128);

fn vector_global(value: &JsValue) -> JsResult<Val> {
    let object = value.as_object().ok_or_else(illegal_invocation)?;
    let vector = object
        .downcast_ref::<VectorValue>()
        .ok_or_else(illegal_invocation)?;
    Ok(Val::V128(vector.0))
}

fn global_access(
    instance: &JsObject,
    name: &str,
    value: Option<&JsValue>,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let (global, kind) = {
        let running = instance
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        let store = running.store.borrow();
        let g = running
            .instance
            .ok_or_else(illegal_invocation)?
            .get_global(&*store, name)
            .ok_or_else(illegal_invocation)?;
        (g, g.ty(&*store).content())
    };
    let next = value
        .map(|v| guest_arg(instance, v, kind, ctx))
        .transpose()?;
    let running = instance
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    let mut store = running.store.borrow_mut();
    if let Some(val) = next {
        global
            .set(&mut *store, val)
            .map_err(|e| type_error(&e.to_string()))?;
        Ok(JsValue::undefined())
    } else {
        let result = global.get(&*store);
        drop(store);
        guest_result(instance, result, ctx)
    }
}

#[derive(Trace, Finalize)]
struct TableView {
    #[unsafe_ignore_trace]
    table: wasmi::Table,
    state: JsObject,
    slots: JsObject,
    mirror: boa_gc::GcRefCell<Vec<JsValue>>,
}

#[derive(Trace, Finalize)]
struct GlobalView {
    #[unsafe_ignore_trace]
    global: wasmi::Global,
    state: JsObject,
}

/// Shared between the page's memory object and a single Wasmi instance.
/// No raw Wasmi memory pointer can outlive the store borrow. JS can grow
/// or replace its exposed buffer during a callback.
#[derive(Trace, Finalize)]
struct MemoryView {
    #[unsafe_ignore_trace]
    memory: wasmi::Memory,
    state: JsObject,
}

fn state_buffer(state: &JsObject, ctx: &mut Context) -> JsResult<JsArrayBuffer> {
    let buffer = state
        .get(js_string!("buffer"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    JsArrayBuffer::from_object(buffer)
}

fn import_memory(
    state: &JsObject,
    store: &mut Store<Execution>,
    wide: bool,
    ctx: &mut Context,
) -> JsResult<wasmi::Memory> {
    let data = state_buffer(state, ctx)?;
    let length = (data.byte_length() / 65536) as u64;
    let max = state
        .get(js_string!("maximum"), ctx)?
        .as_number()
        .map(|n| n as u64);
    let mut builder = wasmi::MemoryType::builder();
    builder.memory64(wide).min(length).max(max);
    let ty = builder.build().map_err(|e| type_error(&e.to_string()))?;
    let memory = wasmi::Memory::new(&mut *store, ty).map_err(|e| type_error(&e.to_string()))?;
    let bytes = data.data().ok_or_else(illegal_invocation)?;
    memory.data_mut(store).copy_from_slice(&bytes);
    Ok(memory)
}

/// Transfer bytes at language boundaries including traps and pauses for host
/// functions. A module with no externally visible memory incurs no copies.
fn synchronize(obj: &JsObject, to_guest: bool, ctx: &mut Context) -> JsResult<()> {
    let running = obj
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    for view in &running.globals {
        let global = view.global;
        if to_guest {
            let ty = global.ty(&*running.store.borrow());
            if !ty.mutability().is_mut() {
                continue;
            }
            let v = view.state.get(js_string!("value"), ctx)?;
            let value = if ty.content() == ValType::V128 {
                vector_global(&v)?
            } else {
                guest_arg(obj, &v, ty.content(), ctx)?
            };
            global
                .set(&mut *running.store.borrow_mut(), value)
                .map_err(|e| type_error(&e.to_string()))?;
        } else {
            let current = global.get(&*running.store.borrow());
            let value = match current {
                Val::V128(bits) => JsObject::from_proto_and_data(None, VectorValue(bits)).into(),
                other => guest_result(obj, other, ctx)?,
            };
            view.state.set(js_string!("value"), value, true, ctx)?;
        }
    }
    if to_guest || running.table_writes {
        for view in &running.tables {
            sync_table(obj, &running, view, to_guest, ctx)?;
        }
    }
    for view in &running.memories {
        sync_memory(&running, view, to_guest, ctx)?;
    }
    Ok(())
}

fn table_slots(state: &JsObject, ctx: &mut Context) -> JsResult<JsObject> {
    state
        .get(js_string!("slots"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)
}

fn sync_table(
    obj: &JsObject,
    running: &Running,
    view: &TableView,
    to_guest: bool,
    ctx: &mut Context,
) -> JsResult<()> {
    let table = view.table;
    let size = table.size(&*running.store.borrow());
    if to_guest {
        let length = view.slots.get(js_string!("length"), ctx)?.to_index(ctx)?;
        let elem = table.ty(&*running.store.borrow()).element();
        if length > size {
            table
                .grow(
                    &mut *running.store.borrow_mut(),
                    length - size,
                    wasmi::Ref::null(elem),
                )
                .map_err(|e| type_error(&e.to_string()))?;
        }
        for i in 0..length as usize {
            let value = view.slots.get(i, ctx)?;
            if view
                .mirror
                .borrow()
                .get(i)
                .is_some_and(|v| JsValue::same_value(&value, v))
            {
                continue;
            }
            let ty = if elem == wasmi::RefType::Func {
                ValType::FuncRef
            } else {
                ValType::ExternRef
            };
            let entry = match guest_arg(obj, &value, ty, ctx)? {
                Val::FuncRef(f) => wasmi::Ref::Func(f),
                Val::ExternRef(e) => wasmi::Ref::Extern(e),
                _ => return Err(illegal_invocation()),
            };
            table
                .set(&mut *running.store.borrow_mut(), i as u64, entry)
                .map_err(|e| type_error(&e.to_string()))?;
            let mut mirror = view.mirror.borrow_mut();
            if i == mirror.len() {
                mirror.push(value);
            } else {
                mirror[i] = value;
            }
        }
    } else {
        let mut mirror = Vec::with_capacity(size as usize);
        for i in 0..size {
            let entry = table
                .get(&*running.store.borrow(), i)
                .ok_or_else(illegal_invocation)?;
            let value = guest_result(obj, Val::from(entry), ctx)?;
            view.slots.set(i as usize, value.clone(), true, ctx)?;
            mirror.push(value);
        }
        *view.mirror.borrow_mut() = mirror;
    }
    Ok(())
}

fn table_writes(bytes: &[u8]) -> bool {
    use wasmparser::{Operator, Parser, Payload};
    Parser::new(0).parse_all(bytes).any(|payload| {
        let Ok(Payload::CodeSectionEntry(body)) = payload else {
            return false;
        };
        body.get_operators_reader().is_ok_and(|ops| {
            ops.into_iter().any(|op| {
                matches!(
                    op,
                    Ok(Operator::TableGrow { .. }
                        | Operator::TableSet { .. }
                        | Operator::TableFill { .. }
                        | Operator::TableCopy { .. }
                        | Operator::TableInit { .. })
                )
            })
        })
    })
}

fn sync_memory(
    running: &Running,
    view: &MemoryView,
    to_guest: bool,
    ctx: &mut Context,
) -> JsResult<()> {
    let memory = view.memory;
    let state = &view.state;
    let size = memory.data_size(&*running.store.borrow());
    let mut buffer = state_buffer(state, ctx)?;
    if !to_guest && size > buffer.byte_length() {
        let max = state
            .get(js_string!("maximum"), ctx)?
            .as_number()
            .map(|n| n as u64 * 65536);
        let resizable = state.get(js_string!("resizable"), ctx)?.to_boolean();
        let new = boa_engine::builtins::array_buffer::ArrayBuffer::wasm_buffer(
            &buffer.into(),
            size as u64,
            max,
            false,
            resizable,
            ctx,
        )?;
        state.set(js_string!("buffer"), new.clone(), true, ctx)?;
        buffer = JsArrayBuffer::from_object(new.as_object().ok_or_else(illegal_invocation)?)?;
    }
    let mut store = running.store.borrow_mut();
    if to_guest {
        let bytes = buffer.data().ok_or_else(illegal_invocation)?;
        if bytes.len() > size {
            let delta = (bytes.len() - size) / 65536;
            memory
                .grow(&mut *store, delta as u64)
                .map_err(|e| type_error(&e.to_string()))?;
        }
        let target = memory.data_mut(&mut *store);
        if target.len() != bytes.len() {
            return Err(type_error("Mismatched WebAssembly memory size"));
        }
        target.copy_from_slice(&bytes);
    } else {
        let mut bytes = buffer.data_mut().ok_or_else(illegal_invocation)?;
        let src = memory.data(&*store);
        if bytes.len() != src.len() {
            return Err(type_error("Mismatched WebAssembly buffer size"));
        }
        bytes.copy_from_slice(src);
    }
    Ok(())
}

fn instantiate(
    compiled: &Compiled,
    bindings: &JsValue,
    export_states: &JsValue,
    wrap_func: &JsValue,
    lookup: &JsValue,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let module = &compiled.module;
    let lookup_func = lookup.as_object().ok_or_else(illegal_invocation)?;
    let mut store = Store::new(
        module.engine(),
        Execution {
            bytes: 0,
            pending_growth: 0,
            callback: None,
        },
    );
    store.limiter(|state| state);
    store
        .set_fuel(FUEL)
        .map_err(|e| type_error(&e.to_string()))?;
    let mut imports = vec![None; module.imports().count()];
    let mut tables: Vec<TableView> = Vec::new();
    let mut refs = Vec::new();
    let mut externals = Vec::new();
    let mut memories: Vec<MemoryView> = Vec::new();
    let mut globals: Vec<GlobalView> = Vec::new();
    let bindings = bindings.as_object().ok_or_else(illegal_invocation)?;
    for (index, import) in module.imports().enumerate() {
        let value = bindings.get(index, ctx)?;
        let mut call_target = None;
        let external = match import.ty() {
            ExternType::Func(signature) => {
                let target = value.as_object().ok_or_else(illegal_invocation)?;
                call_target = Some(if target.is_callable() {
                    CallTarget::JavaScript(target)
                } else {
                    let callee = target
                        .get(js_string!("instance"), ctx)?
                        .as_object()
                        .ok_or_else(illegal_invocation)?;
                    let name = target
                        .get(js_string!("name"), ctx)?
                        .as_string()
                        .ok_or_else(illegal_invocation)?
                        .to_std_string_lossy();
                    if callee.is::<references::GcInstance>() {
                        if !callee
                            .downcast_ref::<references::GcInstance>()
                            .unwrap()
                            .compatible(&name, signature)
                        {
                            return Err(type_error("Incompatible WebAssembly function signature"));
                        }
                        CallTarget::Gc(callee, name)
                    } else {
                        let (_, actual) = guest_function(&callee, &name)?;
                        if actual != *signature
                            || actual
                                .params()
                                .iter()
                                .chain(actual.results())
                                .any(|ty| matches!(ty, ValType::FuncRef | ValType::ExternRef))
                        {
                            return Err(type_error("Incompatible WebAssembly function signature"));
                        }
                        CallTarget::WebAssembly(callee, name)
                    }
                });
                let func = bridge(&mut store, signature.clone(), index);
                wasmi::Extern::Func(func)
            }
            ExternType::Memory(ty) => {
                let state = value.as_object().ok_or_else(illegal_invocation)?;
                let memory = if let Some(view) =
                    memories.iter().find(|v| JsObject::equals(&v.state, &state))
                {
                    view.memory
                } else {
                    let memory = import_memory(&state, &mut store, ty.is_64(), ctx)?;
                    memories.push(MemoryView { memory, state });
                    memory
                };
                wasmi::Extern::Memory(memory)
            }
            ExternType::Global(g) => {
                let state = value.as_object().ok_or_else(illegal_invocation)?;
                let global = if let Some(view) =
                    globals.iter().find(|v| JsObject::equals(&v.state, &state))
                {
                    view.global
                } else {
                    let v = state.get(js_string!("value"), ctx)?;
                    let initial = match g.content() {
                        ValType::V128 => vector_global(&v)?,
                        ValType::FuncRef if !v.is_null() => {
                            let source = lookup_function(&lookup_func, &v, ctx)?;
                            Val::from(import_function(&mut store, &mut imports, source)?)
                        }
                        ValType::ExternRef if !v.is_null() => {
                            Val::from(external_value(&mut store, &mut refs, &v)?)
                        }
                        ty => into_wasm(&v, ty, ctx)?,
                    };
                    let global = wasmi::Global::new(&mut store, initial, g.mutability());
                    if g.mutability().is_mut() {
                        globals.push(GlobalView { global, state });
                    }
                    global
                };
                wasmi::Extern::Global(global)
            }
            ExternType::Table(ty) => {
                let state = value.as_object().ok_or_else(illegal_invocation)?;
                let table = if let Some(view) =
                    tables.iter().find(|v| JsObject::equals(&v.state, &state))
                {
                    view.table
                } else {
                    let slots = table_slots(&state, ctx)?;
                    let size = slots.get(js_string!("length"), ctx)?.to_index(ctx)?;
                    let max = state
                        .get(js_string!("maximum"), ctx)?
                        .as_number()
                        .map(|n| n as u64);
                    let kind = ty.element();
                    let actual = if ty.is_64() {
                        wasmi::TableType::new64(kind, size, max)
                    } else {
                        wasmi::TableType::new(kind, size as u32, max.map(|v| v as u32))
                    };
                    let table = wasmi::Table::new(&mut store, actual, wasmi::Ref::null(kind))
                        .map_err(|e| type_error(&e.to_string()))?;
                    for i in 0..size {
                        let v = slots.get(i as usize, ctx)?;
                        if v.is_null() {
                            continue;
                        }
                        let element = if kind == wasmi::RefType::Func {
                            let source = lookup_function(&lookup_func, &v, ctx)?;
                            wasmi::Ref::Func(wasmi::Nullable::Val(import_function(
                                &mut store,
                                &mut imports,
                                source,
                            )?))
                        } else {
                            wasmi::Ref::Extern(wasmi::Nullable::Val(external_value(
                                &mut store, &mut refs, &v,
                            )?))
                        };
                        table
                            .set(&mut store, i, element)
                            .map_err(|e| type_error(&e.to_string()))?;
                    }
                    tables.push(TableView {
                        table,
                        state,
                        slots,
                        mirror: Default::default(),
                    });
                    table
                };
                wasmi::Extern::Table(table)
            }
        };
        externals.push(external);
        imports[index] = call_target;
    }
    use wasmi::errors::{ErrorKind, InstantiationError};
    let (instance, trap) = match Instance::new(&mut store, module, &externals) {
        Ok(instance) => (Some(instance), None),
        Err(e)
            if e.as_trap_code().is_some()
                || matches!(
                    e.kind(),
                    ErrorKind::Instantiation(InstantiationError::ElementSegmentDoesNotFit { .. })
                ) =>
        {
            (None, Some(e))
        }
        Err(e) => return Err(type_error(&e.to_string())),
    };
    if let Some(instance) = instance {
        let states = export_states.as_object().ok_or_else(illegal_invocation)?;
        for (i, export) in module.exports().enumerate() {
            let Some(state) = states.get(i, ctx)?.as_object() else {
                continue;
            };
            if let Some(memory) = instance.get_memory(&store, export.name()) {
                memories.push(MemoryView { memory, state });
            } else if let Some(global) = instance.get_global(&store, export.name()) {
                globals.push(GlobalView { global, state });
            } else if let Some(table) = instance.get_table(&store, export.name()) {
                let slots = table_slots(&state, ctx)?;
                tables.push(TableView {
                    table,
                    state,
                    slots,
                    mirror: Default::default(),
                });
            }
        }
    }
    let obj = JsObject::from_proto_and_data(
        None,
        Running {
            instance,
            imports: boa_gc::GcRefCell::new(imports),
            lookup_func,
            table_writes: !tables.is_empty() && table_writes(&compiled.bytes),
            tables,
            store: RefCell::new(store),
            memories,
            globals,
            wrap_func: wrap_func.as_object().ok_or_else(illegal_invocation)?,
            refs: boa_gc::GcRefCell::new(refs),
        },
    );
    // Active data segments and the module's start routine can both write.
    {
        let running = obj
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        if !running.table_writes {
            for view in &running.tables {
                sync_table(&obj, &running, view, false, ctx)?;
            }
        }
    }
    // Earlier writes to imported memories/tables remain observable if a
    // later data or element segment, or the start function, traps.
    synchronize(&obj, false, ctx)?;
    if let Some(error) = trap {
        return Err(JsNativeError::range()
            .with_message(error.to_string())
            .into());
    }
    Ok(obj.into())
}

fn export_indices(bytes: &[u8]) -> JsResult<std::collections::HashMap<&str, (usize, u32)>> {
    let mut indices = std::collections::HashMap::new();
    for part in wasmparser::Parser::new(0).parse_all(bytes) {
        if let Ok(wasmparser::Payload::ExportSection(exports)) = part {
            for export in exports {
                let export = export.map_err(|_| illegal_invocation())?;
                indices.insert(export.name, (indices.len(), export.index));
            }
            break;
        }
    }
    Ok(indices)
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = string_from_js(arg(args, 0), ctx)?;
    let input = arg(args, 1);
    if op == "memoryLimit" {
        return Ok(boa_engine::builtins::array_buffer::ArrayBuffer::WASM_LIMIT.into());
    }
    if op == "memory" {
        let length = arg(args, 2).to_index(ctx)?;
        let max = arg(args, 3);
        let maximum = if max.is_undefined() {
            None
        } else {
            Some(max.to_index(ctx)?)
        };
        return boa_engine::builtins::array_buffer::ArrayBuffer::wasm_buffer(
            input,
            length,
            maximum,
            arg(args, 4).to_boolean(),
            arg(args, 5).to_boolean(),
            ctx,
        );
    }
    if op == "compile" || op == "validate" {
        let bytes = buffer_from_js(input, ctx)?;
        if bytes.len() > MAX_BYTES {
            return Ok(if op == "validate" {
                false.into()
            } else {
                JsString::from("Module exceeds the browser byte limit").into()
            });
        }
        let constants = arg(args, 3).as_string();
        let original = bytes;
        let lowered;
        let bytes = if let Some(ns) = &constants {
            let Some(adapted) = references::string_imports(&original, &ns.to_std_string_lossy())
            else {
                return Ok(if op == "validate" {
                    false.into()
                } else {
                    js_string!("Invalid WebAssembly string constant import").into()
                });
            };
            lowered = adapted;
            &lowered
        } else {
            &original
        };
        let engine = engine();
        if op == "validate" {
            let valid = |data: &[u8]| checked_module(&engine, data, Module::validate).is_ok();
            let valid = valid(bytes) || adapt_module(bytes).is_some_and(|(data, _)| valid(&data));
            return Ok(
                (valid || constants.is_none() && references::compile(bytes).is_some()).into(),
            );
        }
        let compile = |data: &[u8]| checked_module(&engine, data, |e, b| Module::new(e, b));
        let (module, tags) = match compile(bytes) {
            Ok(module) => (module, Vec::new()),
            Err(error) => {
                let Some(module) = adapt_module(bytes)
                    .and_then(|(data, tags)| compile(&data).ok().map(|m| (m, tags)))
                else {
                    if constants.is_none()
                        && let Some(gc) = references::compile(bytes)
                    {
                        let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
                        return Ok(JsObject::from_proto_and_data(Some(proto), gc).into());
                    }
                    return Ok(JsString::from(error.to_string()).into());
                };
                module
            }
        };
        let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
        return Ok(JsObject::from_proto_and_data(
            Some(proto),
            Compiled {
                module,
                bytes: original,
                constants,
                tags,
            },
        )
        .into());
    }
    let obj = input.as_object().ok_or_else(illegal_invocation)?;
    if let Some(instance) = obj.downcast_ref::<references::GcInstance>() {
        return instance.access(&op, args, ctx);
    }
    if op == "global" {
        let key = string_from_js(arg(args, 2), ctx)?;
        return global_access(&obj, &key, args.get(3), ctx);
    }
    if let Some(gc) = obj.downcast_ref::<references::GcModule>() {
        return gc.dispatch(&obj, &op, args, ctx);
    }
    let compiled = obj
        .downcast_ref::<Compiled>()
        .ok_or_else(illegal_invocation)?;
    let module = &compiled.module;
    let with_tags =
        |mut values: Vec<JsValue>, import: bool, ctx: &mut Context| -> JsResult<JsValue> {
            for tag in compiled
                .tags
                .iter()
                .filter(|tag| tag.module.is_some() == import)
            {
                if tag.position > values.len() {
                    return Err(illegal_invocation());
                }
                let info = JsArray::from_iter(
                    [
                        JsString::from(tag.name.as_str()).into(),
                        js_string!("tag").into(),
                        0.into(),
                        JsString::from(tag.module.as_deref().unwrap_or("")).into(),
                        JsString::from(tag.signature.as_str()).into(),
                        false.into(),
                        0.into(),
                        JsValue::undefined(),
                        false.into(),
                        tag.index.into(),
                    ],
                    ctx,
                );
                values.insert(tag.position, info.into());
            }
            Ok(JsArray::from_iter(values, ctx).into())
        };
    match op.as_str() {
        "imports" => {
            // Wasmi groups imports by kind. JS getters must run in binary
            // declaration order, even for duplicate module and field names.
            let mut slots: [std::collections::VecDeque<_>; 4] = Default::default();
            for (slot, import) in module.imports().enumerate() {
                let kind = match import.ty() {
                    ExternType::Func(_) => 0,
                    ExternType::Table(_) => 1,
                    ExternType::Memory(_) => 2,
                    ExternType::Global(_) => 3,
                };
                slots[kind].push_back((slot, import));
            }
            let mut values = Vec::new();
            for part in wasmparser::Parser::new(0).parse_all(&compiled.bytes) {
                if let Ok(wasmparser::Payload::ImportSection(section)) = part {
                    for item in section {
                        use wasmparser::TypeRef;
                        let kind = match item.map_err(|_| illegal_invocation())?.ty {
                            TypeRef::Func(_) => 0,
                            TypeRef::Table(_) => 1,
                            TypeRef::Memory(_) => 2,
                            TypeRef::Global(_) => 3,
                            TypeRef::Tag(_) => continue,
                        };
                        let (slot, import) =
                            slots[kind].pop_front().ok_or_else(illegal_invocation)?;
                        values.push(record(
                            import.name(),
                            import.ty(),
                            Some(import.module()),
                            slot as u32,
                            slot,
                            ctx,
                        ));
                    }
                    break;
                }
            }
            with_tags(values, true, ctx)
        }
        "exports" => {
            // Export order can differ from definition order. The binary
            // index also identifies re-exports and aliases of an import.
            let indices = export_indices(&compiled.bytes)?;
            let mut exports: Vec<_> = module.exports().enumerate().collect();
            exports.sort_unstable_by_key(|(_, v)| indices.get(v.name()).copied());
            let values = exports
                .into_iter()
                .map(|(slot, v)| {
                    let &(_, index) = indices.get(v.name()).ok_or_else(illegal_invocation)?;
                    Ok(record(v.name(), v.ty(), None, index, slot, ctx))
                })
                .collect::<JsResult<Vec<_>>>()?;
            with_tags(values, false, ctx)
        }
        "sections" => {
            let key = arg(args, 2)
                .as_string()
                .ok_or_else(illegal_invocation)?
                .to_std_string()
                .ok();
            let sections = module
                .custom_sections()
                .filter(|s| Some(s.name()) == key.as_deref())
                .map(|s| ArrayBufferData(s.data().to_vec()).into_js(ctx))
                .collect::<JsResult<Vec<_>>>()?;
            Ok(JsArray::from_iter(sections, ctx).into())
        }
        "instantiate" => instantiate(
            &compiled,
            arg(args, 2),
            arg(args, 3),
            arg(args, 4),
            arg(args, 5),
            ctx,
        ),
        _ => Err(illegal_invocation()),
    }
}

// Keep the initial constructors private. The JS namespace is mutable,
// but the per-realm default prototypes used by [[Construct]] are not.
const ORIGINAL: &[(&str, &str)] = &[
    ("Module", "originalWasmModule"),
    ("Instance", "originalWasmInstance"),
    ("Table", "originalWasmTable"),
    ("Memory", "originalWasmMemory"),
    ("Global", "originalWasmGlobal"),
    ("Tag", "originalWasmTag"),
    ("Exception", "originalWasmException"),
    ("LinkError", "originalWasmLinkError"),
    ("CompileError", "originalWasmCompileError"),
    ("RuntimeError", "originalWasmRuntimeError"),
];

pub(super) fn constructor_key(ctx: &Context, obj: &JsObject) -> Option<&'static str> {
    let rt = runtime(ctx);
    let cache = rt.builtins.borrow();
    if !cache.contains_key("WebAssembly") {
        return None;
    }
    ORIGINAL.iter().find_map(|&(_, key)| {
        cache
            .get(key)?
            .as_object()
            .filter(|ctor| JsObject::equals(ctor, obj))
            .map(|_| key)
    })
}

pub(super) fn default_prototype(ctx: &mut Context, key: &str) -> JsResult<JsValue> {
    namespace(ctx)?;
    let ctor = runtime(ctx)
        .builtins
        .borrow()
        .get(key)
        .and_then(JsValue::as_object)
        .ok_or_else(illegal_invocation)?;
    ctor.get(js_string!("prototype"), ctx)
}

pub(super) fn namespace(ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get("WebAssembly").cloned() {
        return Ok(api);
    }
    let host = function(ctx, NativeFunction::from_fn_ptr(dispatch), "wasm", 3, false);
    let invoke = function(
        ctx,
        NativeFunction::from_fn_ptr(evaluate),
        "invoke",
        1,
        false,
    );
    let api = extension_call(
        ctx,
        include_str!("extensions/wasm.js"),
        &[host.into(), invoke.into()],
    )?;
    let object = api.as_object().ok_or_else(illegal_invocation)?;
    for &(name, key) in ORIGINAL {
        let ctor = object.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().insert(key, ctor);
    }
    rt.builtins.borrow_mut().insert("WebAssembly", api.clone());
    Ok(api)
}

pub(crate) fn clone_helper(ctx: &mut Context) -> JsValue {
    let op = NativeFunction::from_copy_closure(|_, args, ctx| {
        let input = arg(args, 0);
        let bytes = if arg(args, 1).to_boolean() {
            input.clone()
        } else {
            let obj = input.as_object().ok_or_else(illegal_invocation)?;
            let compiled = obj.downcast_ref::<Compiled>();
            let gc = obj.downcast_ref::<references::GcModule>();
            let (bytes, constants) = if let Some(ref module) = compiled {
                (&module.bytes, module.constants.as_ref())
            } else if let Some(ref module) = gc {
                (&module.bytes, None)
            } else {
                return Err(exception_to_js(
                    Exception::data_clone("Not a WebAssembly module"),
                    ctx,
                ));
            };
            // The clone transport carries a single byte buffer. Prefix
            // the original module with its compile-time string namespace.
            let mut packet = Vec::new();
            if let Some(ns) = constants {
                let ns = ns.to_std_string_lossy();
                let len = u32::try_from(ns.len()).map_err(|_| illegal_invocation())?;
                packet.extend_from_slice(&len.to_le_bytes());
                packet.extend_from_slice(ns.as_bytes());
            } else {
                packet.extend_from_slice(&u32::MAX.to_le_bytes());
            }
            packet.extend_from_slice(bytes);
            ArrayBufferData(packet).into_js(ctx)?
        };
        if !arg(args, 1).to_boolean() {
            return Ok(bytes);
        }
        namespace(ctx)?;
        let ctor = runtime(ctx)
            .builtins
            .borrow()
            .get("originalWasmModule")
            .and_then(|v| v.as_object())
            .ok_or_else(illegal_invocation)?;
        let packet = buffer_from_js(&bytes, ctx)?;
        let (len, mut data) = packet
            .split_first_chunk::<4>()
            .ok_or_else(illegal_invocation)?;
        let len = u32::from_le_bytes(*len);
        let options = JsObject::with_null_proto();
        if len != u32::MAX {
            let ns = data
                .split_off(..len as usize)
                .ok_or_else(illegal_invocation)?;
            let ns = std::str::from_utf8(ns).map_err(|_| illegal_invocation())?;
            options.insert_property(
                js_string!("importedStringConstants"),
                hidden_descriptor(JsString::from(ns)),
            );
        }
        let bytes = ArrayBufferData(data.to_vec()).into_js(ctx)?;
        Ok(ctor.construct(&[bytes, options.into()], None, ctx)?.into())
    });
    function(ctx, op, "copyWasm", 2, false).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Run the actual built-in factory without setting up the rest of a page.
    fn js(source: &str) {
        let mut ctx = Context::default();
        let host = function(
            &ctx,
            NativeFunction::from_fn_ptr(dispatch),
            "wasm",
            3,
            false,
        );
        let invoke = function(
            &ctx,
            NativeFunction::from_fn_ptr(evaluate),
            "invoke",
            1,
            false,
        );
        let api = extension_call(
            &mut ctx,
            include_str!("extensions/wasm.js"),
            &[host.into(), invoke.into()],
        )
        .unwrap();
        let result = extension_call(&mut ctx, source, &[api]).unwrap();
        assert_eq!(result.as_boolean(), Some(true));
    }

    #[test]
    fn try_table_unwinds_to_a_caller_label() {
        js(r#"(W=>{
          const sec=(id,body)=>[id,body.length,...body];
          const fn=(...code)=>[code.length+2,0,...code,11];
          // A catch in the caller branches out with the callee's i32 payload.
          const bytes=Uint8Array.from([0,97,115,109,1,0,0,0,
            ...sec(1,[2,96,1,127,1,127,96,1,127,0]),
            ...sec(3,[2,0,1]),...sec(13,[1,0,1]),
            ...sec(7,[1,1,102,0,0]),
            ...sec(10,[2,
              ...fn(2,127,31,64,1,0,0,0,32,0,16,1,11,0,11,65,1,106),
              ...fn(32,0,8,0)])
          ]);
          const e=new W.Instance(new W.Module(bytes)).exports;
          return e.f(14)===15 && e.f(-1)===0;
        })"#);
    }

    #[test]
    fn typed_tail_calls_reuse_the_caller_continuation() {
        js(r#"(W=>{
          const sec=(id,body)=>[id,body.length,...body];
          const fn=(...code)=>[code.length+2,0,...code,11];
          // count(n) tail-calls itself via ref.func until n is zero.
          // Its caller still has an outstanding addition on its operand stack.
          const bytes=Uint8Array.from([0,97,115,109,1,0,0,0,
            ...sec(1,[1,96,1,127,1,127]),
            ...sec(3,[2,0,0]),
            ...sec(7,[2,1,99,0,0,1,102,0,1]),
            ...sec(10,[2,
              ...fn(32,0,4,127,32,0,65,1,107,210,0,21,0,5,65,7,11),
              ...fn(65,4,32,0,210,0,20,0,106)])
          ]);
          const e=new W.Instance(new W.Module(bytes)).exports;
          return e.c(0)===7 && e.f(20000)===11;
        })"#);
    }

    #[test]
    fn memory_indices_aliases_growth_and_callbacks() {
        js(r#"(W=>{
          const sec=(id,body)=>[id,body.length,...body];
          const fn=(...code)=>[code.length+2,0,...code,11];
          // Imports m.a, m.b and callback m.f. Defines a third memory.
          const bytes=Uint8Array.from([0,97,115,109,1,0,0,0,
            ...sec(1,[1,96,0,0]),
            ...sec(2,[3,1,109,1,97,2,1,1,3,1,109,1,98,2,1,1,3,1,109,1,102,0,0]),
            ...sec(3,[1,0]),...sec(5,[1,1,1,3]),
            ...sec(7,[5,1,99,2,2,1,98,2,1,1,100,2,2,1,97,2,0,1,102,0,1]),
            ...sec(10,[1,...fn(65,0,65,23,58,64,1,0,16,0,65,0,65,0,65,1,252,10,2,1,65,1,64,2,26)]),
            ...sec(11,[1,2,2,65,3,11,1,71])
          ]);
          const mem=()=>new W.Memory({initial:1,maximum:3});
          const a=mem(),b=mem(),view=m=>new Uint8Array(m.buffer);
          let seen;
          const mod=new W.Module(bytes);
          const e=new W.Instance(mod,{m:{a,b,f(){seen=view(b)[0];view(b)[0]=44;a.grow(1)}}}).exports;
          if(e.a!==a || e.b!==b || e.c===a || e.c===b || e.c!==e.d || view(e.c)[3]!==71)return false;
          e.f();
          if(seen!==23 || view(a)[0]!==0 || view(e.c)[0]!==44 || view(e.c).length!==131072 || view(a).length!==131072)return false;
          const other=new W.Instance(mod,{m:{a,b:a,f(){}}}).exports;
          other.f();
          return other.a===other.b && view(a)[0]===23 && view(other.c)[0]===23 && view(e.c)[0]===44;
        })"#);
    }

    #[test]
    fn failed_initialization_keeps_earlier_imported_writes() {
        js(r#"(W=>{
            const memory=new W.Memory({initial:1});
            const mod=new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,
                2,8,1,1,109,1,97,2,0,1,
                11,15,2,0,65,0,11,1,42,0,65,128,128,4,11,1,82));
            try { new W.Instance(mod,{m:{a:memory}}); return false; }
            catch(e){return e instanceof W.RuntimeError && new Uint8Array(memory.buffer)[0]===42;}
        })"#);
    }

    #[test]
    fn linked_table_observes_js_writes_and_element_initialization() {
        js(r#"(W=>{
          const module=(...sections)=>new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,
            1,5,1,96,0,1,127,...sections));
          const producer=module(3,2,1,0,4,4,1,112,0,1,7,5,1,1,116,1,0,
            9,7,1,0,65,0,11,1,0,10,6,1,4,0,65,42,11);
          const consumer=module(2,9,1,1,109,1,116,1,112,0,1,3,2,1,0,
            7,9,2,1,102,0,0,1,116,1,0,10,9,1,7,0,65,0,17,0,0,11);
          const t=new W.Instance(producer).exports.t;
          const original=t.get(0);
          const e=new W.Instance(consumer,{m:{t}}).exports;
          if (e.t!==t || original()!==42 || e.f()!==42) return false;
          t.set(0,null);
          try { e.f(); return false; } catch (err) { if (!(err instanceof W.RuntimeError)) return false; }
          t.set(0,original);
          return e.f()===42;
        })"#);
    }

    #[test]
    fn function_global_initializes_importing_table() {
        js(r#"(W=>{
          const module=(...sections)=>new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,
            1,5,1,96,0,1,127,...sections));
          const producer=module(3,2,1,0,6,6,1,112,0,210,0,11,7,5,1,1,103,3,0,
            9,5,1,3,0,1,0,10,6,1,4,0,65,42,11);
          const consumer=module(2,8,1,1,109,1,103,3,112,0,3,2,1,0,4,4,1,112,0,1,
            7,5,1,1,102,0,0,9,9,1,4,65,0,11,1,35,0,11,10,9,1,7,0,65,0,17,0,0,11);
          const g=new W.Instance(producer).exports.g;
          return g.value()===42 && new W.Instance(consumer,{m:{g}}).exports.f()===42;
        })"#);
    }

    #[test]
    fn vector_global_links_without_exposing_vector_to_js() {
        js(r#"(W=>{
          const module=(...sections)=>new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,...sections));
          const producer=module(1,5,1,96,0,1,127,3,2,1,0,
            6,22,1,123,1,253,12,42,...Array(15).fill(0),11,
            7,9,2,1,103,3,0,1,102,0,0,10,9,1,7,0,35,0,253,27,0,11);
          const consumer=module(1,4,1,96,0,0,2,8,1,1,109,1,103,3,123,1,
            3,2,1,0,7,5,1,1,102,0,0,10,10,1,8,0,65,7,253,17,36,0,11);
          const {g,f}=new W.Instance(producer).exports;
          if(f()!==42)return false;
          new W.Instance(consumer,{m:{g}}).exports.f();
          try { g.value; return false; } catch(e) {return e instanceof TypeError && f()===7;}
        })"#);
    }

    #[test]
    fn tag_identity_and_link_type() {
        js(r#"(W=>{
          const module=(...sections)=>new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,
            1,5,1,96,1,127,0,...sections,7,5,1,1,116,4,0));
          const producer=module(13,3,1,0,0);
          const consumer=module(2,8,1,1,109,1,116,4,0,0);
          const t=new W.Instance(producer).exports.t;
          if (!(t instanceof W.Tag) || t.type().parameters[0]!=="i32" ||
              W.Module.imports(consumer)[0].kind!=="tag" ||
              new W.Instance(consumer,{m:{t}}).exports.t!==t) return false;
          try { new W.Instance(consumer,{m:{t:new W.Tag({parameters:["i64"]})}}); return false; }
          catch(err){return err instanceof W.LinkError;}
        })"#);
    }

    #[test]
    fn private_table_initializer_precedes_active_elements() {
        js(r#"(W=>{
            // Initialize both slots with f0, then overwrite slot 1 with f1.
            const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,
                1,10,2,96,0,1,127,96,1,127,1,127,3,4,3,0,0,1,
                4,10,1,64,0,100,112,0,2,210,0,11,
                7,5,1,1,102,0,2,9,7,1,0,65,1,11,1,1,
                10,19,3,4,0,65,8,11,4,0,65,9,11,7,0,32,0,17,0,0,11);
            const {f}=new W.Instance(new W.Module(bytes)).exports;
            return f(0)===8 && f(1)===9;
        })"#);
    }

    #[test]
    fn typed_block_requires_valid_original() {
        // (block (result (ref null 0)) (ref.null 0))
        let mut bytes = [
            0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 10, 11, 1, 9, 0, 2, 99, 0,
            208, 0, 11, 26, 11,
        ];
        let (lowered, _) = adapt_module(&bytes).unwrap();
        Module::validate(&engine(), &lowered).unwrap();
        bytes[29] = 1;
        assert!(adapt_module(&bytes).is_none());
    }

    #[test]
    fn memory_budget_and_binary_validation() {
        js(r#"(W=>{
          const mod=new W.Module(Uint8Array.of(0,97,115,109,1,0,0,0,
            5,7,2,0,128,4,0,129,4,7,9,2,1,97,2,0,1,98,2,1));
          try { new W.Instance(mod); return false; }
          catch(e){return e instanceof RangeError;}
        })"#);
        let header = [0, 97, 115, 109, 1, 0, 0, 0];
        for count in [2, MAX_MEMORIES, MAX_MEMORIES + 1] {
            let mut bytes = header.to_vec();
            bytes.extend([5, (count * 2 + 1) as u8, count as u8]);
            for _ in 0..count {
                bytes.extend([0, 0]);
            }
            let compiled = checked_module(&engine(), &bytes, |e, b| Module::new(e, b));
            assert_eq!(compiled.is_ok(), count <= MAX_MEMORIES);
            bytes.pop();
            assert!(checked_module(&engine(), &bytes, |e, b| Module::new(e, b)).is_err());
        }
        let mut state = Execution {
            bytes: 0,
            pending_growth: 0,
            callback: None,
        };
        let limit = boa_engine::builtins::array_buffer::ArrayBuffer::WASM_LIMIT as usize;
        assert!(state.memory_growing(0, limit, None).unwrap());
        assert!(!state.memory_growing(0, 65536, None).unwrap());
    }

    #[test]
    fn externrefs_and_mutable_globals_survive_linking() {
        js(r#"(W=>{
          const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,
            1,6,1,96,1,111,1,111,2,8,1,1,109,1,103,3,127,1,3,2,1,0,
            7,9,2,1,103,3,0,1,102,0,0,
            10,13,1,11,0,35,0,65,1,106,36,0,32,0,11);
          const g=new W.Global({value:"i32",mutable:true},9);
          const e=new W.Instance(new W.Module(bytes),{m:{g}}).exports;
          const ref={};
          if(e.g!==g || e.f(ref)!==ref || g.value!==10)return false;
          g.value=77;
          return e.f(null)===null && g.value===78 && e.f(undefined)===undefined;
        })"#);
    }
}
