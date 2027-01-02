//! Small SysV x86-64 emitter. r12 = Run, r13 = register base, r14d =
//! remaining interpreter fuel, r15 = current declarative environment,
//! ebx = stack room for a two-argument leaf. Transfers refresh all bases.
//! Each side exit names the first uncharged instruction.
mod hot;
mod inline;
mod iteration;
mod transfer;
use super::{
    Program,
    helpers::{self, Helper},
    memory::Mapping,
};
use crate::vm::{CodeBlock, Opcode as O, opcode::InstructionIterator};

const INT: u64 = 0x7ff9_0000_0000_0000;
const BOOL: u64 = 0x7ffa_0000_0000_0000;
const NULL: u64 = 0x7ffb_0000_0000_0000;
const DEC: &[u8] = &[0x41, 0xff, 0xce]; // dec r14d
const EQ: u8 = 0x84;
const NE: u8 = 0x85;

#[derive(Default)]
struct Asm {
    buf: Vec<u8>,
    branches: Vec<(usize, usize)>,
    exits: Vec<(usize, usize)>,
    pc: usize,
    calls: usize,
    sites: Box<[super::direct::CallSite]>,
    grouped_until: usize,
    // In emission order, (operand start, condition). 0xff marks fixed-width table displacements.
    relative: Vec<(usize, u8)>,
    key_count: usize,
    iterator_count: usize,
    enumerations: Box<[std::cell::RefCell<super::Enumeration>]>,
    locator: Option<u8>,
    globals: Box<[std::cell::Cell<u64>]>,
    missing: Box<[super::Missing]>,
    keys: Box<[std::cell::RefCell<super::KeyCache>]>,
    unwinds: Vec<usize>,
    literals: Box<[crate::JsValue]>,
    types: Option<Box<[crate::JsValue; 8]>>,
    cold: Vec<(Vec<usize>, usize, usize, Helper, u64)>,
}

impl Asm {
    fn bytes(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }
    fn imm(&mut self, x: u32) {
        self.bytes(&x.to_le_bytes());
    }
    fn wide(&mut self, x: u64) {
        self.bytes(&x.to_le_bytes());
    }
    // [r13 + offset] has a signed byte encoding for the first 16
    // VM registers. The preceding ModRM byte always addresses r13.
    fn reg_disp(&mut self, reg: u8, extra: u8) {
        let offset = u32::from(reg) * 8 + u32::from(extra);
        if offset <= 127 {
            let mode = self.buf.last_mut().expect("ModRM");
            assert_eq!(*mode & 0xc7, 0x85);
            *mode -= 0x40;
            self.buf.push(offset as u8);
        } else {
            self.imm(offset);
        }
    }

    fn rel(&mut self, cc: u8) -> usize {
        if cc == 0 {
            self.bytes(&[0xe9]);
        } else {
            self.bytes(&[0x0f, cc]);
        }
        let pos = self.buf.len();
        self.relative.push((pos, cc));
        self.imm(0);
        pos
    }
    // Relax short branches once, before publishing executable memory.
    // Shortening any intervening instruction can only reduce distances.
    // Rebase every branch, jump-table displacement and bytecode entry,
    // including entries from which the VM resumes after an exception.
    fn compact_branches(&mut self, entries: &mut [u32]) -> Option<()> {
        let mut changes = Vec::new();
        let mut removed = 0usize;
        let displacement =
            |bytes: &[u8], at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        for &(at, cc) in &self.relative {
            if cc != 0xff && i8::try_from(displacement(&self.buf, at)).is_ok() {
                removed += match cc {
                    0 => 3,
                    0x80..=0x8f => 4,
                    _ => return None,
                };
                changes.push((at + 4, removed));
            }
        }
        if changes.is_empty() {
            return Some(());
        }
        let map = |offset: usize| {
            let n = changes.partition_point(|&(end, _)| end <= offset);
            if n == 0 {
                offset
            } else {
                offset - changes[n - 1].1
            }
        };
        let (mut read, mut write) = (0, 0);
        for &(at, cc) in &self.relative {
            let end = at + 4;
            let distance = displacement(&self.buf, at);
            let target = end.checked_add_signed(distance as isize)?;
            if target > self.buf.len() {
                return None;
            }
            let next = map(end);
            let delta = map(target) as isize - next as isize;
            if cc != 0xff && i8::try_from(distance).is_ok() {
                let opcode = at - if cc == 0 { 1 } else { 2 };
                self.buf.copy_within(read..opcode, write);
                self.buf[next - 2] = if cc == 0 { 0xeb } else { cc - 0x10 };
                self.buf[next - 1] = i8::try_from(delta).ok()? as u8;
            } else {
                self.buf.copy_within(read..at, write);
                self.buf[next - 4..next].copy_from_slice(&i32::try_from(delta).ok()?.to_le_bytes());
            }
            read = end;
            write = next;
        }
        self.buf.copy_within(read.., write);
        self.buf.truncate(self.buf.len() - removed);
        for entry in entries {
            *entry = (*entry & super::EXIT) | map((*entry & !super::EXIT) as usize) as u32;
        }
        Some(())
    }

    fn patch(&mut self, pos: usize, to: usize) {
        let off = to as i32 - (pos as i32 + 4);
        self.buf[pos..pos + 4].copy_from_slice(&off.to_le_bytes());
    }
    fn bind(&mut self, pos: usize) {
        self.patch(pos, self.buf.len());
    }
    fn exit(&mut self, cc: u8) {
        let pos = self.rel(cc);
        self.exits.push((pos, self.pc));
    }
    fn branch(&mut self, cc: u8, target: usize) {
        let pos = self.rel(cc);
        self.branches.push((pos, target));
    }
    fn helper(&mut self, f: Helper, args: u64, branch: Option<usize>) {
        self.bytes(&[0x4c, 0x89, 0xe7, 0x48, 0xbe]); // mov rdi,r12; movabs rsi,args
        self.wide(args);
        self.bytes(&[0xba]);
        self.imm(self.pc as u32);
        self.call(f as usize);
        self.bytes(&[0x48, 0x85, 0xc0]); // test rax,rax
        self.exit(EQ);
        if let Some(target) = branch {
            self.bytes(DEC);
            self.bytes(&[0x83, 0xf8, 2]); // 2 = taken, 1 = fallthrough
            self.branch(EQ, target);
        } else {
            self.bytes(&[0x49, 0x89, 0xc5]); // mov r13,rax
            self.bytes(DEC);
        }
    }
    // Guard misses can still be side-effect-free (mixed numeric tags,
    // strings, or a destination owning a handle). Try the corresponding
    // specialized helper before handing a coercion to full dispatch.
    fn slow(&mut self, guards: usize, f: Helper, packed: u64) {
        let guards = self.exits.drain(guards..).map(|(pos, _)| pos).collect();
        self.cold.push((guards, self.pc, self.buf.len(), f, packed));
    }
    fn call_stubs(&mut self) {
        for (guards, pc, continuation, f, packed) in std::mem::take(&mut self.cold) {
            self.pc = pc;
            for from in guards {
                self.bind(from);
            }
            self.helper(f, packed, None);
            let back = self.rel(0);
            self.patch(back, continuation);
        }
    }
    fn call(&mut self, addr: usize) {
        self.bytes(&[0x48, 0xb8]);
        self.wide(addr as u64);
        self.bytes(&[0xff, 0xd0]); // call rax
    }
    fn tag(&mut self, reg: u8) {
        self.bytes(&[0x41, 0x0f, 0xb7, 0x95]);
        self.reg_disp(reg, 6); // movzx edx,word [r13+...]
    }
    fn int(&mut self, reg: u8) {
        self.bytes(&[0x66, 0x41, 0x81, 0xbd]);
        self.reg_disp(reg, 6);
        self.bytes(&[0xf9, 0x7f]); // cmp word [r13+...],0x7ff9
        self.exit(NE);
    }
    fn lhs(&mut self, r: u8) {
        self.bytes(&[0x41, 0x8b, 0x85]);
        self.reg_disp(r, 0); // eax
    }
    fn rhs(&mut self, r: u8) {
        self.bytes(&[0x41, 0x8b, 0x8d]);
        self.reg_disp(r, 0); // ecx
    }
    fn box_int(&mut self, tag: u64) {
        self.bytes(&[0x48, 0xba]);
        self.wide(tag);
        self.bytes(&[0x48, 0x09, 0xd0]); // or rax,rdx
    }
    fn store(&mut self, dst: u8, known_number: bool) {
        if !known_number {
            // A scalar often reuses a register holding a temporary array
            // or receiver. As in emit_copy, a GC handle only needs a counted
            // release. Leave strings, symbols and bigints to typed Drop.
            self.tag(dst);
            self.bytes(&[0x81, 0xea, 0xfc, 0x7f, 0, 0, 0x83, 0xfa, 3]);
            let scalar = self.rel(0x87); // ja
            self.bytes(&[0x85, 0xd2]);
            self.exit(NE);
            self.bytes(&[0x49, 0x8b, 0x8d]);
            self.reg_disp(dst, 0);
            self.release_object();
            self.bind(scalar);
        }
        self.bytes(&[0x49, 0x89, 0x85]);
        self.reg_disp(dst, 0);
        self.bytes(DEC);
    }
    fn constant(&mut self, dst: u8, bits: u64) {
        self.bytes(&[0x48, 0xb8]);
        self.wide(bits);
        let guards = self.exits.len();
        self.store(dst, false);
        // Constants can reuse registers holding strings, symbols or
        // bigints. The common scalar path skips the typed assignment.
        let done = self.rel(0);
        for (from, _) in self.exits.split_off(guards) {
            self.bind(from);
        }
        self.bytes(&[
            0x48, 0x83, 0xec, 16, 0x48, 0x89, 0x04, 0x24, 0x48, 0x89, 0xe6,
        ]);
        self.reg_addr(dst, true);
        self.copy();
        self.bytes(&[0x48, 0x83, 0xc4, 16]);
        self.bytes(DEC);
        self.bind(done);
    }

    // Convert the numeric union to xmm0 or xmm1. Negative doubles have
    // high words above 0x7fff and must not be mistaken for pointer tags.
    fn double(&mut self, r: u8, second: bool) {
        self.tag(r);
        self.bytes(&[0x81, 0xea, 0xf9, 0x7f, 0, 0]); // sub edx,0x7ff9
        let integer = self.rel(EQ);
        self.bytes(&[0x83, 0xfa, 6]);
        self.exit(0x86);
        let mode = if second { 0x8d } else { 0x85 };
        self.bytes(&[0xf2, 0x41, 0x0f, 0x10, mode]);
        self.reg_disp(r, 0);
        let end = self.rel(0);
        self.bind(integer);
        self.bytes(&[0xf2, 0x41, 0x0f, 0x2a, mode]);
        self.reg_disp(r, 0);
        self.bind(end);
    }
    fn arithmetic(&mut self, op: O, d: u8, a: u8, b: u8) {
        if matches!(op, O::Add | O::Sub | O::Mul | O::Div) {
            // Keep integer arithmetic boxed until an overflow. Double
            // multiply handles the sign of zero, including 0 * -1.
            let mut floats = Vec::new();
            let mut done = None;
            if op != O::Div {
                for r in [a, b] {
                    self.tag(r);
                    self.bytes(&[0x81, 0xfa, 0xf9, 0x7f, 0, 0]);
                    floats.push(self.rel(NE));
                }
                self.lhs(a);
                self.rhs(b);
                match op {
                    O::Add => self.bytes(&[0x01, 0xc8]),
                    O::Sub => self.bytes(&[0x29, 0xc8]),
                    _ => self.bytes(&[0x0f, 0xaf, 0xc1]),
                }
                floats.push(self.rel(0x80)); // jo
                if op == O::Mul {
                    self.bytes(&[0x85, 0xc0]);
                    floats.push(self.rel(EQ));
                }
                self.box_int(INT);
                done = Some(self.rel(0));
            }
            for label in floats {
                self.bind(label);
            }
            self.double(a, false);
            self.double(b, true);
            let sse = match op {
                O::Add => 0x58,
                O::Sub => 0x5c,
                O::Mul => 0x59,
                _ => 0x5e,
            };
            self.bytes(&[0xf2, 0x0f, sse, 0xc1, 0x66, 0x0f, 0x2e, 0xc0]); // opSD; ucomisd xmm0,xmm0
            self.exit(0x8a); // jp: canonicalize NaN through Boa
            self.bytes(&[0x66, 0x48, 0x0f, 0x7e, 0xc0]); // movq rax,xmm0
            if let Some(label) = done {
                self.bind(label);
            }
        } else {
            self.int(a);
            self.int(b);
            self.lhs(a);
            self.rhs(b);
            let mut tag = INT;
            match op {
                O::Mod => {
                    // Positive dividend and divisor: idiv cannot trap
                    // and a zero remainder never has a negative sign.
                    self.bytes(&[0x85, 0xc0]);
                    self.exit(0x88);
                    self.bytes(&[0x85, 0xc9]);
                    self.exit(0x8e);
                    self.bytes(&[0x31, 0xd2, 0xf7, 0xf1, 0x89, 0xd0]);
                }
                O::BitAnd => self.bytes(&[0x21, 0xc8]),
                O::BitOr => self.bytes(&[0x09, 0xc8]),
                O::BitXor => self.bytes(&[0x31, 0xc8]),
                O::ShiftLeft => self.bytes(&[0xd3, 0xe0]),
                O::ShiftRight => self.bytes(&[0xd3, 0xf8]),
                O::UnsignedShiftRight => {
                    self.bytes(&[0xd3, 0xe8, 0x85, 0xc0]);
                    self.exit(0x88);
                }
                _ => {
                    let set = match op {
                        O::LessThan => 0x9c,
                        O::LessThanOrEq => 0x9e,
                        O::GreaterThan => 0x9f,
                        O::GreaterThanOrEq => 0x9d,
                        O::StrictEq | O::Eq => 0x94,
                        O::NotEq | O::StrictNotEq => 0x95,
                        _ => unreachable!(),
                    };
                    self.bytes(&[0x39, 0xc8, 0x0f, set, 0xc0, 0x0f, 0xb6, 0xc0]); // cmp; setcc al; movzx eax,al
                    tag = BOOL;
                }
            }
            self.box_int(tag);
        }
        self.store(d, d == a || d == b);
    }
}
// Assign each helper its own static entry. Index, tag and register operands
// are immediates, with no runtime bytecode reads.
macro_rules! select {
    ($op:expr; $($name:ident),+ $(,)?) => {
        match $op {
            $(O::$name=>helpers::step::<{O::$name as u8}>,)+
            _=>return None,
        }
    }
}

fn helper(op: O) -> Option<Helper> {
    Some(
        select!(op; GetPrivateField,GetNameOrUndefined,ArgumentsLength,RealizeMappedArguments,CreateMappedArgumentsObject,CreateUnmappedArgumentsObject,In,CopyDataProperties,Add,Sub,Mul,Div,Mod,BitAnd,BitOr,BitXor,ShiftLeft,ShiftRight,UnsignedShiftRight,
        LessThan,LessThanOrEq,GreaterThan,GreaterThanOrEq,Eq,NotEq,StrictEq,StrictNotEq,Neg,Inc,Dec,
        CreateForInIterator,IteratorNext,IteratorDone,IteratorValue,IteratorReturn,
        SetAccumulator,SetRegisterFromAccumulator,PushValueToArray,DefVar,
        SwitchLiteral,StoreLiteral,This,GetArgument,GetArgumentPair,GetArgumentRange,
        GetArgumentDefaults,DefineOwnPropertyByName,GetPropertyByName,GetLengthProperty,SetPropertyByName,CopyNamedField,
        GetPropertyByValue,GetPropertyByValuePush,SetPropertyByValue,GetNameGlobal,GetName,GetNameAndLocator,
        GetLocator,SetNameByLocator,SetName,DefInitVar,PutLexicalValue,PushBinding,PushFromRegister,
        TakeToStack,TakeCallTarget,PushRegisterPair,PrepareNamedCall,Pop,PopIntoRegister,
        StoreRecord,StoreEmptyObject,StoreNewArray,LogicalNot,TypeOf,TestType,BitwiseLiteral,
        JumpIfTrue,JumpIfFalse,LogicalAnd,LogicalOr,JumpIfProperty,JumpIfType,JumpIfLooseNull,JumpIfNotLooseNull,
        Case,JumpIfStrictDifferent,JumpIfLooseEqual,JumpIfLooseDifferent),
    )
}

impl Asm {
    fn instruction(&mut self, op: O, args: &[u8], code: &CodeBlock) -> Option<()> {
        let regs = code.register_count;
        let branch = matches!(
            op,
            O::Jump
                | O::JumpIfTrue
                | O::JumpIfFalse
                | O::LogicalAnd
                | O::LogicalOr
                | O::JumpIfType
                | O::JumpIfProperty
                | O::JumpIfBinding
                | O::JumpIfLooseNull
                | O::JumpIfNotLooseNull
                | O::Case
                | O::JumpIfStrictDifferent
                | O::JumpIfLooseEqual
                | O::JumpIfLooseDifferent
                | O::JumpIfNull
                | O::JumpIfNotNull
                | O::JumpIfNotUndefined
                | O::JumpIfNullOrUndefined
                | O::Coalesce
                | O::JumpIfMask
                | O::JumpIfInteger
                | O::JumpIfNotLessThan
                | O::JumpIfNotGreaterThan
                | O::JumpIfNotLessThanOrEqual
                | O::JumpIfNotGreaterThanOrEqual
        );
        let (target, fields) = if branch {
            (
                u32::from_le_bytes(*args.first_chunk()?) as usize,
                &args[4..],
            )
        } else {
            (0, args)
        };
        if fields.len() > 8 {
            return None;
        }
        let mut pack = [0; 8];
        pack[..fields.len()].copy_from_slice(fields);
        let [a, b, c, d, ..] = pack;
        let packed = u64::from_le_bytes(pack);
        // A wide index starts with 254 or 255. The other bytes in a
        // fixed-width literal are never register or cache indices.
        let narrow = match op {
            O::StoreInt8
            | O::StoreInt16
            | O::StoreInt32
            | O::StoreFloat
            | O::JumpIfMask
            | O::JumpIfInteger => 1,
            O::BitwiseLiteral | O::GetArgumentDefaults => 2,
            _ => fields.len(),
        };
        if fields.get(..narrow)?.iter().any(|x| *x >= 254) {
            return None;
        }
        let valid = |r: u8| u32::from(r) < regs;
        self.bytes(&[0x45, 0x85, 0xf6]); // test r14d,r14d
        self.exit(EQ);
        match op {
            O::StoreUndefined
            | O::StoreNull
            | O::StoreTrue
            | O::StoreFalse
            | O::StoreZero
            | O::StoreOne
            | O::StoreInt8
            | O::StoreInt16
            | O::StoreInt32
            | O::StoreFloat
                if valid(a) =>
            {
                let int = |v: i32| INT | u64::from(v as u32);
                let bits = match op {
                    O::StoreUndefined => NULL | 1,
                    O::StoreNull => NULL,
                    O::StoreTrue => BOOL | 1,
                    O::StoreFalse => BOOL,
                    O::StoreZero => INT,
                    O::StoreOne => INT | 1,
                    O::StoreInt8 => int(i32::from(b as i8)),
                    O::StoreInt16 => int(i32::from(i16::from_le_bytes([b, c]))),
                    O::StoreInt32 => int((packed >> 8) as i32),
                    _ => canonical(f64::from(f32::from_bits((packed >> 8) as u32))),
                };
                self.constant(a, bits);
            }
            O::Add
            | O::Sub
            | O::Mul
            | O::Div
            | O::Mod
            | O::BitAnd
            | O::BitOr
            | O::BitXor
            | O::ShiftLeft
            | O::ShiftRight
            | O::UnsignedShiftRight
            | O::LessThan
            | O::LessThanOrEq
            | O::GreaterThan
            | O::GreaterThanOrEq
            | O::Eq
            | O::StrictEq
            | O::NotEq
            | O::StrictNotEq
                if valid(a) && valid(b) && valid(c) =>
            {
                let guards = self.exits.len();
                if matches!(op, O::StrictEq | O::StrictNotEq) {
                    self.identity(b, c);
                    self.bytes(&[
                        0x0f,
                        if op == O::StrictEq { 0x94 } else { 0x95 },
                        0xc0,
                        0x0f,
                        0xb6,
                        0xc0,
                    ]);
                    self.box_int(BOOL);
                    self.store(a, false);
                } else {
                    self.arithmetic(op, a, b, c);
                }
                self.slow(guards, helper(op)?, packed);
            }
            O::Inc | O::Dec | O::Neg if valid(a) && valid(b) => {
                let guards = self.exits.len();
                let src = if op == O::Neg { a } else { b };
                self.int(src);
                self.lhs(src);
                match op {
                    O::Inc => self.bytes(&[0xff, 0xc0]),
                    O::Dec => self.bytes(&[0xff, 0xc8]),
                    _ => {
                        self.bytes(&[0xf7, 0xd8]);
                        self.exit(EQ);
                    } // -0
                }
                self.exit(0x80);
                self.box_int(INT);
                self.store(a, a == src);
                self.slow(guards, helper(op)?, packed);
            }
            O::CreateForInIterator if valid(a) => {
                let sequence = code.bytecode.bytes.get(self.pc + 2..self.pc + 4);
                let site = if sequence
                    == Some(&[O::IncrementLoopIteration as u8, O::IteratorNext as u8][..])
                {
                    self.iterator_count as u64 + 1
                } else {
                    0
                };
                self.helper(helper(op)?, packed | (site << 8), None);
            }
            O::IteratorNext | O::IteratorDone | O::IteratorValue
                if op == O::IteratorNext || valid(a) =>
            {
                let guards = self.exits.len();
                self.iterator(op, a);
                self.slow(guards, helper(op)?, packed);
            }
            O::StoreLiteral if valid(a) => {
                let idx = usize::from(b);
                let value = match code.constants.get(idx)? {
                    crate::vm::Constant::String(s) => crate::JsValue::from(s.clone()),
                    crate::vm::Constant::BigInt(n) => crate::JsValue::from(n.clone()),
                    _ => return None,
                };
                // The mapping owns exactly one counted root per constant.
                // Never issue a naked store of an owning NaN-boxed value.
                if self.literals.is_empty() {
                    self.literals =
                        vec![crate::JsValue::undefined(); code.constants.len().min(254)].into();
                }
                self.literals[idx] = value;
                self.bytes(&[0x48, 0xbe]);
                self.wide(self.literals.as_ptr().wrapping_add(idx).addr() as u64);
                self.reg_addr(a, true);
                self.copy();
                self.bytes(DEC);
            }
            O::BitwiseLiteral if valid(a) && valid(b) => {
                let guards = self.exits.len();
                self.bitwise(a, b, O::decode(c), (packed >> 24) as u32)?;
                self.slow(guards, helper(op)?, packed);
            }
            O::GetArgumentPair if valid(b) && valid(c) && b != c => {
                let guards = self.exits.len();
                self.plain_arguments(a, &[b, c]);
                self.slow(guards, helper(op)?, packed);
            }
            O::GetArgumentRange
                if (2..=16).contains(&c)
                    && u32::from(b) + u32::from(c) <= regs
                    && b.checked_add(c).is_some_and(|end| end <= 254) =>
            {
                let guards = self.exits.len();
                let targets: Vec<_> = (b..b + c).collect();
                self.plain_arguments(a, &targets);
                self.slow(guards, helper(op)?, packed);
            }
            O::CopyArgument if valid(b) => self.copy_argument(a, b),
            O::ArgumentsLength if valid(a) && valid(b) => {
                let guards = self.exits.len();
                self.arguments_length(a, b);
                self.slow(guards, helper(op)?, packed);
            }
            O::GetArgument if valid(b) => {
                let guards = self.exits.len();
                self.argument(a, b);
                self.slow(guards, helper(op)?, packed);
            }
            O::This if valid(a) && !code.this_mode.is_lexical() => {
                let guards = self.exits.len();
                self.load_this(a);
                self.slow(guards, helper(op)?, packed);
            }
            O::ValueNotNullOrUndefined if valid(a) => {
                self.tag(a);
                self.bytes(&[0x81, 0xfa, 0xfb, 0x7f, 0, 0]);
                self.exit(EQ);
                self.bytes(DEC);
            }
            O::PushFromRegister | O::TakeToStack | O::PushRegisterPair | O::TakeCallTarget
                if valid(a) && (fields.len() == 1 || valid(b)) =>
            {
                let guards = self.exits.len();
                if !self.push_group(code, None) {
                    self.push_regs(fields, matches!(op, O::TakeToStack | O::TakeCallTarget));
                }
                self.slow(guards, helper(op)?, packed);
            }
            O::Pop | O::PopIntoRegister if op == O::Pop || valid(a) => {
                let guards = self.exits.len();
                self.pop_reg((op == O::PopIntoRegister).then_some(a), regs);
                self.slow(guards, helper(op)?, packed);
            }
            O::PushScope | O::PopEnvironment => {
                self.bytes(&[0x4c, 0x89, 0xe7, 0xbe]);
                self.imm(if op == O::PushScope {
                    u32::from(a)
                } else {
                    u32::MAX
                });
                self.call(helpers::scope as *const () as usize);
                self.bytes(&[0x48, 0x85, 0xc0]);
                self.exit(EQ);
                self.bytes(&[0x49, 0x89, 0xd7]); // r15=updated environment
                self.bytes(DEC);
            }
            O::SwitchLiteral if valid(a) => {
                if let crate::vm::Constant::Cases(table) = code.constants.get(b as usize)?
                    && !table.integers.is_empty()
                    && table.integers.len() <= 128
                {
                    self.tag(a);
                    self.bytes(&[0x81, 0xfa, 0xf9, 0x7f, 0, 0]);
                    let other = self.rel(NE);
                    self.lhs(a);
                    self.bytes(DEC);
                    self.bytes(&[0x2d]);
                    self.imm(table.start as u32);
                    self.bytes(&[0x3d]);
                    self.imm(table.integers.len() as u32);
                    self.branch(0x83, table.fallback as usize);
                    // Index a table of signed displacements relative to
                    // the end of each entry. No writable branch targets.
                    self.bytes(&[0x48, 0x8d, 0x15]);
                    let at = self.buf.len();
                    self.relative.push((at, 0xff));
                    self.imm(0);
                    self.bytes(&[
                        0x48, 0x8d, 0x54, 0x82, 4, 0x48, 0x63, 0x42, 0xfc, 0x48, 0x01, 0xd0, 0x3e,
                        0xff, 0xe0,
                    ]);
                    self.bind(at);
                    for &pc in &table.integers {
                        self.relative.push((self.buf.len(), 0xff));
                        self.branches.push((
                            self.buf.len(),
                            if pc == u32::MAX { table.fallback } else { pc } as usize,
                        ));
                        self.imm(0);
                    }
                    self.bind(other);
                }
                self.bytes(&[0x4c, 0x89, 0xe7, 0x48, 0xbe]);
                self.wide(packed);
                self.bytes(&[0xba]);
                self.imm(self.pc as u32);
                self.call(helper(op)? as usize);
                self.bytes(&[0x48, 0x85, 0xc0]);
                self.exit(EQ);
                self.bytes(DEC);
                self.bytes(&[0x3e, 0xff, 0xe0]); // notrack jmp rax
            }
            O::Jump => {
                self.bytes(DEC);
                self.branch(0, target);
            }
            O::JumpIfNotLessThan
            | O::JumpIfNotGreaterThan
            | O::JumpIfNotLessThanOrEqual
            | O::JumpIfNotGreaterThanOrEqual
                if valid(a) && valid(b) =>
            {
                self.int(a);
                self.int(b);
                self.lhs(a);
                self.rhs(b);
                self.bytes(DEC);
                self.bytes(&[0x39, 0xc8]);
                self.branch(
                    match op {
                        O::JumpIfNotLessThan => 0x8d,
                        O::JumpIfNotGreaterThan => 0x8e,
                        O::JumpIfNotLessThanOrEqual => 0x8f,
                        _ => 0x8c,
                    },
                    target,
                );
            }
            O::JumpIfNull
            | O::JumpIfNotNull
            | O::JumpIfNotUndefined
            | O::JumpIfNullOrUndefined
            | O::Coalesce
                if valid(a) =>
            {
                self.bytes(DEC);
                if matches!(op, O::Coalesce | O::JumpIfNullOrUndefined) {
                    self.tag(a);
                    self.bytes(&[0x81, 0xfa, 0xfb, 0x7f, 0, 0]);
                } else {
                    self.bytes(&[0x48, 0xb8]);
                    self.wide(NULL | u64::from(op == O::JumpIfNotUndefined));
                    self.bytes(&[0x49, 0x39, 0x85]);
                    self.reg_disp(a, 0);
                }
                self.branch(
                    if matches!(op, O::JumpIfNull | O::JumpIfNullOrUndefined) {
                        EQ
                    } else {
                        NE
                    },
                    target,
                );
            }
            O::JumpIfMask if valid(a) => {
                self.int(a);
                self.lhs(a);
                self.bytes(DEC);
                self.bytes(&[0xa9]);
                self.imm((packed >> 8) as u32);
                self.branch(if pack[5] != 0 { NE } else { EQ }, target);
            }
            O::JumpIfInteger if valid(a) => {
                let cc = match O::decode(b) {
                    O::Eq | O::StrictEq => EQ,
                    O::LessThan => 0x8c,
                    O::LessThanOrEq => 0x8e,
                    O::GreaterThan => 0x8f,
                    O::GreaterThanOrEq => 0x8d,
                    _ => return None,
                };
                self.int(a);
                self.lhs(a);
                self.bytes(DEC);
                self.bytes(&[0x83, 0xf8, c]);
                self.branch(cc ^ u8::from(d == 0), target);
            }
            O::CopyNamedField if valid(a) && valid(b) => {
                let guards = self.exits.len();
                self.copy_named(
                    a,
                    b,
                    code.ic.get(d as usize)?,
                    code.ic.get(pack[4] as usize)?,
                );
                self.slow(guards, helper(op)?, packed);
            }
            O::GetPropertyByName
            | O::SetPropertyByName
            | O::GetLengthProperty
            | O::DefineOwnPropertyByName
                if valid(a) && valid(b) =>
            {
                let site = code.ic.get(usize::from(c))?;
                let guards = self.exits.len();
                let define = op == O::DefineOwnPropertyByName;
                let (value, receiver) = if define { (b, a) } else { (a, b) };
                let string = if op == O::GetLengthProperty {
                    Some(self.string_length(a, b))
                } else {
                    None
                };
                let miss = if op == O::GetPropertyByName {
                    if self.missing.is_empty() {
                        self.missing = (0..code.ic.len().min(256))
                            .map(|_| super::Missing::default())
                            .collect();
                    }
                    Some(std::ptr::from_ref(&self.missing[usize::from(c)]).addr())
                } else {
                    None
                };
                self.named(site, value, receiver, op, miss);
                if let Some(done) = string {
                    self.bind(done);
                }
                // Accessors need Context and can reenter. Go directly to
                // the getter dispatch instead of walking the path here.
                if op != O::GetPropertyByName || !site.has_getter.get() {
                    self.slow(guards, helper(op)?, packed);
                }
            }
            O::GetPropertyByValue | O::GetPropertyByValuePush | O::SetPropertyByValue
                if valid(a) && valid(b) && valid(d) && (op != O::SetPropertyByValue || c == d) =>
            {
                let guards = self.exits.len();
                let site = self.key_count;
                self.key_count += 1;
                let packed = packed | ((site as u64) << 32);
                if op == O::SetPropertyByValue {
                    self.indexed(a, b, d, true);
                } else {
                    self.keyed_read(a, b, d, site);
                }
                self.slow(guards, helper(op)?, packed);
            }
            O::DefVar | O::DefInitVar | O::PutLexicalValue
                if (op == O::DefVar || valid(a))
                    && let Some(binding) =
                        code.bindings
                            .get(usize::from(if op == O::DefVar { a } else { b }))
                    && let boa_ast::scope::BindingLocatorScope::Stack(index) = binding.scope()
                    && binding.binding_index() < 32 =>
            {
                let guards = self.exits.len();
                self.initialize(
                    index,
                    binding.binding_index(),
                    (op != O::DefVar).then_some(a),
                );
                self.slow(guards, helper(op)?, packed);
            }
            O::GetNameGlobal if valid(a) && code.bindings.get(usize::from(b))?.is_global() => {
                if self.globals.is_empty() {
                    self.globals = (0..code.ic.len().min(254))
                        .map(|_| std::cell::Cell::new(0))
                        .collect();
                }
                let guards = self.exits.len();
                self.global_read(a, self.globals.get(c as usize)?.as_ptr().addr());
                self.slow(guards, helper(op)?, packed);
            }
            O::GetLocator
                if let Some(&[set, r]) =
                    code.bytecode.bytes.get(self.pc + 2..)?.first_chunk::<2>()
                    && set == O::SetNameByLocator as u8
                    && r < 254
                    && valid(r)
                    && let Some(locator) = code.bindings.get(usize::from(a))
                    && let boa_ast::scope::BindingLocatorScope::Stack(index) = locator.scope() =>
            {
                // No intervening bytecode can observe the locator stack.
                // Guard both instructions before committing the write.
                self.bytes(&[0x41, 0x83, 0xfe, 2]);
                self.exit(0x82);
                self.binding(index, locator.binding_index(), r, true);
                self.bytes(DEC);
                self.branch(0, self.pc + 4);
            }
            O::GetLocator | O::GetNameAndLocator | O::SetNameByLocator
                if (op == O::GetLocator || valid(a))
                    && let Some(id) = match op {
                        O::GetLocator => Some(a),
                        O::GetNameAndLocator => Some(b),
                        _ => self.locator,
                    }
                    && let Some(binding) = code.bindings.get(usize::from(id))
                    && let boa_ast::scope::BindingLocatorScope::Stack(index) = binding.scope() =>
            {
                // The compile-time guess is always checked against the
                // actual pending locator, including on jumps into this site.
                let guards = self.exits.len();
                self.locator = (op != O::SetNameByLocator).then_some(id);
                self.located(op, id, index, binding.binding_index(), a);
                self.slow(guards, helper(op)?, packed);
            }
            O::PushBinding if b == 1 && self.scalar_call(code, a) => {}
            O::PushBinding
                if let Some(locator) = code.bindings.get(usize::from(a))
                    && let boa_ast::scope::BindingLocatorScope::Stack(index) = locator.scope() =>
            {
                self.bytes(&[0x31, 0xdb]); // unverified operand stack room
                self.binding_address(index, locator.binding_index());
                let guards = self.exits.len();
                if !self.push_group(code, Some(b != 0)) {
                    self.push_lexical(b != 0);
                }
                self.slow(guards, helper(op)?, packed);
            }
            O::GetName | O::SetName | O::GetNameOrUndefined if valid(a) => {
                let binding = code.bindings.get(usize::from(b))?;
                if let boa_ast::scope::BindingLocatorScope::Stack(index) = binding.scope() {
                    let guards = self.exits.len();
                    self.binding(index, binding.binding_index(), a, op == O::SetName);
                    self.slow(guards, helper(op)?, packed);
                } else {
                    self.helper(helper(op)?, packed, None);
                }
            }
            O::Move if valid(a) && valid(b) => {
                if a != b {
                    self.reg_addr(a, true);
                    self.reg_addr(b, false);
                    self.copy();
                }
                self.bytes(DEC);
            }
            O::LogicalNot | O::TestType | O::TypeOf
                if valid(a) && (op != O::TestType || valid(b)) =>
            {
                let guards = self.exits.len();
                if op == O::LogicalNot {
                    self.truth(a);
                    self.bytes(&[0x85, 0xc0, 0x0f, 0x94, 0xc0, 0x0f, 0xb6, 0xc0]);
                    self.box_int(BOOL);
                    self.store(a, false);
                } else if op == O::TestType {
                    let cc = self.type_test(b, c);
                    self.bytes(&[0x0f, cc + 16, 0xc0, 0x0f, 0xb6, 0xc0]);
                    self.box_int(BOOL);
                    self.store(a, false);
                } else {
                    self.type_id(a);
                    let types = self.types.get_or_insert_with(|| {
                        Box::new(
                            crate::vm::opcode::TYPE_NAMES.map(|s| crate::JsString::from(s).into()),
                        )
                    });
                    let table = types.as_ptr().addr();
                    self.bytes(&[0x48, 0xbe]);
                    self.wide(table as u64);
                    self.bytes(&[0x48, 0x8d, 0x34, 0xc6]);
                    self.reg_addr(a, true);
                    self.copy();
                    self.bytes(DEC);
                }
                self.slow(guards, helper(op)?, packed);
            }
            O::JumpIfBinding
                if let Some(locator) = code.bindings.get(usize::from(a))
                    && let boa_ast::scope::BindingLocatorScope::Stack(index) = locator.scope() =>
            {
                self.binding_address(index, locator.binding_index());
                self.bytes(&[0x48, 0x89, 0xc7]);
                self.test_borrowed();
                self.bytes(&[0x45, 0x8d, 0x76, 0xff]);
                self.branch(if b == 0 { EQ } else { NE }, target);
            }
            O::JumpIfProperty if valid(a) => {
                let site = code.ic.get(usize::from(b))?;
                if self.missing.is_empty() {
                    self.missing = (0..code.ic.len().min(256))
                        .map(|_| super::Missing::default())
                        .collect();
                }
                let missing = std::ptr::from_ref(&self.missing[usize::from(b)]).addr();
                let guards = self.exits.len();
                self.test_property(site, a, missing);
                self.bytes(&[0x45, 0x8d, 0x76, 0xff]);
                self.branch(if c == 0 { EQ } else { NE }, target);
                let done = self.rel(0);
                for (from, _) in self.exits.split_off(guards) {
                    self.bind(from);
                }
                self.helper(helper(op)?, packed, Some(target));
                self.bind(done);
            }
            O::JumpIfTrue
            | O::JumpIfFalse
            | O::LogicalAnd
            | O::LogicalOr
            | O::Case
            | O::JumpIfStrictDifferent
            | O::JumpIfLooseEqual
            | O::JumpIfLooseDifferent
            | O::JumpIfType
            | O::JumpIfLooseNull
            | O::JumpIfNotLooseNull
                if valid(a)
                    && (!matches!(
                        op,
                        O::Case
                            | O::JumpIfStrictDifferent
                            | O::JumpIfLooseEqual
                            | O::JumpIfLooseDifferent
                    ) || valid(b)) =>
            {
                let guards = self.exits.len();
                let cc = match op {
                    O::Case | O::JumpIfStrictDifferent => {
                        self.identity(a, b);
                        if op == O::Case { EQ } else { NE }
                    }
                    O::JumpIfLooseEqual | O::JumpIfLooseDifferent => {
                        self.compare_values(a, b, true);
                        if op == O::JumpIfLooseEqual { EQ } else { NE }
                    }
                    O::JumpIfType => self.type_test(a, b),
                    O::JumpIfLooseNull | O::JumpIfNotLooseNull => self.type_test(
                        a,
                        crate::vm::opcode::NULL_LOOSE + u8::from(op == O::JumpIfNotLooseNull),
                    ),
                    _ => {
                        self.truth(a);
                        self.bytes(&[0x85, 0xc0]);
                        if matches!(op, O::JumpIfTrue | O::LogicalOr) {
                            NE
                        } else {
                            EQ
                        }
                    }
                };
                self.bytes(&[0x45, 0x8d, 0x76, 0xff]); // lea r14d,[r14-1] preserves flags
                self.branch(cc, target);
                if self.exits.len() > guards {
                    let done = self.rel(0);
                    for (from, _) in self.exits.split_off(guards) {
                        self.bind(from);
                    }
                    self.helper(helper(op)?, packed, Some(target));
                    self.bind(done);
                }
            }
            O::IncrementLoopIteration => {
                // The reducer can execute hundreds of iterations within a
                // single poll budget. Yield at its entry even when the poll
                // interrupted the preceding iteration midway through.
                if let Some(&[step, dst, src, cmp, _, _, _, _, lhs, bound, body]) =
                    code.bytecode.bytes.get(self.pc + 1..)?.first_chunk::<11>()
                    && dst == src
                    && src == lhs
                    && dst < 254
                    && bound < 254
                    && ((step == O::Inc as u8 && cmp == O::JumpIfNotLessThan as u8)
                        || (step == O::Dec as u8 && cmp == O::JumpIfNotGreaterThan as u8))
                    && matches!(
                        O::decode(body),
                        O::PrepareNamedCall | O::PushFromRegister | O::Move | O::Add
                    )
                {
                    return None;
                }
                self.bytes(&[0x4c, 0x89, 0xe7, 0xbe]);
                self.imm(self.pc as u32);
                self.bytes(&[0x44, 0x89, 0xf2]); // mov edx,r14d
                self.call(helpers::advance as *const () as usize);
                self.bytes(&[0x85, 0xc0]);
                self.exit(EQ);
                self.bytes(&[0x41, 0x89, 0xc6]);
                self.bytes(DEC);
            }
            O::CopyDataProperties if args.get(2..) != Some(&[0; 4][..]) => return None,
            O::New => {
                self.bytes(&[0x4c, 0x89, 0xe7, 0xbe]);
                self.imm(u32::from(a));
                self.bytes(&[0x44, 0x89, 0xf2]);
                self.call(helpers::construct as *const () as usize);
                self.bytes(&[0x85, 0xc0]);
                self.exit(EQ);
                // Success is encoded as remaining fuel plus one.
                self.bytes(&[0x41, 0x89, 0xc6]);
                self.bytes(DEC);
            }
            O::SetAccumulator
                if code.bytecode.bytes.get(self.pc + 2..self.pc + 4)
                    != Some(&[O::CheckReturn as u8, O::Return as u8][..]) =>
            {
                self.helper(helper(op)?, packed, None);
            }
            O::Call | O::InvokeNamed | O::InvokeNamedArg | O::SetAccumulator | O::CheckReturn => {
                let invoke = matches!(op, O::InvokeNamed | O::InvokeNamedArg);
                let call = invoke || op == O::Call;
                if op == O::Call && a <= 16 {
                    self.direct_call(a, code.register_count);
                }
                if !call
                    && (op == O::SetAccumulator
                        || code.bytecode.bytes.get(self.pc + 1) == Some(&(O::Return as u8)))
                {
                    self.direct_leave((op == O::SetAccumulator).then_some(a));
                }
                // Supply a scratch word for the new base, retaining SysV alignment.
                self.bytes(&[0x48, 0x83, 0xec, 0x10, 0x49, 0x89, 0xe0]); // sub rsp,16; mov r8,rsp
                self.bytes(&[0x4c, 0x89, 0xe7, 0xbe]);
                self.imm(if invoke {
                    packed as u32 | (u32::from(op == O::InvokeNamedArg) << 24)
                } else if call {
                    u32::from(a)
                } else {
                    u32::from(op == O::SetAccumulator)
                });
                self.bytes(&[0x44, 0x89, 0xf2, 0xb9]);
                self.imm(self.pc as u32);
                if call {
                    self.bytes(&[0x41, 0xb9]); // mov r9d, site index
                    self.imm(self.calls as u32);
                    self.calls += 1;
                }
                self.call(if invoke {
                    helpers::invoke as *const () as usize
                } else if call {
                    helpers::call as *const () as usize
                } else {
                    helpers::leave as *const () as usize
                });
                self.bytes(&[0x48, 0x83, 0xc4, 0x10, 0x48, 0x85, 0xd2]); // add rsp,16; test rdx,rdx
                let local = self.rel(EQ);
                self.bytes(&[
                    0x4c, 0x8b, 0x6c, 0x24, 0xf0, 0x4c, 0x8b, 0x7c, 0x24, 0xf8, 0x41, 0x89, 0xc6,
                    0x48, 0xc1, 0xe8, 32, 0x89, 0xc3, 0x3e, 0xff, 0xe2,
                ]); // mov r13,[rsp-16]; mov r14d,eax; notrack jmp rdx
                self.bind(local);
                self.bytes(&[0x85, 0xc0]);
                self.exit(EQ);
                self.bytes(&[0x41, 0x89, 0xc6]);
            }
            _ => {
                // Loading arguments and other register-only helpers cannot
                // invalidate the caller's checked stack and recursion room.
                // Keep the proof until an operand push or a frame transfer.
                if matches!(
                    op,
                    O::PushBinding
                        | O::PushFromRegister
                        | O::TakeToStack
                        | O::TakeCallTarget
                        | O::PushRegisterPair
                        | O::PrepareNamedCall
                ) {
                    self.bytes(&[0x31, 0xdb]);
                }
                self.helper(helper(op)?, packed, branch.then_some(target));
            }
        }
        Some(())
    }
}

fn canonical(x: f64) -> u64 {
    if x.is_nan() {
        f64::NAN.to_bits()
    } else {
        x.to_bits()
    }
}

pub(super) fn compile(code: &CodeBlock) -> Option<Program> {
    let bytes = &code.bytecode.bytes;
    if !(12..=8192).contains(&bytes.len()) || !code.is_ordinary() {
        return None;
    }
    let count = InstructionIterator::new(&code.bytecode)
        .filter(|(_, op, _)| matches!(op, O::Call | O::InvokeNamed | O::InvokeNamedArg))
        .count();
    let keys = InstructionIterator::new(&code.bytecode)
        .filter(|(_, op, _)| {
            matches!(
                op,
                O::GetPropertyByValue | O::GetPropertyByValuePush | O::SetPropertyByValue
            )
        })
        .map(|_| std::cell::RefCell::default())
        .collect();
    let mut asm = Asm {
        enumerations: InstructionIterator::new(&code.bytecode)
            .filter(|(_, op, _)| *op == O::IteratorNext)
            .map(|_| std::cell::RefCell::default())
            .collect(),
        keys,
        sites: (0..count)
            .map(|_| super::direct::CallSite::default())
            .collect(),
        ..Asm::default()
    };
    // endbr64; save five callee-saves (rsp is now 16-byte aligned);
    // mov r12,rdi; mov r13,rsi; mov r14d,edx; notrack jmp rcx.
    asm.bytes(&[
        0xf3, 0x0f, 0x1e, 0xfa, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x53, 0x44, 0x89,
        0xcb, 0x4d, 0x89, 0xc7, 0x49, 0x89, 0xfc, 0x49, 0x89, 0xf5, 0x41, 0x89, 0xd6, 0x3e, 0xff,
        0xe1,
    ]);
    let mut labels = vec![0; bytes.len() + 1];
    let mut entries = vec![0; bytes.len() + 1];
    let mut instructions = InstructionIterator::new(&code.bytecode);
    while let Some((pc, op, _)) = instructions.next() {
        let args = &bytes[pc + 1..instructions.pc()];
        let start = asm.buf.len();
        labels[pc] = start;
        asm.pc = pc;
        let exits = asm.exits.len();
        let relative = asm.relative.len();
        let supported = if let (O::StoreDouble, [dst, rest @ ..]) = (op, args)
            && rest.len() == 8
            && u32::from(*dst) < code.register_count
        {
            asm.bytes(&[0x45, 0x85, 0xf6]);
            asm.exit(EQ);
            asm.constant(*dst, canonical(f64::from_le_bytes(*rest.first_chunk()?)));
            true
        } else {
            asm.instruction(op, args, code).is_some()
        };
        if supported {
            entries[pc] = start as u32;
        } else {
            entries[pc] = super::EXIT | start as u32;
            asm.buf.truncate(start);
            asm.exits.truncate(exits);
            asm.relative.truncate(relative);
            asm.exit(0);
        }
    }
    labels[bytes.len()] = asm.buf.len();
    entries[bytes.len()] = super::EXIT | asm.buf.len() as u32;
    asm.pc = bytes.len();
    asm.exit(0);
    for (from, target) in std::mem::take(&mut asm.branches) {
        let offset = *labels.get(target)?;
        if offset == 0 {
            return None;
        }
        asm.patch(from, offset);
    }
    asm.call_stubs();
    // Share the epilogue and each instruction's cold side exits.
    let mut returns = Vec::new();
    let mut last = None;
    for (from, pc) in std::mem::take(&mut asm.exits) {
        let at = match last {
            Some((prev, label)) if prev == pc => label,
            _ => {
                let at = asm.buf.len();
                asm.bytes(&[0xb8]);
                asm.imm(pc as u32);
                returns.push(asm.rel(0));
                last = Some((pc, at));
                at
            }
        };
        asm.patch(from, at);
    }
    for label in returns {
        asm.bind(label);
    }
    asm.unwind();
    // shl r14,32; or rax,r14; restore r14,r13,r12; ret.
    asm.bytes(&[
        0x49, 0xc1, 0xe6, 0x20, 0x4c, 0x09, 0xf0, 0x5b, 0x41, 0x5f, 0x41, 0x5e, 0x41, 0x5d, 0x41,
        0x5c, 0xc3,
    ]);
    asm.compact_branches(&mut entries)?;
    Some(Program {
        code: Mapping::publish(&asm.buf)?,
        calls: asm.sites,
        keys: asm.keys,
        enumerations: asm.enumerations,
        globals: asm.globals,
        missing: asm.missing,
        _types: asm.types,
        _literals: asm.literals,
        entries: entries.into_boxed_slice(),
    })
}

// Private leaf ABI: two unboxed i32 arguments in edi/esi, boxed result
// in rax, additional fuel in r10d (zero on a restartable arithmetic miss).
pub(super) fn scalar(op: O, cost: u32) -> Option<Mapping> {
    let mut asm = Asm::default();
    asm.bytes(&[0xf3, 0x0f, 0x1e, 0xfa, 0x89, 0xf8]);
    match op {
        O::Add => asm.bytes(&[0x01, 0xf0]),
        O::Sub => asm.bytes(&[0x29, 0xf0]),
        O::Mul => asm.bytes(&[0x0f, 0xaf, 0xc6]),
        O::BitOr => asm.bytes(&[0x09, 0xf0]),
        O::BitAnd => asm.bytes(&[0x21, 0xf0]),
        O::BitXor => asm.bytes(&[0x31, 0xf0]),
        _ => return None,
    }
    if matches!(op, O::Add | O::Sub | O::Mul) {
        asm.exit(0x80);
    }
    if op == O::Mul {
        asm.bytes(&[0x85, 0xc0]);
        asm.exit(EQ);
    }
    asm.box_int(INT);
    asm.bytes(&[0x41, 0xba]);
    // Four fused caller operations plus the same extra step as try_local_call.
    // The destination store has already consumed one.
    asm.imm(cost + 4);
    asm.bytes(&[0xc3]);
    for (from, _) in std::mem::take(&mut asm.exits) {
        asm.bind(from);
    }
    asm.bytes(&[0x45, 0x31, 0xd2, 0xc3]);
    Mapping::publish(&asm.buf)
}
