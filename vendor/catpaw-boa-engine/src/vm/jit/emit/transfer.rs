//! Shared machine-code leaves for compiled calls. These are entered only
//! by our emitter, using its private register convention. The actual call
//! and ret live in the caller and callee mappings. A side exit returns
//! through each outstanding machine call without discarding its activation.
use super::super::direct::{Activation as A, Run, Target as T};
use super::{Asm, EQ, NE, NULL, inline};
use crate::{
    JsValue,
    builtins::function::OrdinaryFunction as Function,
    object::{Object, VTableObject},
    vm::CodeBlock,
};
use boa_gc::GcBox;
use std::mem::offset_of;

type State = Run<'static>;
pub(super) const DEPTH: usize = offset_of!(State, stack);
// The locked arrayvec uses repr(C), u32 length followed by aligned slots.
pub(super) const FIRST: usize = DEPTH + 8;
const NESTING: u8 = offset_of!(State, nesting) as u8;
const FUN: usize = inline::OBJ + offset_of!(Object<Function>, data);
const _: () = {
    assert!(size_of::<A>() == 64 && size_of::<arrayvec::ArrayVec<A, 16>>() == 8 + 16 * 64);
    assert!(size_of::<boa_gc::Gc<CodeBlock>>() == 8);
    assert!(offset_of!(State, nesting) < 128 && offset_of!(T, entry) < 128);
    assert!(GcBox::<CodeBlock>::COUNT_OFFSET == 0);
};

// A string, symbol or bigint needs typed destruction. All slots before
// this suffix have already released their counted edges. No VM reentry.
unsafe extern "C" fn drop_suffix(first: *mut JsValue, len: usize) {
    // SAFETY: the native loop has exclusive ownership of this live prefix.
    unsafe { std::ptr::drop_in_place(std::ptr::slice_from_raw_parts_mut(first, len)) };
}

// Locked boa_string uses a repr(C) vtable of five function pointers,
// length, then a u8 kind. Sequential strings have a Cell<usize> after
// this prefix. Slices differ, and static strings have no counter at all.
pub(super) const STRING_LEN: usize = 5 * size_of::<usize>();
const STRING_KIND: usize = STRING_LEN + size_of::<usize>();
const STRING_COUNT: usize = STRING_KIND + size_of::<usize>();

pub(super) fn copy_address() -> usize {
    (&raw const boa_copy_value).addr()
}

unsafe extern "C" {
    static boa_copy_value: u8;
    static boa_init_value: u8;
    static boa_enter_cached: u8;
    static boa_return_cached: u8;
}

// rdi = four PIC ways, esi = argument count + 2, edx = caller register
// count, ecx = return PC. rax = target descriptor or null. All guards
// precede the first mutation. No GC or callback in this leaf.
std::arch::global_asm!(r#"
.pushsection .text
.p2align 4
// SysV rdi=destination, rsi=source. Validate both owners before
// changing either counter. Typed fallback sees the original arguments.
.hidden boa_copy_value
.globl boa_copy_value
.type boa_copy_value,@function
boa_copy_value:
    endbr64
    mov rax,[rsi]
    mov rcx,[rdi]
    cmp rax,rcx
    je 19f
    movzx edx,word ptr [rdi+6]
    sub edx,0x7ffc
    je 10f
    cmp edx,3
    ja 11f
    cmp edx,1
    jne 18f
    shl rcx,16
    shr rcx,16
    cmp byte ptr [rcx+{kind}],2
    je 18f
    ja 12f
    cmp qword ptr [rcx+{refs}],1
    jbe 18f
    jmp 11f
12:
    mov edx,4
    jmp 11f
10:
    shl rcx,16
    shr rcx,16
11:
    movzx r8d,word ptr [rsi+6]
    sub r8d,0x7ffc
    je 13f
    cmp r8d,3
    ja 15f
    cmp r8d,1
    jne 18f
    mov r8,rax
    shl r8,16
    shr r8,16
    cmp byte ptr [r8+{kind}],2
    je 18f
    ja 15f
    cmp qword ptr [r8+{refs}],-1
    je 18f
    inc qword ptr [r8+{refs}]
    jmp 15f
13:
    mov r8,rax
    shl r8,16
    shr r8,16
    mov r9d,[r8]
    inc r9d
    test r9d,0x7fffffff
    jz 18f
    mov [r8],r9d
15:
    test edx,edx
    jz 16f
    cmp edx,1
    jne 17f
    dec qword ptr [rcx+{refs}]
    jmp 17f
16:
    dec dword ptr [rcx]
17:
    mov [rdi],rax
19:
    ret
18:
    jmp {assign}
.size boa_copy_value,.-boa_copy_value

// An append has no old owner. Keep the common scalar and object paths
// short and let the normal copy path handle strings and unusual counts.
.p2align 4
.hidden boa_init_value
.globl boa_init_value
.type boa_init_value,@function
boa_init_value:
    endbr64
    mov rax,[rsi]
    movzx edx,word ptr [rsi+6]
    sub edx,0x7ffc
    je 10f
    cmp edx,3
    jbe 11f
    mov [rdi],rax
    ret
10:
    mov rcx,rax
    shl rcx,16
    shr rcx,16
    mov edx,[rcx]
    inc edx
    test edx,0x7fffffff
    jz 11f
    mov [rcx],edx
    mov [rdi],rax
    ret
11:
    movabs rax,{undefined}
    mov [rdi],rax
    jmp boa_copy_value
.size boa_init_value,.-boa_init_value

.p2align 4
.hidden boa_enter_cached
.globl boa_enter_cached
.type boa_enter_cached,@function
boa_enter_cached:
    endbr64
    cmp r14d, 2
    jbe 99f
    mov eax, [r12+{depth}]
    cmp rax, [r12+{limit_depth}]
    jae 99f
    mov r8, [r12+{len}]
    cmp r8, [r12+{limit}]
    jae 99f
    sub r8, rsi
    jb 99f
    mov r10, [r12+{base}]
    lea rax, [r10+r8*8]
    lea rdx, [r13+rdx*8]
    cmp rax, rdx
    jb 99f
    cmp word ptr [rax+14], 0x7ffc
    jne 99f
    mov r9, [rax+8]
    shl r9,16
    shr r9,16
    cmp qword ptr [r9+{borrow}],0
    jne 99f
    mov r11, [r9+{vtable}]
    mov edx,4
20:
    cmp [rdi+{expected_vtable}],r11
    jne 21f
    mov rax,[r9+{function_id}]
    cmp rax,-1
    je 99f
    cmp rax,[rdi+{id}]
    je 22f
21:
    add rdi,{stride}
    dec edx
    jnz 20b
    jmp 99f
22:
    mov rax,[r12+{realm}]
    cmp rax,[rdi+{target_realm}]
    jne 99f
    mov rax,[r12+{acc}]
    movabs rdx,{undefined}
    cmp [rax],rdx
    jne 99f
    mov r11,[r12+{len}]
    cmp dword ptr [rdi+{reuse}],1
    ja 99f
    jb 23f
    lea r11,[r8+2]
23:
    mov edx,[rdi+{registers}]
    add rdx,r11
    cmp rdx,[r12+{cap}]
    ja 99f
    cmp rdx,[r12+{limit}]
    ja 99f
    mov r9,[r9+{code}]
    mov eax,[r9]
    and eax,0x7fffffff
    cmp eax,0x7fffffff
    je 99f
    cmp dword ptr [rdi+{sloppy}],0
    je 24f
    cmp word ptr [r10+r8*8+6],0x7ffc
    je 24f
    cmp word ptr [r10+r8*8+6],0x7ffb
    jne 99f
    mov rax,[r12+{global}]
    mov esi,[rax]
    and esi,0x7fffffff
    cmp esi,0x7fffffff
    je 99f
    inc dword ptr [rax]
    movabs rsi,0x7ffc000000000000
    or rax,rsi
    mov [r10+r8*8],rax
24:
    inc dword ptr [r9]
    mov eax,[r12+{depth}]
    shl rax,6
    lea rax,[r12+rax+{first}]
    mov [rax+{a_code}],r9
    mov r15,[rdi+{env}]
    mov [rax+{a_env}],r15
    mov [rax+{fp}],r8d
    mov [rax+{rp}],r11d
    mov [rax+{pc}],ecx
    mov dword ptr [rax+{locator}],0
    mov qword ptr [rax+{loops}],0
    mov qword ptr [rax+{scope}],0
    mov rsi,[r12+{empty}]
    mov [rax+{iterators}],rsi
    sub r13,r10
    shr r13,3
    mov [rax+{parent}],r13d
    mov dword ptr [rax+{native}],1
    lea r13,[r10+r11*8]
    mov rcx,[r12+{len}]
    mov [r12+{len}],rdx
    inc dword ptr [r12+{depth}]
    dec r14d
    movabs rax,{undefined}
    cmp dword ptr [rdi+{reuse}],1
    jne 27f
    dec r14d
    mov rsi,rcx
25:
    mov r8,[r10+rsi*8-8]
    mov [r10+rsi*8],r8
    dec rsi
    cmp rsi,r11
    ja 25b
    mov [r13],rax
    inc rcx
27:
    cmp rcx,rdx
    jae 29f
28:
    mov [r10+rcx*8],rax
    inc rcx
    cmp rcx,rdx
    jb 28b
29:
    xor ebx,ebx
    mov rax,rdi
    ret
99:
    xor eax,eax
    ret
.size boa_enter_cached,.-boa_enter_cached

.p2align 4
.hidden boa_return_cached
.globl boa_return_cached
.type boa_return_cached,@function
boa_return_cached:
    endbr64
    mov eax,[r12+{depth}]
    test eax,eax
    jz 99f
    dec eax
    shl rax,6
    lea r8,[r12+rax+{first}]
    cmp dword ptr [r8+{native}],1
    jne 99f
    mov rax,[r12+{empty}]
    cmp [r8+{iterators}],rax
    jne 99f
    cmp qword ptr [r8+{scope}],0
    jne 99f
    cmp r14d,edx
    jb 99f
    mov rax,[r12+{acc}]
    movabs rcx,{undefined}
    test esi,esi
    jz 30f
    cmp [rax],rcx
    jne 99f
    lea rax,[r13+rsi*8-8]
30:
    sub r14d,edx
    mov r11,[rax]
    mov [rax],rcx
    mov r10,[r12+{base}]
    mov eax,[r8+{fp}]
    lea rdi,[r10+rax*8]
    mov rsi,[r12+{len}]
    sub rsi,rax
    mov r9,rdi
31:
    movzx eax,word ptr [rdi+6]
    sub eax,0x7ffc
    je 32f
    cmp eax,3
    ja 34f
    cmp eax,1
    jne 33f
    mov rcx,[rdi]
    shl rcx,16
    shr rcx,16
    cmp byte ptr [rcx+{kind}],2
    je 33f
    ja 34f
    cmp qword ptr [rcx+{refs}],1
    jbe 33f
    dec qword ptr [rcx+{refs}]
    jmp 34f
32:
    mov rcx,[rdi]
    shl rcx,16
    shr rcx,16
    dec dword ptr [rcx]
34:
    add rdi,8
    dec rsi
    jnz 31b
    mov eax,2
    jmp 35f
33:
    push r8
    push r9
    push r11
    call {drop_suffix}
    pop r11
    pop r9
    pop r8
    mov eax,1
35:
    mov [r9],r11
    mov edx,[r8+{fp}]
    inc rdx
    mov [r12+{len}],rdx
    mov edx,[r8+{parent}]
    mov r13,[r12+{base}]
    lea r13,[r13+rdx*8]
    mov rcx,[r8+{a_code}]
    dec dword ptr [rcx]
    dec dword ptr [r12+{depth}]
    xor ebx,ebx
    ret
99:
    xor eax,eax
    ret
.size boa_return_cached,.-boa_return_cached
.popsection
"#,
    kind=const STRING_KIND, refs=const STRING_COUNT, assign=sym super::helpers::assign,
    depth=const DEPTH, first=const FIRST,
    base=const offset_of!(State,base),len=const offset_of!(State,len),cap=const offset_of!(State,cap),
    limit=const offset_of!(State,limit),limit_depth=const offset_of!(State,depth_limit),
    realm=const offset_of!(State,realm),acc=const offset_of!(State,acc),
    global=const offset_of!(State,global),empty=const offset_of!(State,empty),
    vtable=const GcBox::<VTableObject<Function>>::VTABLE_OFFSET,borrow=const inline::BORROW,
    function_id=const FUN+offset_of!(Function,native_id),code=const FUN+offset_of!(Function,code),
    stride=const size_of::<T>(),id=const offset_of!(T,id),expected_vtable=const offset_of!(T,vtable),
    env=const offset_of!(T,env),registers=const offset_of!(T,registers),
    target_realm=const offset_of!(T,realm),reuse=const offset_of!(T,reuse),sloppy=const offset_of!(T,sloppy),
    a_code=const offset_of!(A,code),a_env=const offset_of!(A,env),fp=const offset_of!(A,fp),
    rp=const offset_of!(A,rp),pc=const offset_of!(A,caller_pc),loops=const offset_of!(A,loops),
    locator=const offset_of!(A,locator),scope=const offset_of!(A,scope),iterators=const offset_of!(A,iterators),
    parent=const offset_of!(A,parent_rp),native=const offset_of!(A,native),
    undefined=const NULL|1,drop_suffix=sym drop_suffix,
);

impl Asm {
    pub(super) fn direct_call(&mut self, argc: u8, registers: u32) {
        let ways = self.sites[self.calls].ways.as_ptr();
        self.bytes(&[0x48, 0xbf]);
        self.wide(ways.addr() as u64);
        self.bytes(&[0xbe]);
        self.imm(u32::from(argc) + 2);
        self.bytes(&[0xba]);
        self.imm(registers);
        self.bytes(&[0xb9]);
        self.imm(self.pc as u32 + 2);
        self.bytes(&[0x41, 0x57, 0x48, 0x83, 0xec, 8]); // save r15 and align
        self.call((&raw const boa_enter_cached).addr());
        self.bytes(&[0x48, 0x83, 0xc4, 8, 0x48, 0x85, 0xc0]);
        let miss = self.rel(EQ);
        self.count(8);
        self.bytes(&[0x41, 0xff, 0x44, 0x24, NESTING]);
        // rsp is 8 mod 16 before this call. Compiled instruction bodies
        // (including their Rust callouts) expect 16-byte alignment.
        self.bytes(&[0x3e, 0xff, 0x50, offset_of!(T, entry) as u8]);
        self.bytes(&[0x41, 0x5f, 0x41, 0xff, 0x4c, 0x24, NESTING, 0x85, 0xd2]);
        let escape = self.rel(NE);
        self.unwinds.push(escape);
        self.branch(0, self.pc + 2);
        self.bind(miss);
        self.bytes(&[0x41, 0x5f]);
    }

    pub(super) fn direct_leave(&mut self, reg: Option<u8>) {
        self.bytes(&[0x41, 0x83, 0x7c, 0x24, NESTING, 0]);
        let ordinary = self.rel(EQ);
        self.bytes(&[0xbe]);
        self.imm(reg.map_or(0, |r| u32::from(r) + 1));
        self.bytes(&[0xba]);
        self.imm(if reg.is_some() { 3 } else { 2 });
        self.call((&raw const boa_return_cached).addr());
        self.bytes(&[0x85, 0xc0]);
        let miss = self.rel(EQ);
        self.count(9);
        if super::super::STATS.get().is_some() {
            self.bytes(&[0x83, 0xf8, 2]);
            let typed = self.rel(NE);
            self.count(10);
            self.bind(typed);
        }
        self.bytes(&[0x31, 0xd2, 0xc3]); // normal native return
        self.bind(ordinary);
        self.bind(miss);
    }

    pub(super) fn unwind(&mut self) {
        for from in std::mem::take(&mut self.unwinds) {
            self.bind(from);
        }
        self.bytes(&[0x41, 0x83, 0x7c, 0x24, NESTING, 0]);
        let root = self.rel(EQ);
        self.bytes(&[0xba, 1, 0, 0, 0, 0xc3]); // propagate eax = uncharged pc
        self.bind(root);
    }
}

impl Asm {
    // Collect adjacent pushes that cannot throw, evaluate code or poll
    // between operands. A leading lexical lookup has already succeeded
    // and points at a rooted binding in rax. Each original opcode keeps
    // its own entry for jumps, interrupts and cold continuations.
    pub(super) fn push_group(&mut self, code: &CodeBlock, binding: Option<bool>) -> bool {
        use super::O;
        if self.pc < self.grouped_until {
            return false;
        }
        let bytes = &code.bytecode.bytes;
        let mut cursor = self.pc + if binding.is_some() { 3 } else { 0 };
        let mut steps = u8::from(binding.is_some());
        let mut regs = arrayvec::ArrayVec::<(u8, bool), 12>::new();
        while steps < 6 {
            let Some(&op) = bytes.get(cursor) else { break };
            let (n, take) = match O::decode(op) {
                O::PushRegisterPair => (2, false),
                O::TakeCallTarget => (2, true),
                O::PushFromRegister => (1, false),
                O::TakeToStack => (1, true),
                _ => break,
            };
            let Some(fields) = bytes.get(cursor + 1..cursor + 1 + n) else {
                break;
            };
            if fields
                .iter()
                .any(|&r| r >= 254 || u32::from(r) >= code.register_count)
            {
                break;
            }
            for &reg in fields {
                regs.push((reg, take));
            }
            steps += 1;
            cursor += n + 1;
        }
        if steps < 2 {
            return false;
        }
        self.grouped_until = cursor;
        const LEN: u8 = offset_of!(State, len) as u8;
        const CAP: u8 = offset_of!(State, cap) as u8;
        let count = regs.len() as u8 + binding.map_or(0, |pair| 1 + u8::from(pair));
        // Leave the first instruction to its ordinary helper on any
        // failed precondition. The following instructions then see the
        // unmodified source registers and normal poll checks.
        self.bytes(&[0x31, 0xdb, 0x41, 0x83, 0xfe, steps]); // xor ebx,ebx; cmp r14d,steps
        self.exit(0x82);
        if binding.is_some() {
            self.bytes(&[0x48, 0x89, 0xc6]);
        }
        self.bytes(&[
            0x49, 0x8b, 0x44, 0x24, LEN, 0x48, 0x8d, 0x50, count, 0x49, 0x3b, 0x54, 0x24, CAP,
        ]);
        self.exit(0x87);
        // rbx is callee-saved and holds the start of the vacant suffix.
        // No call here can reallocate the value stack or run JS.
        self.bytes(&[0x49, 0x8b, 0x1c, 0x24, 0x48, 0x8d, 0x1c, 0xc3]);
        let mut offset = 0;
        if let Some(pair) = binding {
            if pair {
                self.bytes(&[0x48, 0xb8]);
                self.wide(NULL | 1);
                self.bytes(&[0x48, 0x89, 0x03]);
                offset = 8;
            }
            self.bytes(&[0x48, 0x8d, 0x7b, offset]);
            self.call((&raw const boa_init_value).addr());
            offset += 8;
        }
        for (reg, take) in regs {
            self.reg_addr(reg, false);
            if take {
                self.bytes(&[0x48, 0x8b, 0x0e, 0x48, 0xb8]);
                self.wide(NULL | 1);
                self.bytes(&[0x48, 0x89, 0x06, 0x48, 0x89, 0x4b, offset]);
            } else {
                self.bytes(&[0x48, 0x8d, 0x7b, offset]);
                self.call((&raw const boa_init_value).addr());
            }
            offset += 8;
        }
        debug_assert_eq!(offset, count * 8);
        self.bytes(&[
            0x31, 0xdb, 0x49, 0x83, 0x44, 0x24, LEN, count, 0x41, 0x83, 0xee, steps,
        ]);
        self.branch(0, cursor);
        true
    }

    // The only slow case is stack growth. Check the whole group before
    // moving any owner. The typed copy stub may clobber volatile registers.
    pub(super) fn push_regs(&mut self, regs: &[u8], take: bool) {
        const LEN: u8 = offset_of!(State, len) as u8;
        const CAP: u8 = offset_of!(State, cap) as u8;
        self.bytes(&[0x31, 0xdb, 0x49, 0x8b, 0x44, 0x24, LEN]); // rax = old len
        self.bytes(&[
            0x48,
            0x8d,
            0x50,
            regs.len() as u8,
            0x49,
            0x3b,
            0x54,
            0x24,
            CAP,
        ]);
        self.exit(0x87);
        for (i, &r) in regs.iter().enumerate() {
            if i != 0 {
                self.bytes(&[0x49, 0x8b, 0x44, 0x24, LEN]);
            }
            self.bytes(&[0x49, 0x8b, 0x14, 0x24, 0x48, 0x8d, 0x3c, 0xc2]); // rdi=base+8*len
            self.reg_addr(r, false);
            if take {
                self.bytes(&[0x48, 0xb8]);
                self.wide(NULL | 1);
                self.bytes(&[0x48, 0x8b, 0x0e, 0x48, 0x89, 0x06, 0x48, 0x89, 0x0f]);
            } else {
                self.call((&raw const boa_init_value).addr());
            }
            self.bytes(&[0x49, 0xff, 0x44, 0x24, LEN]);
        }
        self.bytes(super::DEC);
    }

    // rax points to a live, initialized lexical binding. No allocation
    // is needed if the stack has capacity. Leave the typed path the entire
    // operation on overflow. Publish the new length only after the copy.
    pub(super) fn push_lexical(&mut self, pair: bool) {
        const LEN: u8 = offset_of!(State, len) as u8;
        const CAP: u8 = offset_of!(State, cap) as u8;
        let count = 1 + u8::from(pair);
        self.bytes(&[0x48, 0x89, 0xc6, 0x49, 0x8b, 0x44, 0x24, LEN]);
        self.bytes(&[0x48, 0x8d, 0x50, count, 0x49, 0x3b, 0x54, 0x24, CAP]);
        self.exit(0x87);
        self.bytes(&[0x49, 0x8b, 0x14, 0x24, 0x48, 0x8d, 0x3c, 0xc2]);
        if pair {
            self.bytes(&[0x48, 0xb8]);
            self.wide(NULL | 1);
            self.bytes(&[0x48, 0x89, 0x07, 0x48, 0x83, 0xc7, 8]);
        }
        self.call((&raw const boa_init_value).addr());
        self.bytes(&[0x49, 0x83, 0x44, 0x24, LEN, count]);
        self.bytes(super::DEC);
    }

    pub(super) fn pop_reg(&mut self, dst: Option<u8>, regs: u32) {
        const LEN: u8 = offset_of!(State, len) as u8;
        self.bytes(&[
            0x49, 0x8b, 0x44, 0x24, LEN, 0x49, 0x8b, 0x14, 0x24, 0x48, 0x8d, 0x34, 0xc2,
        ]);
        self.bytes(&[0x49, 0x8d, 0x8d]);
        self.imm(regs * 8);
        self.bytes(&[0x48, 0x39, 0xce]); // rsi <= end of registers?
        self.exit(0x86);
        if let Some(dst) = dst {
            self.reg_addr(dst, true);
        } else {
            self.bytes(&[0x48, 0x8d, 0x7e, 0xf8]); // rdi = top slot
        }
        self.release_dst();
        if dst.is_some() {
            self.bytes(&[0x48, 0x8b, 0x46, 0xf8, 0x48, 0x89, 0x07]);
        }
        self.bytes(&[0x49, 0xff, 0x4c, 0x24, LEN]);
        self.bytes(super::DEC);
    }

    // rdi = old destination. Preserve rax and rsi for the following
    // move. Once a count changes there are no more guards.
    pub(super) fn release_dst(&mut self) {
        self.bytes(&[0x0f, 0xb7, 0x57, 6, 0x81, 0xea, 0xfc, 0x7f, 0, 0]);
        let object = self.rel(EQ);
        self.bytes(&[0x83, 0xfa, 3]);
        let plain = self.rel(0x87);
        self.bytes(&[0x83, 0xfa, 1]);
        self.exit(NE);
        self.bytes(&[0x48, 0x8b, 0x0f, 0x48, 0xc1, 0xe1, 16, 0x48, 0xc1, 0xe9, 16]);
        self.bytes(&[0x80, 0x79, STRING_KIND as u8, 2]);
        let immortal = self.rel(0x87);
        self.exit(EQ);
        self.bytes(&[0x48, 0x83, 0x79, STRING_COUNT as u8, 1]);
        self.exit(0x86);
        self.bytes(&[0x48, 0xff, 0x49, STRING_COUNT as u8]);
        let done = self.rel(0);
        self.bind(object);
        self.bytes(&[0x48, 0x8b, 0x0f]);
        self.release_object();
        self.bind(plain);
        self.bind(immortal);
        self.bind(done);
    }
}
