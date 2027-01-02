//! Register operations with restartable guards. Only the final store or
//! branch consumes fuel. An ownership transfer cannot fail halfway through.
use super::super::direct::{Activation, Run};
use super::{Asm, DEC, EQ, INT, NE, NULL, O, inline, transfer};
use std::mem::offset_of;

type State = Run<'static>;

impl Asm {
    pub(super) fn pointer(&mut self, reg: u8) {
        self.bytes(&[0x49, 0x8b, 0x85]);
        self.imm(u32::from(reg) * 8);
        self.bytes(&[0x48, 0xc1, 0xe0, 16, 0x48, 0xc1, 0xe8, 16]);
    }

    // Annex B only considers callable objects for [[IsHTMLDDA]].
    // Leave their special cases (including document.all proxies) to Boa.
    // Preserve edx, which holds the original tag.
    pub(super) fn guard_dda(&mut self, reg: u8) {
        if cfg!(feature = "annex-b") {
            self.bytes(&[0x81, 0xfa, 0xfc, 0x7f, 0, 0]);
            let other = self.rel(NE);
            self.non_callable(reg);
            self.bind(other);
        }
    }

    pub(super) fn non_callable(&mut self, reg: u8) {
        use crate::object::internal_methods::{InternalObjectMethods, ORDINARY_VTABLE};
        self.pointer(reg);
        self.bytes(&[0x48, 0x8b, 0x40, inline::VTABLE as u8, 0x48, 0xb9]);
        self.wide(ORDINARY_VTABLE.__call__ as usize as u64);
        self.bytes(&[0x48, 0x39, 0x88]);
        self.imm(offset_of!(InternalObjectMethods, __call__) as u32);
        self.exit(NE);
    }

    // Return equality in ZF. Identical NaN payloads are still unequal.
    // Distinct floats may be opposite zeroes, and one operand may be
    // a boxed i32 while the other is the same number stored as f64.
    pub(super) fn compare_values(&mut self, a: u8, b: u8, loose: bool) {
        self.bytes(&[0x49, 0x8b, 0x85]);
        self.imm(u32::from(a) * 8);
        self.bytes(&[0x49, 0x3b, 0x85]);
        self.imm(u32::from(b) * 8);
        let distinct = self.rel(NE);
        self.bytes(&[0x48, 0xb9]);
        self.wide(f64::NAN.to_bits());
        self.bytes(&[0x48, 0x39, 0xc8]);
        self.exit(EQ);
        self.bytes(&[0x31, 0xc0]);
        let equal = self.rel(0);
        self.bind(distinct);
        self.tag(a);
        self.bytes(&[0x41, 0x0f, 0xb7, 0x8d]);
        self.imm(u32::from(b) * 8 + 6);
        self.bytes(&[0x39, 0xca]); // cmp edx,ecx
        let same_tag = self.rel(EQ);
        let mut different = Vec::new();
        if loose {
            // Only nullish mixed comparisons can skip ToPrimitive.
            self.bytes(&[0x81, 0xfa, 0xfb, 0x7f, 0, 0]);
            let left = self.rel(EQ);
            self.bytes(&[0x81, 0xf9, 0xfb, 0x7f, 0, 0]);
            self.exit(NE);
            self.guard_dda(a);
            different.push(self.rel(0));
            self.bind(left);
            self.bytes(&[0x89, 0xca]);
            self.guard_dda(b);
            different.push(self.rel(0));
        } else {
            // With either tag in bool..=bigint, unequal tags imply
            // different ECMAScript types.
            for (sub, cmp) in [(0xea, 0xfa), (0xe9, 0xf9)] {
                self.bytes(&[0x81, sub, 0xfa, 0x7f, 0, 0, 0x83, cmp, 5]);
                different.push(self.rel(0x86));
            }
            self.exit(0);
        }
        self.bind(same_tag);
        self.bytes(&[0x81, 0xea, 0xf9, 0x7f, 0, 0, 0x83, 0xfa, 5]);
        self.exit(0x87); // double or bigint
        if loose {
            self.bytes(&[0x83, 0xfa, 2]); // different nullish payloads
        }
        let null_pair = loose.then(|| self.rel(EQ));
        self.bytes(&[0x83, 0xfa, 4]);
        different.push(self.rel(NE));
        self.pointer(a);
        self.bytes(&[0x48, 0x8b, 0x48, transfer::STRING_LEN as u8]);
        self.pointer(b);
        self.bytes(&[0x48, 0x3b, 0x48, transfer::STRING_LEN as u8]);
        different.push(self.rel(NE));
        // Equal-length handles often point at distinct allocations. No
        // coercion or VM exit is needed after validating both string tags.
        extern "C" fn string_diff(a: &crate::JsValue, b: &crate::JsValue) -> u32 {
            u32::from(!a.strict_equals(b))
        }
        self.reg_addr(a, true);
        self.reg_addr(b, false);
        self.call(string_diff as *const () as usize);
        self.bytes(&[0x85, 0xc0]);
        let compared = self.rel(0);
        for label in different {
            self.bind(label);
        }
        self.bytes(&[0x0c, 1]); // or al,1 clears ZF
        self.bind(equal);
        self.bind(compared);
        if let Some(null) = null_pair {
            self.bind(null);
        }
    }

    pub(super) fn string_length(&mut self, dst: u8, base: u8) -> usize {
        self.tag(base);
        self.bytes(&[0x81, 0xfa, 0xfd, 0x7f, 0, 0]);
        let object = self.rel(NE);
        self.pointer(base);
        self.bytes(&[0x48, 0x8b, 0x40, transfer::STRING_LEN as u8, 0x48, 0x3d]);
        self.imm(i32::MAX as u32);
        self.exit(0x87);
        self.box_int(INT);
        self.store(dst, false);
        let done = self.rel(0);
        self.bind(object);
        done
    }

    pub(super) fn bitwise(&mut self, dst: u8, src: u8, op: O, k: u32) -> Option<()> {
        self.int(src);
        self.lhs(src);
        match op {
            O::BitAnd | O::BitOr | O::BitXor => {
                self.bytes(&[match op {
                    O::BitAnd => 0x25,
                    O::BitOr => 0x0d,
                    _ => 0x35,
                }]);
                self.imm(k);
            }
            O::ShiftLeft | O::ShiftRight | O::UnsignedShiftRight => {
                self.bytes(&[
                    0xc1,
                    match op {
                        O::ShiftLeft => 0xe0,
                        O::ShiftRight => 0xf8,
                        _ => 0xe8,
                    },
                    k as u8,
                ]);
                if op == O::UnsignedShiftRight && k & 31 == 0 {
                    self.bytes(&[0x85, 0xc0]);
                    self.exit(0x88);
                }
            }
            _ => return None,
        }
        self.box_int(INT);
        self.store(dst, dst == src);
        Some(())
    }

    // Compute the top deferred activation address in rax. The caller
    // handles depth zero separately via the materialized frame view.
    pub(super) fn activation(&mut self) -> usize {
        self.bytes(&[0x41, 0x8b, 0x84, 0x24]);
        self.imm(transfer::DEPTH as u32);
        self.bytes(&[0x85, 0xc0]);
        let root = self.rel(EQ);
        self.bytes(&[0x48, 0xc1, 0xe0, 6, 0x49, 0x8d, 0x84, 0x04]);
        self.imm((transfer::FIRST - size_of::<Activation>()) as u32);
        root
    }

    // ecx = fp, edx = argc. Reused parameters have rp == fp+2.
    fn frame_base(&mut self, argument: bool) {
        let root = self.activation();
        self.bytes(&[0x8b, 0x48, offset_of!(Activation, fp) as u8]);
        if argument {
            self.bytes(&[
                0x8b,
                0x50,
                offset_of!(Activation, rp) as u8,
                0x29,
                0xca,
                0x83,
                0xea,
                2,
            ]);
        }
        let done = self.rel(0);
        self.bind(root);
        self.bytes(&[0x41, 0x8b, 0x4c, 0x24, offset_of!(State, root_fp) as u8]);
        if argument {
            self.bytes(&[
                0x41,
                0x8b,
                0x54,
                0x24,
                offset_of!(State, root_argc) as u8,
                0x83,
                0xfa,
                0xff,
            ]);
            self.exit(EQ);
        } else {
            self.bytes(&[
                0x41,
                0x80,
                0x7c,
                0x24,
                offset_of!(State, root_this) as u8,
                0,
            ]);
            self.exit(EQ);
        }
        self.bind(done);
        self.bytes(&[0x49, 0x8b, 0x34, 0x24, 0x48, 0x8d, 0x34, 0xce]);
    }

    pub(super) fn load_this(&mut self, dst: u8) {
        self.frame_base(false);
        self.reg_addr(dst, true);
        self.copy();
        self.bytes(DEC);
    }

    // Positional parameters are initialized once. Check *all* destinations
    // before taking any owner. Constructor frames and live destinations
    // use the typed transfer.
    pub(super) fn plain_arguments(&mut self, index: u8, dst: &[u8]) {
        self.frame_base(true);
        self.bytes(&[0x48, 0xb8]);
        self.wide(NULL | 1);
        for reg in dst {
            self.bytes(&[0x49, 0x39, 0x85]);
            self.imm(u32::from(*reg) * 8);
            self.exit(NE);
        }
        // Omitted trailing positions already contain undefined. Check
        // the count between copies, with no further possible side exit.
        let mut partial = Vec::new();
        for (i, &reg) in dst.iter().enumerate() {
            self.bytes(&[0x81, 0xfa]);
            self.imm(u32::from(index) + i as u32);
            partial.push(self.rel(0x86));
            let offset = (u32::from(index) + i as u32 + 2) * 8;
            self.bytes(&[0x48, 0x8b, 0x8e]);
            self.imm(offset);
            self.bytes(&[0x48, 0x89, 0x86]);
            self.imm(offset);
            self.bytes(&[0x49, 0x89, 0x8d]);
            self.imm(u32::from(reg) * 8);
        }
        for branch in partial {
            self.bind(branch);
        }
        self.bytes(DEC);
    }

    pub(super) fn arguments_length(&mut self, dst: u8, object: u8) {
        // The untouched local is undefined. After materialization even
        // length can be an accessor and must use normal property lookup.
        self.bytes(&[0x48, 0xb8]);
        self.wide(NULL | 1);
        self.bytes(&[0x49, 0x39, 0x85]);
        self.imm(u32::from(object) * 8);
        self.exit(NE);
        self.frame_base(true);
        self.bytes(&[0x89, 0xd0, 0x85, 0xc0]);
        self.exit(0x88);
        self.box_int(INT);
        self.store(dst, false);
    }

    pub(super) fn copy_argument(&mut self, index: u8, dst: u8) {
        self.frame_base(true);
        self.bytes(&[0x81, 0xfa]);
        self.imm(u32::from(index));
        let absent = self.rel(0x86);
        self.reg_addr(dst, true);
        self.bytes(&[0x48, 0x81, 0xc6]);
        self.imm(8 * (u32::from(index) + 2));
        self.copy();
        self.bytes(DEC);
        let done = self.rel(0);
        self.bind(absent);
        self.constant(dst, NULL | 1);
        self.bind(done);
    }

    pub(super) fn argument(&mut self, index: u8, dst: u8) {
        // Check the destination first. On a miss the typed helper still
        // owns the argument. No clone is required on the move path.
        self.frame_base(true);
        self.bytes(&[0x41, 0x89, 0xd1]); // r9d = argc
        self.reg_addr(dst, true);
        self.release_dst();
        self.bytes(&[0x48, 0xb8]);
        self.wide(NULL | 1);
        self.bytes(&[0x41, 0x81, 0xf9]);
        self.imm(u32::from(index));
        let absent = self.rel(0x86);
        self.bytes(&[0x48, 0x8b, 0x8e]);
        self.imm((u32::from(index) + 2) * 8);
        self.bytes(&[0x48, 0x89, 0x86]);
        self.imm((u32::from(index) + 2) * 8);
        self.bytes(&[0x48, 0x89, 0xc8]);
        self.bind(absent);
        self.store(dst, true);
    }
}

impl Asm {
    pub(super) fn located(&mut self, op: O, id: u8, index: u32, slot: u32, reg: u8) {
        let write = op == O::SetNameByLocator;
        let root = self.activation();
        // Keep a single unobserved locator on either entry path.
        // Run::publish flushes the root locator before any Rust transfer.
        // r10 survives binding_address, including all guard branches.
        self.bytes(&[0x4c, 0x8d, 0x50, offset_of!(Activation, locator) as u8]);
        let ready = self.rel(0);
        self.bind(root);
        self.bytes(&[
            0x4d,
            0x8d,
            0x54,
            0x24,
            offset_of!(State, root_locator) as u8,
        ]);
        self.bind(ready);
        self.bytes(&[0x41, 0x81, 0x3a]);
        self.imm(if write { u32::from(id) + 1 } else { 0 });
        self.exit(NE);
        self.binding_address(index, slot);
        self.bytes(&[0x41, 0xc7, 0x02]);
        self.imm(if write { 0 } else { u32::from(id) + 1 });
        if op != O::GetLocator {
            self.bytes(&[0x48, 0x89, if write { 0xc7 } else { 0xc6 }]);
            self.reg_addr(reg, !write);
            self.copy();
        }
        self.bytes(DEC);
    }
}
