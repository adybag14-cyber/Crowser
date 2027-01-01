//! Compatibility for modules which declare unused host reference signatures.
//!
//! Some producers include a common set of function imports in every module.
//! A module that never calls or exposes such a function doesn't need the
//! runtime representation of that signature's GC references. Retain all
//! imports in original order, including observable JS namespace lookups and
//! callability checks. Only adapt isolated, unobservable reference types for
//! Wasmi after validating the complete original module with wasmparser.
use wasmparser::{
    BinaryReader, ExternalKind, Operator, Parser, Payload, RefType, TypeRef, ValType, Validator,
};

/// This is deliberately conservative. Reject subtype groups, indirect call
/// paths, elements, reference-valued globals, start hooks, and any actual
/// use of a function that would need a different reference representation.
pub(super) fn adapt(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut changed_types = Vec::new();
    let mut opaque_imports = Vec::new();
    let mut positions = Vec::new();
    for item in Parser::new(0).parse_all(bytes) {
        match item.ok()? {
            Payload::TypeSection(types) => {
                let start = types.original_position();
                let mut reader = BinaryReader::new(bytes.get(start..types.range().end)?, start);
                for _ in 0..types.count() {
                    if reader.read_u8().ok()? != 0x60 {
                        return None;
                    }
                    let before = positions.len();
                    for _ in 0..2 {
                        let count = reader.read_var_u32().ok()?;
                        for _ in 0..count {
                            let pos = reader.original_position();
                            if let ValType::Ref(reference) = reader.read().ok()? {
                                if reference == RefType::EXTERNREF || reference == RefType::FUNCREF
                                {
                                    continue;
                                }
                                if ![
                                    RefType::ANYREF,
                                    RefType::EQREF,
                                    RefType::STRUCTREF,
                                    RefType::ARRAYREF,
                                    RefType::I31REF,
                                ]
                                .contains(&reference)
                                    || reader.original_position() != pos + 1
                                {
                                    return None;
                                }
                                positions.push(pos);
                            }
                        }
                    }
                    changed_types.push(positions.len() != before);
                }
                if positions.is_empty() || !reader.eof() {
                    return None;
                }
            }
            Payload::ImportSection(section) => {
                for item in section {
                    match item.ok()?.ty {
                        TypeRef::Func(index) => {
                            opaque_imports.push(*changed_types.get(index as usize)?)
                        }
                        TypeRef::Global(g) if !g.content_type.is_reference_type() => {}
                        TypeRef::Memory(_) => {}
                        _ => return None,
                    }
                }
            }
            Payload::FunctionSection(section) => {
                for index in section {
                    if *changed_types.get(index.ok()? as usize)? {
                        return None;
                    }
                }
            }
            Payload::TableSection(_)
            | Payload::ElementSection(_)
            | Payload::StartSection { .. }
            | Payload::TagSection(_) => return None,
            Payload::GlobalSection(section) => {
                for global in section {
                    if global.ok()?.ty.content_type.is_reference_type() {
                        return None;
                    }
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    let export = export.ok()?;
                    if export.kind == ExternalKind::Func
                        && opaque_imports.get(export.index as usize) == Some(&true)
                    {
                        return None;
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().ok()?;
                while !reader.eof() {
                    match reader.read().ok()? {
                        Operator::Call { function_index }
                        | Operator::ReturnCall { function_index }
                        | Operator::RefFunc { function_index }
                            if opaque_imports.get(function_index as usize) == Some(&true) =>
                        {
                            return None;
                        }
                        Operator::CallIndirect { .. }
                        | Operator::ReturnCallIndirect { .. }
                        | Operator::CallRef { .. }
                        | Operator::ReturnCallRef { .. } => return None,
                        _ => {}
                    }
                }
            }
            Payload::Version {
                encoding: wasmparser::Encoding::Module,
                ..
            }
            | Payload::MemorySection(_)
            | Payload::CustomSection(_)
            | Payload::CodeSectionStart { .. }
            | Payload::DataSection(_)
            | Payload::DataCountSection { .. }
            | Payload::End(_) => {}
            _ => return None,
        }
    }
    if !opaque_imports.iter().any(|&item| item) {
        return None;
    }
    Validator::new().validate_all(bytes).ok()?;
    let mut adapted = bytes.to_vec();
    for pos in positions {
        // Nullable externref is Wasmi's opaque reference type. No execution
        // path can reach these import signatures in this module.
        adapted[pos] = 0x6f;
    }
    Some(adapted)
}

/// Imported string constants are immutable, non-null externrefs. Wasmi
/// represents them with nullable externref globals. The original validation
/// and the linker-supplied string guarantee the stronger invariant.
pub(super) fn string_imports(bytes: &[u8], namespace: &str) -> Option<Vec<u8>> {
    Validator::new().validate_all(bytes).ok()?;
    let mut reader = BinaryReader::new(bytes.get(8..)?, 8);
    while !reader.eof() {
        let start = reader.original_position();
        let id = reader.read_u8().ok()?;
        let mut section = reader.read_reader().ok()?;
        if id != 2 {
            continue;
        }
        let mut body = Vec::new();
        let count = section.read_var_u32().ok()?;
        super::write_length(&mut body, count as usize);
        for _ in 0..count {
            let at = section.original_position();
            let import = section.read::<wasmparser::Import>().ok()?;
            if import.module != namespace {
                body.extend_from_slice(&bytes[at..section.original_position()]);
                continue;
            }
            let TypeRef::Global(g) = import.ty else {
                return None;
            };
            if g.mutable
                || g.shared
                || !matches!(
                    g.content_type,
                    ValType::Ref(RefType::EXTERN | RefType::EXTERNREF)
                )
            {
                return None;
            }
            for field in [import.module, import.name] {
                super::write_length(&mut body, field.len());
                body.extend_from_slice(field.as_bytes());
            }
            body.extend_from_slice(&[3, 0x6f, 0]);
        }
        let mut out = bytes[..start].to_vec();
        out.push(id);
        super::write_length(&mut out, body.len());
        out.extend(body);
        out.extend_from_slice(&bytes[reader.original_position()..]);
        return Some(out);
    }
    Some(bytes.to_vec())
}

// Wasmi does not implement the GC proposal. Use a bounded interpreter for
// closed reference modules. The original binary is validated by wasmparser
// before decoding. Unsupported sections and operators reject the module
// before instantiation. No Wasmi store handles cross into this interpreter.
use super::{
    Context, Finalize, JsArray, JsData, JsObject, JsResult, JsString, JsValue, Trace, arg,
    illegal_invocation, runtime_error, type_error,
};
use boa_gc::GcRefCell;
use wasmparser::{
    AbstractHeapType, BlockType, ConstExpr, ElementItems, ElementKind, HeapType, OperatorsReader,
    StorageType, SubType,
};

const MAX_SLOTS: usize = 262144;
const MAX_DEPTH: usize = 1024;
type Expr = std::ops::Range<usize>;

#[derive(Trace, Finalize, JsData)]
pub(super) struct GcModule {
    #[unsafe_ignore_trace]
    pub(super) bytes: Vec<u8>,
    #[unsafe_ignore_trace]
    code: Code,
}

#[derive(Default)]
struct Code {
    types: Vec<SubType>,
    // Validator-interned IDs identify equivalent recursive type groups.
    ids: Vec<wasmparser::types::CoreTypeId>,
    funcs: Vec<u32>,
    tags: Vec<u32>,
    bodies: Vec<(Vec<ValType>, Expr)>,
    exports: Vec<(String, ExternalKind, u32)>,
    global_types: Vec<wasmparser::GlobalType>,
    table_types: Vec<wasmparser::TableType>,
    imports: Vec<(String, String, TypeRef)>,
    globals: Vec<Expr>,
    tables: Vec<(usize, usize, Option<Expr>)>,
    elements: Vec<Segment>,
    data: Vec<Vec<u8>>,
}

struct Segment {
    active: Option<(u32, Expr)>,
    declared: bool,
    items: Vec<Initializer>,
}
enum Initializer {
    Func(u32),
    Expr(Expr),
}

fn expression(mut reader: OperatorsReader<'_>) -> Option<Expr> {
    use Operator::*;
    let start = reader.original_position();
    while !reader.eof() {
        match reader.read().ok()? {
            Block { .. }
            | If { .. }
            | Else
            | Nop
            | End
            | Return
            | Throw { .. }
            | ThrowRef
            | TryTable { .. }
            | Unreachable
            | Drop
            | Br { .. }
            | BrIf { .. }
            | BrOnCast { .. }
            | BrOnCastFail { .. }
            | BrOnNull { .. }
            | BrOnNonNull { .. }
            | Call { .. }
            | CallIndirect { .. }
            | CallRef { .. }
            | ReturnCall { .. }
            | ReturnCallRef { .. }
            | ReturnCallIndirect { .. }
            | LocalTee { .. }
            | LocalGet { .. }
            | LocalSet { .. }
            | GlobalGet { .. }
            | GlobalSet { .. }
            | I32Const { .. }
            | I64Const { .. }
            | F32Const { .. }
            | F64Const { .. }
            | I32Add
            | I32Sub
            | I32Mul
            | I32Eq
            | I32Ne
            | I64Eq
            | I64Add
            | I64Sub
            | I64Mul
            | I64LeU
            | I64Eqz
            | I32Eqz
            | I32x4ExtractLane { .. }
            | RefNull { .. }
            | RefFunc { .. }
            | RefIsNull
            | RefAsNonNull
            | RefEq
            | RefI31
            | I31GetU
            | I31GetS
            | AnyConvertExtern
            | ExternConvertAny
            | RefTestNonNull { .. }
            | RefTestNullable { .. }
            | RefCastNonNull { .. }
            | RefCastNullable { .. }
            | StructNew { .. }
            | StructNewDefault { .. }
            | StructGet { .. }
            | StructGetS { .. }
            | StructGetU { .. }
            | StructSet { .. }
            | ArrayNew { .. }
            | ArrayNewDefault { .. }
            | ArrayNewFixed { .. }
            | ArrayNewData { .. }
            | ArrayNewElem { .. }
            | ArrayGet { .. }
            | ArrayGetS { .. }
            | ArrayGetU { .. }
            | ArraySet { .. }
            | ArrayLen
            | ArrayFill { .. }
            | ArrayCopy { .. }
            | ArrayInitData { .. }
            | ArrayInitElem { .. }
            | DataDrop { .. }
            | ElemDrop { .. }
            | TableGet { .. }
            | TableSet { .. }
            | TableGrow { .. }
            | TableSize { .. }
            | TableInit { .. }
            | TableCopy { .. }
            | TableFill { .. } => {}
            _ => return None,
        }
    }
    Some(start..reader.original_position())
}

fn constant(expr: ConstExpr<'_>) -> Option<Expr> {
    expression(expr.get_operators_reader())
}

pub(super) fn compile(bytes: &[u8]) -> Option<GcModule> {
    if bytes.len() > 32768 {
        return None;
    }
    let validated = Validator::new().validate_all(bytes).ok()?;
    let mut code = Code::default();
    let mut gc = false;
    let mut total = 0;
    for part in Parser::new(0).parse_all(bytes) {
        match part.ok()? {
            Payload::Version {
                encoding: wasmparser::Encoding::Module,
                ..
            }
            | Payload::CodeSectionStart { .. }
            | Payload::DataCountSection { .. }
            | Payload::CustomSection(_)
            | Payload::End(_) => {}
            Payload::TypeSection(section) => {
                for group in section {
                    let group = group.ok()?;
                    gc |= group.is_explicit_rec_group();
                    for ty in group.into_types() {
                        if code.types.len() >= 512 || ty.composite_type.shared {
                            return None;
                        }
                        gc |= !ty.is_final || ty.supertype_idx.is_some();
                        if let wasmparser::CompositeInnerType::Func(f) = &ty.composite_type.inner {
                            if f.params().len() > 256 || f.results().len() > 256 {
                                return None;
                            }
                            gc |= f
                                .params()
                                .iter()
                                .chain(f.results())
                                .any(|v| v.is_reference_type());
                        } else {
                            gc = true;
                        }
                        code.ids.push(
                            validated
                                .as_ref()
                                .core_type_at_in_module(code.types.len() as u32),
                        );
                        code.types.push(ty);
                    }
                }
            }
            Payload::ImportSection(section) if section.count() <= 128 => {
                for import in section {
                    let import = import.ok()?;
                    match import.ty {
                        TypeRef::Global(ty)
                            if !ty.mutable
                                && !ty.shared
                                && matches!(
                                    ty.content_type,
                                    ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64
                                ) =>
                        {
                            code.global_types.push(ty);
                        }
                        TypeRef::Global(g) if !g.shared && g.content_type.is_reference_type() => {
                            gc = true;
                        }
                        TypeRef::Table(t) if !t.shared && !t.table64 && t.initial <= 65536 => {
                            gc = true;
                        }
                        // A signature-only module can link typed functions
                        // without transferring any references across stores.
                        TypeRef::Func(_) => {}
                        _ => return None,
                    }
                    code.imports.push((
                        import.module.to_owned(),
                        import.name.to_owned(),
                        import.ty,
                    ));
                }
            }
            Payload::TagSection(section) if section.count() <= 128 => {
                for tag in section {
                    let index = tag.ok()?.func_type_idx;
                    let ty = code.types.get(index as usize)?.unwrap_func();
                    if ty.params().iter().any(|p| {
                        !matches!(
                            *p,
                            ValType::I32
                                | ValType::I64
                                | ValType::F32
                                | ValType::F64
                                | ValType::EXTERNREF
                                | ValType::FUNCREF
                        )
                    }) {
                        return None;
                    }
                    code.tags.push(index);
                }
                gc = true;
            }
            Payload::FunctionSection(section) if section.count() <= 512 => {
                for f in section {
                    code.funcs.push(f.ok()?);
                }
            }
            Payload::GlobalSection(section) if section.count() <= 256 => {
                for g in section {
                    let g = g.ok()?;
                    if g.ty.shared {
                        return None;
                    }
                    gc |= g.ty.content_type.is_reference_type();
                    code.global_types.push(g.ty);
                    code.globals.push(constant(g.init_expr)?);
                }
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.ok()?;
                    if !matches!(
                        e.kind,
                        ExternalKind::Func | ExternalKind::Global | ExternalKind::Table
                    ) {
                        return None;
                    }
                    code.exports.push((e.name.to_owned(), e.kind, e.index));
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut locals = Vec::new();
                for entry in body.get_locals_reader().ok()? {
                    let (n, v) = entry.ok()?;
                    total += n as usize;
                    if total > 8192 {
                        return None;
                    }
                    gc |= v.is_reference_type();
                    locals.resize(locals.len() + n as usize, v);
                }
                let expr = expression(body.get_operators_reader().ok()?)?;
                if !gc {
                    gc = body.get_operators_reader().ok()?.into_iter().any(|op| {
                        matches!(
                            op,
                            Ok(Operator::CallRef { .. } | Operator::ReturnCallRef { .. })
                        )
                    });
                }
                code.bodies.push((locals, expr));
            }
            Payload::TableSection(section) if section.count() <= 8 => {
                for t in section {
                    let t = t.ok()?;
                    gc |= !matches!(t.ty.element_type, RefType::EXTERNREF | RefType::FUNCREF);
                    if t.ty.table64 || t.ty.shared || t.ty.initial > 65536 {
                        return None;
                    }
                    let init = match t.init {
                        wasmparser::TableInit::RefNull => None,
                        wasmparser::TableInit::Expr(e) => Some(constant(e)?),
                    };
                    code.table_types.push(t.ty);
                    code.tables.push((
                        t.ty.initial as usize,
                        t.ty.maximum.unwrap_or(65536).min(65536) as usize,
                        init,
                    ));
                }
            }
            Payload::ElementSection(section) => {
                for e in section {
                    let e = e.ok()?;
                    let declared = matches!(e.kind, ElementKind::Declared);
                    let active = match e.kind {
                        ElementKind::Active {
                            table_index,
                            offset_expr,
                        } => Some((table_index.unwrap_or(0), constant(offset_expr)?)),
                        _ => None,
                    };
                    let mut items = Vec::new();
                    match e.items {
                        ElementItems::Functions(list) => {
                            for f in list {
                                items.push(Initializer::Func(f.ok()?));
                            }
                        }
                        ElementItems::Expressions(_, list) => {
                            for item in list {
                                items.push(Initializer::Expr(constant(item.ok()?)?));
                            }
                        }
                    }
                    code.elements.push(Segment {
                        active,
                        declared,
                        items,
                    });
                }
            }
            Payload::DataSection(section) => {
                for d in section {
                    let d = d.ok()?;
                    if !matches!(d.kind, wasmparser::DataKind::Passive) {
                        return None;
                    }
                    code.data.push(d.data.to_vec());
                }
            }
            _ => return None,
        }
    }
    // Do not copy a mutable store object into the reference interpreter.
    // Import-only modules need the type check but never read the binding.
    if code.imports.iter().any(|i| match i.2 {
        TypeRef::Func(_) | TypeRef::Table(_) => true,
        TypeRef::Global(g) => g.content_type.is_reference_type(),
        _ => false,
    }) && !(code.funcs.is_empty()
        && code.globals.is_empty()
        && code.tables.is_empty()
        && code.exports.is_empty()
        && code.elements.is_empty())
    {
        return None;
    }
    gc.then(|| GcModule {
        bytes: bytes.to_vec(),
        code,
    })
}

#[derive(Clone, Trace, Finalize)]
enum Value {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    V128([u8; 16]),
    Null,
    I31(i32),
    Func(u32),
    Heap(JsObject),
    Exception(JsObject),
    Host(JsValue),
}

#[derive(Trace, Finalize, JsData)]
struct ExceptionPayload {
    tag: u32,
    values: Vec<Value>,
}

struct Label {
    base: usize,
    arity: usize,
    catches: Vec<wasmparser::Catch>,
}

#[derive(Trace, Finalize, JsData)]
struct Aggregate {
    module: JsObject,
    ty: u32,
    array: bool,
    fields: GcRefCell<Vec<Value>>,
}

#[derive(Default, Trace, Finalize)]
struct State {
    thrown: Option<(u32, Vec<Value>)>,
    globals: Vec<Value>,
    tables: Vec<Vec<Value>>,
    elements: Vec<Vec<Value>>,
    data: Vec<Vec<u8>>,
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct GcInstance {
    module: JsObject,
    state: GcRefCell<State>,
    lookup: JsObject,
    exception: JsObject,
}

impl Value {
    fn zero(ty: ValType) -> Self {
        match ty {
            ValType::I32 => Self::I32(0),
            ValType::I64 => Self::I64(0),
            ValType::F32 => Self::F32(0.),
            ValType::F64 => Self::F64(0.),
            ValType::V128 => Self::V128([0; 16]),
            ValType::Ref(_) => Self::Null,
        }
    }
    fn i32(&self) -> Option<i32> {
        match self {
            Self::I32(i) => Some(*i),
            _ => None,
        }
    }
    fn index(&self) -> Option<usize> {
        Some(self.i32()? as u32 as usize)
    }
    fn object(&self) -> Option<&JsObject> {
        if let Self::Heap(o) = self {
            Some(o)
        } else {
            None
        }
    }
    fn packed(&self, ty: StorageType, signed: bool) -> Option<Self> {
        Some(match ty {
            StorageType::I8 if signed => Self::I32(self.i32()? as i8 as i32),
            StorageType::I8 => Self::I32(self.i32()? as u8 as i32),
            StorageType::I16 if signed => Self::I32(self.i32()? as i16 as i32),
            StorageType::I16 => Self::I32(self.i32()? as u16 as i32),
            _ => self.clone(),
        })
    }
}

impl Code {
    fn signature(&self, index: u32) -> &wasmparser::FuncType {
        self.types[self.funcs[index as usize] as usize].unwrap_func()
    }
    fn subtype(&self, mut a: u32, b: u32) -> bool {
        loop {
            if self.ids[a as usize] == self.ids[b as usize] {
                return true;
            }
            let Some(parent) = self.types[a as usize]
                .supertype_idx
                .and_then(|i| i.as_module_index())
            else {
                return false;
            };
            a = parent;
        }
    }
    fn matches(&self, v: &Value, ty: HeapType, nullable: bool) -> bool {
        use AbstractHeapType as H;
        if matches!(v, Value::Null) {
            return nullable;
        }
        match ty {
            HeapType::Concrete(idx) => {
                let Some(index) = idx.as_module_index() else {
                    return false;
                };
                let actual = match v {
                    Value::Func(f) => self.funcs[*f as usize],
                    Value::Heap(o) => o.downcast_ref::<Aggregate>().unwrap().ty,
                    _ => return false,
                };
                self.subtype(actual, index)
            }
            HeapType::Abstract { ty, .. } => match ty {
                H::Any => !matches!(v, Value::Func(_) | Value::Exception(_)),
                H::Exn => matches!(v, Value::Exception(_)),
                H::Eq => matches!(v, Value::I31(_) | Value::Heap(_)),
                H::I31 => matches!(v, Value::I31(_)),
                H::Struct | H::Array => v.object().is_some_and(|o| {
                    o.downcast_ref::<Aggregate>().unwrap().array == (ty == H::Array)
                }),
                H::Func => matches!(v, Value::Func(_)),
                H::Extern => true,
                _ => false,
            },
        }
    }
}

struct Machine<'a> {
    module: &'a JsObject,
    program: &'a GcModule,
    state: &'a mut State,
    fuel: usize,
    allocation: usize,
}

fn read_data(bytes: &[u8], offset: usize, count: usize, ty: StorageType) -> Option<Vec<Value>> {
    let width = match ty {
        StorageType::I8 => 1,
        StorageType::I16 => 2,
        StorageType::Val(ValType::I32 | ValType::F32) => 4,
        StorageType::Val(ValType::I64 | ValType::F64) => 8,
        StorageType::Val(ValType::V128) => 16,
        _ => return None,
    };
    let slice = bytes.get(offset..)?.get(..count.checked_mul(width)?)?;
    slice
        .chunks_exact(width)
        .map(|v| {
            Some(match ty {
                StorageType::I8 => Value::I32(v[0] as i32),
                StorageType::I16 => Value::I32(u16::from_le_bytes(v.try_into().ok()?) as i32),
                StorageType::Val(ValType::I32) => {
                    Value::I32(i32::from_le_bytes(v.try_into().ok()?))
                }
                StorageType::Val(ValType::I64) => {
                    Value::I64(i64::from_le_bytes(v.try_into().ok()?))
                }
                StorageType::Val(ValType::F32) => {
                    Value::F32(f32::from_le_bytes(v.try_into().ok()?))
                }
                StorageType::Val(ValType::F64) => {
                    Value::F64(f64::from_le_bytes(v.try_into().ok()?))
                }
                StorageType::Val(ValType::V128) => Value::V128(v.try_into().ok()?),
                _ => return None,
            })
        })
        .collect()
}

fn write_slice(target: &mut [Value], start: usize, values: &[Value]) -> Option<()> {
    target
        .get_mut(start..)?
        .get_mut(..values.len())?
        .clone_from_slice(values);
    Some(())
}

impl Machine<'_> {
    fn init(&mut self) -> Option<()> {
        let code = &self.program.code;
        self.state.data.clone_from(&code.data);
        for &(size, _, ref initial) in &code.tables {
            self.allocation = self.allocation.checked_sub(size)?;
            let value = match initial {
                Some(e) => self.eval(e, vec![], 0)?.pop()?,
                None => Value::Null,
            };
            self.state.tables.push(vec![value; size]);
        }
        for expr in &code.globals {
            let value = self.eval(expr, vec![], 0)?.pop()?;
            self.state.globals.push(value);
        }
        for segment in &code.elements {
            let mut values = Vec::new();
            for item in &segment.items {
                values.push(match item {
                    Initializer::Expr(e) => self.eval(e, vec![], 0)?.pop()?,
                    Initializer::Func(i) => Value::Func(*i),
                });
            }
            if let Some((i, expr)) = &segment.active {
                let offset = self.eval(expr, vec![], 0)?.pop()?.index()?;
                write_slice(&mut self.state.tables[*i as usize], offset, &values)?;
                values.clear();
            } else if segment.declared {
                values.clear();
            }
            self.state.elements.push(values);
        }
        Some(())
    }
    fn create(&mut self, ty: u32, array: bool, fields: Vec<Value>) -> Option<Value> {
        self.allocation = self.allocation.checked_sub(fields.len() + 1)?;
        Some(Value::Heap(JsObject::from_proto_and_data(
            None,
            Aggregate {
                module: self.module.clone(),
                ty,
                array,
                fields: GcRefCell::new(fields),
            },
        )))
    }
    fn call(&mut self, index: u32, mut args: Vec<Value>, depth: usize) -> Option<Vec<Value>> {
        if depth >= MAX_DEPTH {
            return None;
        }
        let code = &self.program.code;
        let (locals, expr) = code.bodies.get(index as usize)?;
        self.fuel = self.fuel.checked_sub(locals.len() + args.len())?;
        args.extend(locals.iter().copied().map(Value::zero));
        let mut stack = self.eval(expr, args, depth)?;
        Some(
            stack.split_off(
                stack
                    .len()
                    .checked_sub(code.signature(index).results().len())?,
            ),
        )
    }

    fn eval(&mut self, expr: &Expr, mut locals: Vec<Value>, depth: usize) -> Option<Vec<Value>> {
        use Operator::*;
        let code = &self.program.code;
        let mut reader = BinaryReader::new(&self.program.bytes[expr.clone()], expr.start);
        let mut stack: Vec<Value> = Vec::new();
        let mut blocks: Vec<Label> = Vec::new();
        let array_type = |i: u32| code.types[i as usize].unwrap_array().0.element_type;
        // Keep guest frames off the host call stack. Each continuation
        // owns the caller's operand stack and labels. A tail call discards
        // the current frame and reuses its continuation.
        let mut callers = Vec::new();
        let mut live_slots = locals.len();
        let mut returning = false;
        'execute: loop {
            self.fuel = self.fuel.checked_sub(1)?;
            let op = if std::mem::take(&mut returning) {
                Return
            } else {
                reader.read_operator().ok()?
            };
            if matches!(op, Return) || matches!(op, End) && blocks.is_empty() {
                let Some((saved, variables, labels, mut operands, arity)) = callers.pop() else {
                    break;
                };
                live_slots -= locals.len();
                reader = saved;
                locals = variables;
                blocks = labels;
                let results = stack.split_off(stack.len().checked_sub(arity)?);
                std::mem::swap(&mut stack, &mut operands);
                live_slots -= stack.len();
                stack.extend(results);
                continue;
            }
            let mut branch = None;
            let value = match op {
                End => {
                    blocks.pop()?;
                    continue;
                }
                Else => {
                    branch = Some(0);
                    None
                }
                Nop => continue,
                Throw { .. } | ThrowRef => {
                    use wasmparser::Catch;
                    let (tag, payload, object) = match op {
                        Throw { tag_index } => {
                            let ty = code.tags[tag_index as usize];
                            let arity = code.types[ty as usize].unwrap_func().params().len();
                            let values = stack.split_off(stack.len().checked_sub(arity)?);
                            (tag_index, values, None)
                        }
                        ThrowRef => {
                            let Value::Exception(ref object) = stack.pop()? else {
                                // A null exception reference traps. Traps bypass catch clauses.
                                return None;
                            };
                            let data = object.downcast_ref::<ExceptionPayload>()?;
                            self.fuel = self.fuel.checked_sub(data.values.len())?;
                            (data.tag, data.values.clone(), Some(object.clone()))
                        }
                        _ => unreachable!(),
                    };
                    // Search innermost handlers first, preserving source order
                    // within a try_table. Clause targets are relative to the
                    // enclosing label, outside the try_table itself.
                    let (level, typed, by_ref) = 'search: loop {
                        for (depth, block) in blocks.iter().rev().enumerate() {
                            self.fuel = self.fuel.checked_sub(block.catches.len() + 1)?;
                            for clause in &block.catches {
                                let (label, typed, by_ref) = match *clause {
                                    Catch::One { tag: t, label } if t == tag => {
                                        (label, true, false)
                                    }
                                    Catch::OneRef { tag: t, label } if t == tag => {
                                        (label, true, true)
                                    }
                                    Catch::All { label } => (label, false, false),
                                    Catch::AllRef { label } => (label, false, true),
                                    _ => continue,
                                };
                                break 'search (depth as u32 + 1 + label, typed, by_ref);
                            }
                        }
                        let Some((saved, variables, labels, operands, _)) = callers.pop() else {
                            self.state.thrown = Some((tag, payload));
                            return None;
                        };
                        live_slots -= locals.len();
                        reader = saved;
                        locals = variables;
                        blocks = labels;
                        stack = operands;
                        live_slots -= stack.len();
                    };
                    if typed {
                        self.fuel = self.fuel.checked_sub(payload.len())?;
                        stack.extend_from_slice(&payload);
                    }
                    if by_ref {
                        let object = if let Some(object) = object {
                            object
                        } else {
                            self.allocation = self.allocation.checked_sub(payload.len() + 1)?;
                            JsObject::from_proto_and_data(
                                None,
                                ExceptionPayload {
                                    tag,
                                    values: payload,
                                },
                            )
                        };
                        stack.push(Value::Exception(object));
                    }
                    branch = Some(level);
                    None
                }
                Unreachable => return None,
                Block { .. } | If { .. } | TryTable { .. } => {
                    if matches!(op, If { .. }) && stack.pop()?.i32()? == 0 {
                        let mut nested = 0;
                        loop {
                            self.fuel = self.fuel.checked_sub(1)?;
                            match reader.read_operator().ok()? {
                                Block { .. } | If { .. } | TryTable { .. } => nested += 1,
                                Else if nested == 0 => break,
                                End if nested == 0 => {
                                    // With no else the validator ensures the
                                    // block parameters are also its results.
                                    continue 'execute;
                                }
                                End => nested -= 1,
                                _ => {}
                            }
                        }
                    }
                    let (blockty, catches) = match op {
                        Block { blockty } | If { blockty } => (blockty, Vec::new()),
                        TryTable { try_table } => {
                            self.fuel = self.fuel.checked_sub(try_table.catches.len())?;
                            self.allocation =
                                self.allocation.checked_sub(try_table.catches.len())?;
                            (try_table.ty, try_table.catches)
                        }
                        _ => unreachable!(),
                    };
                    let (params, results) = match blockty {
                        BlockType::Empty => (0, 0),
                        BlockType::Type(_) => (0, 1),
                        BlockType::FuncType(index) => {
                            let ty = code.types[index as usize].unwrap_func();
                            (ty.params().len(), ty.results().len())
                        }
                    };
                    blocks.push(Label {
                        base: stack.len().checked_sub(params)?,
                        arity: results,
                        catches,
                    });
                    continue;
                }
                Drop => {
                    stack.pop()?;
                    continue;
                }
                Br { relative_depth } => {
                    branch = Some(relative_depth);
                    None
                }
                BrIf { relative_depth } => {
                    if stack.pop()?.i32()? != 0 {
                        branch = Some(relative_depth);
                    }
                    None
                }
                BrOnNull { relative_depth } | BrOnNonNull { relative_depth } => {
                    let null = matches!(stack.last()?, Value::Null);
                    if null {
                        stack.pop()?;
                    }
                    if null == matches!(op, BrOnNull { .. }) {
                        branch = Some(relative_depth);
                    }
                    None
                }
                BrOnCast {
                    relative_depth,
                    to_ref_type,
                    ..
                }
                | BrOnCastFail {
                    relative_depth,
                    to_ref_type,
                    ..
                } => {
                    if code.matches(
                        stack.last()?,
                        to_ref_type.heap_type(),
                        to_ref_type.is_nullable(),
                    ) == matches!(op, BrOnCast { .. })
                    {
                        branch = Some(relative_depth);
                    }
                    None
                }
                Call { .. }
                | CallIndirect { .. }
                | CallRef { .. }
                | ReturnCall { .. }
                | ReturnCallRef { .. }
                | ReturnCallIndirect { .. } => {
                    let tail = matches!(
                        op,
                        ReturnCall { .. } | ReturnCallRef { .. } | ReturnCallIndirect { .. }
                    );
                    let index = match op {
                        Call { function_index } | ReturnCall { function_index } => function_index,
                        CallRef { type_index } | ReturnCallRef { type_index } => {
                            let Value::Func(index) = stack.pop()? else {
                                return None;
                            };
                            if !code.subtype(code.funcs[index as usize], type_index) {
                                return None;
                            }
                            index
                        }
                        ReturnCallIndirect {
                            type_index,
                            table_index,
                        }
                        | CallIndirect {
                            type_index,
                            table_index,
                        } => {
                            let slot = stack.pop()?.index()?;
                            let Value::Func(i) =
                                self.state.tables[table_index as usize].get(slot)?
                            else {
                                return None;
                            };
                            if !code.subtype(code.funcs[*i as usize], type_index) {
                                return None;
                            }
                            *i
                        }
                        _ => return None,
                    };
                    let signature = code.signature(index);
                    let (extra, body) = code.bodies.get(index as usize)?;
                    let params = signature.params().len();
                    let start = stack.len().checked_sub(params)?;
                    self.fuel = self.fuel.checked_sub(extra.len() + params)?;
                    if tail {
                        live_slots -= locals.len();
                        locals.clear();
                        blocks.clear();
                    } else {
                        if callers.len() + depth >= MAX_DEPTH {
                            return None;
                        }
                        live_slots += start;
                        let arguments = stack.split_off(start);
                        callers.push((reader, locals, blocks, stack, signature.results().len()));
                        stack = arguments;
                        blocks = Vec::new();
                        locals = Vec::new();
                    }
                    live_slots += extra.len() + params;
                    if live_slots > MAX_SLOTS {
                        return None;
                    }
                    locals.extend(stack.drain(stack.len().checked_sub(params)?..));
                    stack.clear();
                    locals.extend(extra.iter().copied().map(Value::zero));
                    reader = BinaryReader::new(&self.program.bytes[body.clone()], body.start);
                    continue;
                }
                LocalGet { local_index } => Some(locals.get(local_index as usize)?.clone()),
                LocalTee { local_index } => {
                    *locals.get_mut(local_index as usize)? = stack.last()?.clone();
                    continue;
                }
                LocalSet { local_index } => {
                    *locals.get_mut(local_index as usize)? = stack.pop()?;
                    continue;
                }
                GlobalGet { global_index } => {
                    Some(self.state.globals.get(global_index as usize)?.clone())
                }
                GlobalSet { global_index } => {
                    *self.state.globals.get_mut(global_index as usize)? = stack.pop()?;
                    continue;
                }
                I32Const { value } => Some(Value::I32(value)),
                I64Const { value } => Some(Value::I64(value)),
                F32Const { value } => Some(Value::F32(f32::from_bits(value.bits()))),
                F64Const { value } => Some(Value::F64(f64::from_bits(value.bits()))),
                I32Add => Some(Value::I32(
                    stack.pop()?.i32()?.wrapping_add(stack.pop()?.i32()?),
                )),
                I32Sub | I32Mul | I32Eq | I32Ne => {
                    let b = stack.pop()?.i32()?;
                    let a = stack.pop()?.i32()?;
                    Some(Value::I32(match op {
                        I32Sub => a.wrapping_sub(b),
                        I32Mul => a.wrapping_mul(b),
                        I32Eq => i32::from(a == b),
                        _ => i32::from(a != b),
                    }))
                }
                I64Add | I64Sub | I64Mul | I64LeU | I64Eq => {
                    let (Value::I64(b), Value::I64(a)) = (stack.pop()?, stack.pop()?) else {
                        return None;
                    };
                    Some(match op {
                        I64Add => Value::I64(a.wrapping_add(b)),
                        I64Sub => Value::I64(a.wrapping_sub(b)),
                        I64Mul => Value::I64(a.wrapping_mul(b)),
                        I64Eq => Value::I32(i32::from(a == b)),
                        _ => Value::I32(i32::from(a as u64 <= b as u64)),
                    })
                }
                I64Eqz => {
                    let Value::I64(n) = stack.pop()? else {
                        return None;
                    };
                    Some(Value::I32(i32::from(n == 0)))
                }
                I32Eqz => Some(Value::I32((stack.pop()?.i32()? == 0) as i32)),
                I32x4ExtractLane { lane } => {
                    let Value::V128(bytes) = stack.pop()? else {
                        return None;
                    };
                    let start = lane as usize * 4;
                    Some(Value::I32(i32::from_le_bytes(
                        bytes[start..start + 4].try_into().ok()?,
                    )))
                }
                RefFunc { function_index } => Some(Value::Func(function_index)),
                RefNull { .. } => Some(Value::Null),
                RefI31 => Some(Value::I31((stack.pop()?.i32()? << 1) >> 1)),
                I31GetS | I31GetU => {
                    let Value::I31(v) = stack.pop()? else {
                        return None;
                    };
                    Some(Value::I32(if matches!(op, I31GetS) {
                        v
                    } else {
                        v & 0x7fff_ffff
                    }))
                }
                RefEq => {
                    let equal = match (&stack.pop()?, &stack.pop()?) {
                        (Value::Null, Value::Null) => true,
                        (Value::I31(a), Value::I31(b)) => a == b,
                        (Value::Heap(a), Value::Heap(b)) => JsObject::equals(a, b),
                        _ => false,
                    };
                    Some(Value::I32(equal as i32))
                }
                RefIsNull => Some(Value::I32(matches!(stack.pop()?, Value::Null) as i32)),
                RefAsNonNull => {
                    if matches!(stack.last()?, Value::Null) {
                        return None;
                    }
                    continue;
                }
                AnyConvertExtern | ExternConvertAny => continue,
                RefTestNonNull { hty } | RefTestNullable { hty } => Some(Value::I32(code.matches(
                    &stack.pop()?,
                    hty,
                    matches!(op, RefTestNullable { .. }),
                )
                    as i32)),
                RefCastNonNull { hty } | RefCastNullable { hty } => {
                    if !code.matches(stack.last()?, hty, matches!(op, RefCastNullable { .. })) {
                        return None;
                    }
                    continue;
                }
                StructNew {
                    struct_type_index: i,
                }
                | StructNewDefault {
                    struct_type_index: i,
                } => {
                    let fields = &code.types[i as usize].unwrap_struct().fields;
                    let values = if matches!(op, StructNew { .. }) {
                        stack.split_off(stack.len().checked_sub(fields.len())?)
                    } else {
                        fields
                            .iter()
                            .map(|f| Value::zero(f.element_type.unpack()))
                            .collect()
                    };
                    Some(self.create(i, false, values)?)
                }
                StructGet {
                    struct_type_index: i,
                    field_index: n,
                }
                | StructGetS {
                    struct_type_index: i,
                    field_index: n,
                }
                | StructGetU {
                    struct_type_index: i,
                    field_index: n,
                } => {
                    let target = stack.pop()?;
                    let obj = target.object()?.downcast_ref::<Aggregate>()?;
                    let ty = code.types[i as usize].unwrap_struct().fields[n as usize].element_type;
                    Some(
                        obj.fields
                            .borrow()
                            .get(n as usize)?
                            .packed(ty, matches!(op, StructGetS { .. }))?,
                    )
                }
                StructSet { field_index, .. } => {
                    let v = stack.pop()?;
                    let target = stack.pop()?;
                    *target
                        .object()?
                        .downcast_ref::<Aggregate>()?
                        .fields
                        .borrow_mut()
                        .get_mut(field_index as usize)? = v;
                    continue;
                }
                ArrayNew {
                    array_type_index: i,
                }
                | ArrayNewDefault {
                    array_type_index: i,
                } => {
                    let size = stack.pop()?.index()?;
                    if size >= self.allocation {
                        return None;
                    }
                    let value = if matches!(op, ArrayNew { .. }) {
                        stack.pop()?
                    } else {
                        Value::zero(array_type(i).unpack())
                    };
                    Some(self.create(i, true, vec![value; size])?)
                }
                ArrayNewFixed {
                    array_type_index,
                    array_size,
                } => {
                    let fields = stack.split_off(stack.len().checked_sub(array_size as usize)?);
                    Some(self.create(array_type_index, true, fields)?)
                }
                ArrayLen => {
                    let target = stack.pop()?;
                    Some(Value::I32(
                        target
                            .object()?
                            .downcast_ref::<Aggregate>()?
                            .fields
                            .borrow()
                            .len() as i32,
                    ))
                }
                ArrayGet {
                    array_type_index: i,
                }
                | ArrayGetU {
                    array_type_index: i,
                }
                | ArrayGetS {
                    array_type_index: i,
                } => {
                    let idx = stack.pop()?.index()?;
                    let target = stack.pop()?;
                    let obj = target.object()?.downcast_ref::<Aggregate>()?;
                    Some(
                        obj.fields
                            .borrow()
                            .get(idx)?
                            .packed(array_type(i), matches!(op, ArrayGetS { .. }))?,
                    )
                }
                ArraySet { .. } | ArrayFill { .. } => {
                    let count = if matches!(op, ArraySet { .. }) {
                        1
                    } else {
                        stack.pop()?.index()?
                    };
                    let value = stack.pop()?;
                    let start = stack.pop()?.index()?;
                    let target = stack.pop()?;
                    let obj = target.object()?.downcast_ref::<Aggregate>()?;
                    self.fuel = self.fuel.checked_sub(count)?;
                    obj.fields
                        .borrow_mut()
                        .get_mut(start..)?
                        .get_mut(..count)?
                        .fill(value);
                    continue;
                }
                ArrayCopy { .. } => {
                    let count = stack.pop()?.index()?;
                    self.fuel = self.fuel.checked_sub(count)?;
                    let src = stack.pop()?.index()?;
                    let source = stack.pop()?;
                    let dst = stack.pop()?.index()?;
                    let target = stack.pop()?;
                    // Snapshot before mutating to handle overlapping regions.
                    let values = source
                        .object()?
                        .downcast_ref::<Aggregate>()?
                        .fields
                        .borrow()
                        .get(src..)?
                        .get(..count)?
                        .to_vec();
                    write_slice(
                        &mut target
                            .object()?
                            .downcast_ref::<Aggregate>()?
                            .fields
                            .borrow_mut(),
                        dst,
                        &values,
                    )?;
                    continue;
                }
                ArrayNewData {
                    array_type_index: i,
                    array_data_index: s,
                }
                | ArrayInitData {
                    array_type_index: i,
                    array_data_index: s,
                }
                | ArrayNewElem {
                    array_type_index: i,
                    array_elem_index: s,
                }
                | ArrayInitElem {
                    array_type_index: i,
                    array_elem_index: s,
                } => {
                    let count = stack.pop()?.index()?;
                    self.fuel = self.fuel.checked_sub(count)?;
                    let offset = stack.pop()?.index()?;
                    let values = if matches!(op, ArrayInitData { .. } | ArrayNewData { .. }) {
                        read_data(
                            self.state.data.get(s as usize)?,
                            offset,
                            count,
                            array_type(i),
                        )?
                    } else {
                        self.state
                            .elements
                            .get(s as usize)?
                            .get(offset..)?
                            .get(..count)?
                            .to_vec()
                    };
                    if matches!(op, ArrayInitData { .. } | ArrayInitElem { .. }) {
                        let dst = stack.pop()?.index()?;
                        let target = stack.pop()?;
                        write_slice(
                            &mut target
                                .object()?
                                .downcast_ref::<Aggregate>()?
                                .fields
                                .borrow_mut(),
                            dst,
                            &values,
                        )?;
                        continue;
                    }
                    Some(self.create(i, true, values)?)
                }
                DataDrop { data_index } => {
                    self.state.data.get_mut(data_index as usize)?.clear();
                    continue;
                }
                ElemDrop { elem_index } => {
                    self.state.elements.get_mut(elem_index as usize)?.clear();
                    continue;
                }
                TableGet { table } => Some(
                    self.state
                        .tables
                        .get(table as usize)?
                        .get(stack.pop()?.index()?)?
                        .clone(),
                ),
                TableSize { table } => Some(Value::I32(
                    self.state.tables.get(table as usize)?.len() as i32,
                )),
                TableSet { table } | TableFill { table } => {
                    let count = if matches!(op, TableSet { .. }) {
                        1
                    } else {
                        stack.pop()?.index()?
                    };
                    self.fuel = self.fuel.checked_sub(count)?;
                    let value = stack.pop()?;
                    let start = stack.pop()?.index()?;
                    self.state
                        .tables
                        .get_mut(table as usize)?
                        .get_mut(start..)?
                        .get_mut(..count)?
                        .fill(value);
                    continue;
                }
                TableCopy {
                    dst_table: table,
                    src_table: s,
                }
                | TableInit {
                    table,
                    elem_index: s,
                } => {
                    let count = stack.pop()?.index()?;
                    self.fuel = self.fuel.checked_sub(count)?;
                    let src = stack.pop()?.index()?;
                    let dst = stack.pop()?.index()?;
                    let list = if matches!(op, TableCopy { .. }) {
                        &self.state.tables
                    } else {
                        &self.state.elements
                    };
                    let values = list.get(s as usize)?.get(src..)?.get(..count)?.to_vec();
                    write_slice(self.state.tables.get_mut(table as usize)?, dst, &values)?;
                    continue;
                }
                TableGrow { table } => {
                    let count = stack.pop()?.index()?;
                    let init = stack.pop()?;
                    let slots = self.state.tables.get_mut(table as usize)?;
                    let size = slots.len();
                    if count > code.tables[table as usize].1 - size {
                        Some(Value::I32(-1))
                    } else {
                        slots.resize(size + count, init);
                        Some(Value::I32(size as i32))
                    }
                }
                _ => return None,
            };
            stack.extend(value);
            if let Some(level) = branch {
                let count = level as usize + 1;
                if count > blocks.len() {
                    // The implicit function label returns to the caller.
                    returning = true;
                    continue;
                }
                let label = blocks.len() - count;
                let Label { base, arity, .. } = blocks[label];
                let values = stack.split_off(stack.len().checked_sub(arity)?);
                stack.truncate(base);
                stack.extend(values);
                blocks.truncate(label);
                let mut skip = count;
                while skip != 0 {
                    self.fuel = self.fuel.checked_sub(1)?;
                    match reader.read_operator().ok()? {
                        Block { .. } | If { .. } | TryTable { .. } => skip += 1,
                        End => skip -= 1,
                        _ => {}
                    }
                }
            }
        }
        Some(stack)
    }
}

fn type_name(ty: ValType) -> JsString {
    match ty {
        ValType::Ref(r) => match r.heap_type() {
            HeapType::Abstract { ty, .. } => JsString::from(format!("{ty:?}ref").to_lowercase()),
            HeapType::Concrete(_) => JsString::from(r.to_string()),
        },
        _ => JsString::from(ty.to_string()),
    }
}

// Canonical type IDs are local to a validator. Validate both type
// sections in the same arena before following declared supertypes.
fn compatible_import(
    target: &GcInstance,
    name: &str,
    module: &GcModule,
    expected: u32,
) -> Option<bool> {
    let idx = target.export(name)?;
    let owner = target.module.downcast_ref::<GcModule>()?;
    let mut validator = Validator::new();
    let types = validator.validate_all(&owner.bytes).ok()?;
    let mut id = types
        .as_ref()
        .core_type_at_in_module(owner.code.funcs[idx as usize]);
    validator.reset();
    let incoming = validator.validate_all(&module.bytes).ok()?;
    let wanted = incoming.as_ref().core_type_at_in_module(expected);
    loop {
        if id == wanted {
            return Some(true);
        }
        let Some(parent) = types.as_ref().supertype_of(id) else {
            return Some(false);
        };
        id = parent;
    }
}

// Compare canonicalized store types, not their JS spelling or module-local
// type indices. Tables and mutable globals are invariant. An immutable
// global may provide a more specific (including non-null) reference.
fn compatible_reference(
    target: &GcInstance,
    name: &str,
    module: &GcModule,
    slot: usize,
) -> Option<bool> {
    let owner = target.module.downcast_ref::<GcModule>()?;
    let (_, kind, idx) = owner.code.exports.iter().find(|(n, _, _)| n == name)?;
    let mut validator = Validator::new();
    let supplied = validator.validate_all(&owner.bytes).ok()?;
    validator.reset();
    let required = validator.validate_all(&module.bytes).ok()?;
    let prior = &module.code.imports[..slot];
    let (a, b) = match (kind, module.code.imports[slot].2) {
        (ExternalKind::Table, TypeRef::Table(_)) => {
            let index = prior
                .iter()
                .filter(|i| matches!(i.2, TypeRef::Table(_)))
                .count();
            let actual = supplied.as_ref().table_at(*idx);
            let wanted = required.as_ref().table_at(index as u32);
            // Size and maximum are checked against the live table in JS.
            return Some(actual.element_type == wanted.element_type);
        }
        (ExternalKind::Global, TypeRef::Global(_)) => {
            let index = prior
                .iter()
                .filter(|i| matches!(i.2, TypeRef::Global(_)))
                .count();
            let actual = supplied.as_ref().global_at(*idx);
            let wanted = required.as_ref().global_at(index as u32);
            if actual.mutable || wanted.mutable {
                return Some(actual == wanted);
            }
            let (ValType::Ref(a), ValType::Ref(b)) = (actual.content_type, wanted.content_type)
            else {
                return Some(false);
            };
            (a, b)
        }
        _ => return Some(false),
    };
    if a.is_nullable() && !b.is_nullable() {
        return Some(false);
    }
    if a.heap_type() == b.heap_type() {
        return Some(true);
    }
    use AbstractHeapType as H;
    use wasmparser::CompositeInnerType as C;
    Some(match (a.heap_type(), b.heap_type()) {
        (HeapType::Concrete(x), HeapType::Concrete(y)) => {
            let mut actual = x.as_core_type_id()?;
            let wanted = y.as_core_type_id()?;
            loop {
                if actual == wanted {
                    break true;
                }
                let Some(parent) = supplied.as_ref().supertype_of(actual) else {
                    break false;
                };
                actual = parent;
            }
        }
        (HeapType::Concrete(x), HeapType::Abstract { shared: false, ty }) => {
            matches!(
                (
                    &supplied.as_ref()[x.as_core_type_id()?].composite_type.inner,
                    ty
                ),
                (C::Func(_), H::Func)
                    | (C::Array(_), H::Array | H::Any | H::Eq)
                    | (C::Struct(_), H::Struct | H::Any | H::Eq)
            )
        }
        (HeapType::Abstract { shared: false, ty }, HeapType::Concrete(y)) => {
            matches!(
                (
                    ty,
                    &required.as_ref()[y.as_core_type_id()?].composite_type.inner
                ),
                (H::NoFunc, C::Func(_)) | (H::None, C::Array(_) | C::Struct(_))
            )
        }
        (
            HeapType::Abstract {
                shared: false,
                ty: x,
            },
            HeapType::Abstract {
                shared: false,
                ty: y,
            },
        ) => {
            matches!(
                (x, y),
                (H::NoFunc, H::Func)
                    | (H::NoExtern, H::Extern)
                    | (H::NoExn, H::Exn)
                    | (H::None, H::I31 | H::Array | H::Struct | H::Eq | H::Any)
                    | (H::I31 | H::Array | H::Struct, H::Eq | H::Any)
                    | (H::Eq, H::Any)
            )
        }
        _ => false,
    })
}

impl GcModule {
    pub(super) fn dispatch(
        &self,
        module: &JsObject,
        op: &str,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        match op {
            "imports" => {
                let mut list = Vec::<JsValue>::new();
                for (slot, (source, name, ty)) in self.code.imports.iter().enumerate() {
                    let (kind, description) = match ty {
                        TypeRef::Global(g) => ("global", type_name(g.content_type).into()),
                        TypeRef::Table(t) => {
                            ("table", type_name(ValType::Ref(t.element_type)).into())
                        }
                        _ => ("function", JsValue::undefined()),
                    };
                    let mut row = vec![
                        JsString::from(name.as_str()).into(),
                        JsString::from(kind).into(),
                        JsValue::undefined(),
                        JsString::from(source.as_str()).into(),
                        description,
                        false.into(),
                    ];
                    row.resize(9, JsValue::undefined());
                    row.push((slot as u32).into());
                    let store_ref = match ty {
                        TypeRef::Table(t) => {
                            row[6] = (t.initial as u32).into();
                            if let Some(max) = t.maximum {
                                row[7] = (max as f64).into();
                            }
                            row[8] = false.into();
                            true
                        }
                        TypeRef::Global(g) => {
                            row[5] = g.mutable.into();
                            g.content_type.is_reference_type()
                        }
                        _ => false,
                    };
                    row.push(store_ref.into());
                    list.push(JsArray::from_iter(row, ctx).into());
                }
                Ok(JsArray::from_iter(list, ctx).into())
            }
            "exports" => {
                let mut list = Vec::<JsValue>::new();
                for (slot, (name, kind, index)) in self.code.exports.iter().enumerate() {
                    let mut row = vec![JsValue::undefined(); 12];
                    row[0] = JsString::from(name.as_str()).into();
                    row[1] = JsString::from(match kind {
                        ExternalKind::Func => {
                            row[2] = (self.code.signature(*index).params().len() as u32).into();
                            "function"
                        }
                        ExternalKind::Global => {
                            let g = self.code.global_types[*index as usize];
                            row[4] = type_name(g.content_type).into();
                            row[5] = g.mutable.into();
                            "global"
                        }
                        ExternalKind::Table => {
                            let t = self.code.table_types[*index as usize];
                            row[4] = type_name(ValType::Ref(t.element_type)).into();
                            row[6] = (t.initial as u32).into();
                            if let Some(max) = t.maximum {
                                row[7] = (max as f64).into();
                            }
                            row[8] = false.into();
                            "table"
                        }
                        _ => return Err(illegal_invocation()),
                    })
                    .into();
                    row[9] = (*index).into();
                    row[10] = (slot as u32).into();
                    row[11] = true.into();
                    list.push(JsArray::from_iter(row, ctx).into());
                }
                Ok(JsArray::from_iter(list, ctx).into())
            }
            "sections" => {
                use super::IntoJs;
                let key = arg(args, 2).as_string().ok_or_else(illegal_invocation)?;
                let mut sections = Vec::new();
                for part in Parser::new(0).parse_all(&self.bytes) {
                    if let Ok(Payload::CustomSection(s)) = part
                        && key == JsString::from(s.name())
                    {
                        sections.push(super::ArrayBufferData(s.data().to_vec()).into_js(ctx)?);
                    }
                }
                Ok(JsArray::from_iter(sections, ctx).into())
            }
            "instantiate" => {
                let mut state = State::default();
                let bindings = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
                for (slot, (_, _, ty)) in self.code.imports.iter().enumerate() {
                    let binding = bindings
                        .get(slot as u32, ctx)?
                        .as_object()
                        .ok_or_else(illegal_invocation)?;
                    if matches!(ty, TypeRef::Table(_))
                        || matches!(ty,TypeRef::Global(g) if g.content_type.is_reference_type())
                    {
                        if let Some(owner) =
                            binding.get(JsString::from("instance"), ctx)?.as_object()
                        {
                            let name = binding
                                .get(JsString::from("name"), ctx)?
                                .as_string()
                                .ok_or_else(illegal_invocation)?;
                            let valid = owner.downcast_ref::<GcInstance>().and_then(|target| {
                                compatible_reference(
                                    &target,
                                    &name.to_std_string_lossy(),
                                    self,
                                    slot,
                                )
                            });
                            if valid != Some(true) {
                                return Err(type_error(
                                    "Incompatible WebAssembly reference import",
                                ));
                            }
                        }
                        continue;
                    }
                    match ty {
                        TypeRef::Global(g) => {
                            let v = binding.get(JsString::from("value"), ctx)?;
                            state.globals.push(match g.content_type {
                                ValType::I32 => Value::I32(v.to_i32(ctx)?),
                                ValType::I64 => Value::I64(v.to_big_int64(ctx)?),
                                ValType::F32 => Value::F32(v.to_number(ctx)? as f32),
                                ValType::F64 => Value::F64(v.to_number(ctx)?),
                                _ => return Err(illegal_invocation()),
                            });
                        }
                        TypeRef::Func(index) if !binding.is_callable() => {
                            let name = binding
                                .get(JsString::from("name"), ctx)?
                                .as_string()
                                .ok_or_else(illegal_invocation)?;
                            let owner = binding
                                .get(JsString::from("instance"), ctx)?
                                .as_object()
                                .ok_or_else(illegal_invocation)?;
                            let compatible =
                                owner.downcast_ref::<GcInstance>().and_then(|target| {
                                    compatible_import(
                                        &target,
                                        &name.to_std_string_lossy(),
                                        self,
                                        *index,
                                    )
                                });
                            if compatible != Some(true) {
                                return Err(type_error(
                                    "Incompatible WebAssembly function signature",
                                ));
                            }
                        }
                        _ => {}
                    }
                }
                let mut machine = Machine {
                    module,
                    program: self,
                    state: &mut state,
                    fuel: super::FUEL as usize,
                    allocation: MAX_SLOTS,
                };
                machine.init().ok_or_else(|| {
                    boa_engine::JsNativeError::range()
                        .with_message("WebAssembly initialization trap")
                })?;
                Ok(JsObject::from_proto_and_data(
                    None,
                    GcInstance {
                        module: module.clone(),
                        state: GcRefCell::new(state),
                        lookup: arg(args, 5).as_callable().ok_or_else(illegal_invocation)?,
                        exception: arg(args, 6).as_callable().ok_or_else(illegal_invocation)?,
                    },
                )
                .into())
            }
            _ => Err(illegal_invocation()),
        }
    }
}

fn input(
    v: &JsValue,
    ty: ValType,
    instance: &GcInstance,
    code: &Code,
    ctx: &mut Context,
) -> JsResult<Value> {
    Ok(match ty {
        ValType::I32 => Value::I32(v.to_i32(ctx)?),
        ValType::I64 => Value::I64(v.to_big_int64(ctx)?),
        ValType::F32 => Value::F32(v.to_number(ctx)? as f32),
        ValType::F64 => Value::F64(v.to_number(ctx)?),
        ValType::V128 => return Err(type_error("Unsupported WebAssembly argument")),
        ValType::Ref(r) => {
            let value = if v.is_null() {
                Value::Null
            } else if let Some(number) = v.as_number()
                && number.fract() == 0.0
                && (-1073741824.0..1073741824.0).contains(&number)
                && !(number == 0.0 && number.is_sign_negative())
            {
                Value::I31(number as i32)
            } else if let Some(obj) = v.as_object()
                && obj
                    .downcast_ref::<Aggregate>()
                    .is_some_and(|a| JsObject::equals(&a.module, &instance.module))
            {
                Value::Heap(obj)
            } else if v.is_callable()
                && matches!(
                    r.heap_type(),
                    HeapType::Concrete(_)
                        | HeapType::Abstract {
                            ty: AbstractHeapType::Func,
                            ..
                        }
                )
                && let Some(info) = instance
                    .lookup
                    .call(&JsValue::undefined(), std::slice::from_ref(v), ctx)?
                    .as_object()
                && let Some(owner) = info.get(JsString::from("instance"), ctx)?.as_object()
                && owner
                    .downcast_ref::<GcInstance>()
                    .is_some_and(|other| std::ptr::eq(&*other, instance))
                && let Some(name) = info.get(JsString::from("name"), ctx)?.as_string()
                && let Some(index) = instance.export(&name.to_std_string_lossy())
            {
                Value::Func(index)
            } else {
                Value::Host(v.clone())
            };
            if !code.matches(&value, r.heap_type(), r.is_nullable()) {
                return Err(type_error("WebAssembly reference type mismatch"));
            }
            value
        }
    })
}

fn output(value: &Value, ctx: &mut Context) -> JsResult<JsValue> {
    Ok(match value {
        Value::I32(n) | Value::I31(n) => (*n).into(),
        Value::I64(n) => boa_engine::JsBigInt::from(*n).into(),
        Value::F32(n) => (*n as f64).into(),
        Value::F64(n) => (*n).into(),
        Value::Host(v) => v.clone(),
        Value::Null => JsValue::null(),
        Value::Heap(obj) => {
            obj.set_integrity_level(boa_engine::object::IntegrityLevel::Frozen, ctx)?;
            obj.clone().into()
        }
        _ => return Err(type_error("Unsupported WebAssembly result")),
    })
}

impl GcInstance {
    pub(super) fn access(
        &self,
        op: &str,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        let module = self
            .module
            .downcast_ref::<GcModule>()
            .ok_or_else(illegal_invocation)?;
        let code = &module.code;
        let name = arg(args, 2).as_string().ok_or_else(illegal_invocation)?;
        let (_, kind, idx) = code
            .exports
            .iter()
            .find(|(n, _, _)| name == JsString::from(n.as_str()))
            .ok_or_else(illegal_invocation)?;
        let idx = *idx as usize;
        if *kind == ExternalKind::Global && op == "global" {
            let ty = code.global_types[idx];
            if let Some(v) = args.get(3) {
                if !ty.mutable {
                    return Err(type_error("Immutable WebAssembly.Global"));
                }
                let new = input(v, ty.content_type, self, code, ctx)?;
                self.state.borrow_mut().globals[idx] = new;
                return Ok(JsValue::undefined());
            }
            let value = self.state.borrow().globals[idx].clone();
            return output(&value, ctx);
        }
        if *kind != ExternalKind::Table {
            return Err(illegal_invocation());
        }
        let len = self.state.borrow().tables[idx].len();
        if op == "tableSize" {
            return Ok((len as u32).into());
        }
        let i = arg(args, 3).to_index(ctx)? as usize;
        if op != "tableGrow" && i >= len {
            return Err(boa_engine::JsNativeError::range()
                .with_message("Table index out of bounds")
                .into());
        }
        if op == "tableGet" {
            let value = self.state.borrow().tables[idx][i].clone();
            return output(&value, ctx);
        }
        let ty = code.table_types[idx].element_type;
        let new = input(arg(args, 4), ValType::Ref(ty), self, code, ctx)?;
        let mut state = self.state.borrow_mut();
        let table = &mut state.tables[idx];
        match op {
            "tableGrow" => {
                if i > code.tables[idx].1 - table.len() {
                    return Err(boa_engine::JsNativeError::range()
                        .with_message("Table growth failed")
                        .into());
                }
                let old = table.len();
                table.resize(old + i, new);
                Ok((old as u32).into())
            }
            "tableSet" => {
                table[i] = new;
                Ok(JsValue::undefined())
            }
            _ => Err(illegal_invocation()),
        }
    }
}

impl GcInstance {
    pub(super) fn invoke(
        &self,
        name: &str,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        let module = self
            .module
            .downcast_ref::<GcModule>()
            .ok_or_else(illegal_invocation)?;
        let code = &module.code;
        let (_, _, index) = code
            .exports
            .iter()
            .find(|(n, kind, _)| n == name && *kind == ExternalKind::Func)
            .ok_or_else(illegal_invocation)?;
        // All JS conversions precede the mutable borrow: a valueOf hook
        // can synchronously call another export on this same instance.
        let params = code
            .signature(*index)
            .params()
            .iter()
            .enumerate()
            .map(|(i, ty)| input(arg(args, i + 2), *ty, self, code, ctx))
            .collect::<JsResult<Vec<_>>>()?;
        let results = Machine {
            module: &self.module,
            program: &module,
            state: &mut self.state.borrow_mut(),
            fuel: super::FUEL as usize,
            allocation: MAX_SLOTS,
        }
        .call(*index, params, 0);
        let Some(results) = results else {
            // Convert only after unwinding and releasing the instance state.
            let thrown = self.state.borrow_mut().thrown.take();
            if let Some((index, payload)) = thrown {
                let ty = code.tags[index as usize];
                let signature = code.types[ty as usize]
                    .unwrap_func()
                    .params()
                    .iter()
                    .map(|p| JsValue::from(type_name(*p)))
                    .collect::<Vec<_>>();
                let payload = payload
                    .iter()
                    .map(|v| output(v, ctx))
                    .collect::<JsResult<Vec<_>>>()?;
                let args = [
                    index.into(),
                    JsArray::from_iter(signature, ctx).into(),
                    JsArray::from_iter(payload, ctx).into(),
                ];
                let exception = self.exception.call(&JsValue::undefined(), &args, ctx)?;
                return Err(boa_engine::JsError::from_opaque(exception));
            }
            return runtime_error(arg(args, 1), "WebAssembly execution trapped", ctx);
        };
        let mut values = Vec::<JsValue>::new();
        for value in &results {
            values.push(output(value, ctx)?);
        }
        Ok(match values.len() {
            0 => JsValue::undefined(),
            1 => values.remove(0),
            _ => JsArray::from_iter(values, ctx).into(),
        })
    }
}

impl GcInstance {
    fn export(&self, name: &str) -> Option<u32> {
        self.module
            .downcast_ref::<GcModule>()?
            .code
            .exports
            .iter()
            .find(|(n, kind, _)| n == name && *kind == ExternalKind::Func)
            .map(|(_, _, idx)| *idx)
    }

    // Only signatures without store-specific references can be linked into
    // Wasmi. Keep floating point payloads intact across this call boundary.
    pub(super) fn compatible(&self, name: &str, expected: &wasmi::FuncType) -> bool {
        let Some(index) = self.export(name) else {
            return false;
        };
        let module = self.module.downcast_ref::<GcModule>().unwrap();
        // The numeric Wasmi adapter has no JS exception channel.
        if !module.code.tags.is_empty() {
            return false;
        }
        let sig = module.code.signature(index);
        let matches = |a: &[ValType], b: &[wasmi::ValType]| {
            a.len() == b.len()
                && a.iter().zip(b).all(|pair| {
                    matches!(
                        pair,
                        (ValType::I32, wasmi::ValType::I32)
                            | (ValType::I64, wasmi::ValType::I64)
                            | (ValType::F32, wasmi::ValType::F32)
                            | (ValType::F64, wasmi::ValType::F64)
                    )
                })
        };
        matches(sig.params(), expected.params()) && matches(sig.results(), expected.results())
    }

    pub(super) fn call_numeric(&self, name: &str, args: &[wasmi::Val]) -> Option<Vec<wasmi::Val>> {
        use wasmi::Val;
        let index = self.export(name)?;
        let module = self.module.downcast_ref::<GcModule>()?;
        let input = args
            .iter()
            .map(|v| {
                Some(match v {
                    Val::I32(n) => Value::I32(*n),
                    Val::I64(n) => Value::I64(*n),
                    Val::F32(n) => Value::F32((*n).into()),
                    Val::F64(n) => Value::F64((*n).into()),
                    _ => return None,
                })
            })
            .collect::<Option<_>>()?;
        Machine {
            module: &self.module,
            program: &module,
            state: &mut self.state.borrow_mut(),
            fuel: super::FUEL as usize,
            allocation: MAX_SLOTS,
        }
        .call(index, input, 0)?
        .iter()
        .map(|v| {
            Some(match v {
                Value::I32(n) => Val::I32(*n),
                Value::I64(n) => Val::I64(*n),
                Value::F32(n) => Val::F32((*n).into()),
                Value::F64(n) => Val::F64((*n).into()),
                _ => return None,
            })
        })
        .collect()
    }
}
