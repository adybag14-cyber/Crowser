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
