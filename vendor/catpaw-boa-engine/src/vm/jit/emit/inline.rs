//! Native loads and stores. The receiver and all source registers remain
//! rooted until the last guard passes. No loan survives a call or a poll.
use super::{Asm, DEC, EQ, INT, NE, helpers};
use crate::{
    JsValue,
    builtins::array::ARRAY_EXOTIC_INTERNAL_METHODS,
    object::{
        ErasedObject, ErasedVTableObject, IndexedProperties, ObjectStorage, PropertyMap,
        internal_methods::ORDINARY_VTABLE,
        shape::{Shape, SharedShape, slot::SlotAttributes},
    },
    vm::InlineCache,
};
use boa_gc::{GcBox, GcRefCell};
use std::mem::offset_of;

// Rust's repr(C,u8) enums are a tag and an aligned payload union.
// repr(u8) storage has the tag as the first field of each C variant.
#[repr(C)]
struct Tagged {
    tag: u8,
    ptr: usize,
}
#[repr(C)]
struct Inline {
    tag: u8,
    len: u8,
    slots: [JsValue; 4],
}
// The locked thin-vec crate uses a repr(C) pointer to this header,
// followed by aligned elements. No Gecko ABI or ZSTs in these paths.
#[repr(C)]
struct Header {
    len: usize,
    cap: usize,
}
pub(super) const PTR: usize = offset_of!(Tagged, ptr);
pub(super) const DATA: usize = size_of::<Header>();
const COUNT: usize = GcBox::<ErasedVTableObject>::COUNT_OFFSET;
const BASE: usize = GcBox::<ErasedVTableObject>::VALUE_OFFSET;
pub(super) const VTABLE: usize = BASE + offset_of!(ErasedVTableObject, vtable);
const CELL: usize = BASE + offset_of!(ErasedVTableObject, object);
pub(super) const BORROW: usize = CELL + GcRefCell::<ErasedObject>::BORROW_OFFSET;
pub(super) const OBJ: usize = CELL + GcRefCell::<ErasedObject>::VALUE_OFFSET;
const PROP: usize = OBJ + offset_of!(ErasedObject, properties);
pub(super) const SHAPE: usize = PROP + offset_of!(PropertyMap, shape);
pub(super) const SLOTS: usize = PROP + offset_of!(PropertyMap, storage);
pub(super) const INDEX: usize = PROP + offset_of!(PropertyMap, indexed_properties);
const EXTENSIBLE: usize = OBJ + offset_of!(ErasedObject, extensible);
const _: () = {
    assert!(size_of::<Tagged>() == size_of::<Shape>());
    assert!(size_of::<Tagged>() == size_of::<IndexedProperties>());
    assert!(size_of::<SharedShape>() == size_of::<usize>());
    assert!(size_of::<Inline>() == size_of::<ObjectStorage>());
    assert!(size_of::<thin_vec::ThinVec<JsValue>>() == size_of::<usize>());
    assert!(size_of::<GcBox<ErasedVTableObject>>() == 120);
    assert!(COUNT == 0 && offset_of!(Header, len) == 0);
    assert!(SharedShape::ID_OFFSET < 128 && EXTENSIBLE < 128 && VTABLE < 128);
    assert!(SLOTS + offset_of!(Inline, slots) < 128 && SHAPE + PTR < 128 && INDEX + PTR < 128);
};

impl Asm {
    // r8 = untagged object. Checking the internal-methods table is
    // essential since host objects and proxies may share a shape.
    fn load_object(&mut self, r: u8) {
        self.tag(r);
        self.bytes(&[0x81, 0xfa, 0xfc, 0x7f, 0, 0]);
        self.exit(NE);
        self.bytes(&[0x4d, 0x8b, 0x85]);
        self.reg_disp(r, 0);
        self.bytes(&[0x49, 0xc1, 0xe0, 16, 0x49, 0xc1, 0xe8, 16]); // shl/shr r8
        self.bytes(&[0x49, 0x83, 0x78, BORROW as u8, 0]); // no outstanding loan
        self.exit(NE);
        self.bytes(&[
            0x41,
            0x80,
            0x78,
            (OBJ + offset_of!(ErasedObject, pending_intrinsic)) as u8,
            0,
        ]);
        self.exit(NE);
    }

    fn receiver(&mut self, r: u8, array: bool) {
        self.load_object(r);
        self.bytes(&[0x48, 0xb8]);
        let methods = if array {
            &ARRAY_EXOTIC_INTERNAL_METHODS
        } else {
            &ORDINARY_VTABLE
        };
        self.wide(std::ptr::from_ref(methods).addr() as u64);
        self.bytes(&[0x49, 0x39, 0x40, VTABLE as u8]);
        self.exit(NE);
    }

    // Slot zero is always length for arrays. A mapped arguments object
    // also starts with an ordinary length slot, but it is configurable.
    // Check both the payload and the current realm's exact initial layout
    // so deletion, redefinition and exotic receivers fall back normally.
    fn length_receiver(&mut self, r: u8) {
        use super::super::direct::Run;
        use crate::{builtins::function::arguments::MappedArguments, object::VTableObject};
        const MAP: usize = offset_of!(Run<'static>, mapped_layout);
        const {
            assert!(MAP < 128);
        }
        self.load_object(r);
        self.bytes(&[0x48, 0xb8]);
        self.wide(std::ptr::from_ref(&ARRAY_EXOTIC_INTERNAL_METHODS).addr() as u64);
        self.bytes(&[0x49, 0x39, 0x40, VTABLE as u8]);
        let array = self.rel(EQ);
        let (offset, vt) = GcBox::<VTableObject<MappedArguments>>::native_vtable();
        self.bytes(&[0x48, 0xb8]);
        self.wide(vt as u64);
        self.bytes(&[0x49, 0x39, 0x40, offset as u8]);
        self.exit(NE);
        self.bytes(&[0x41, 0x80, 0x78, SHAPE as u8, 1]);
        self.exit(NE);
        self.bytes(&[
            0x49,
            0x8b,
            0x40,
            (SHAPE + PTR) as u8,
            0x8b,
            0x48,
            SharedShape::ID_OFFSET as u8,
        ]);
        self.bytes(&[0x85, 0xc9]);
        self.exit(EQ);
        self.bytes(&[0x41, 0x3b, 0x4c, 0x24, MAP as u8]);
        self.exit(NE);
        self.bind(array);
    }

    pub(super) fn reg_addr(&mut self, r: u8, dst: bool) {
        self.bytes(&[0x49, 0x8d, if dst { 0xbd } else { 0xb5 }]);
        self.reg_disp(r, 0);
    }

    // Shared native leaf. Last-owner string drops, slices, symbols,
    // bigints and saturated counts still need typed Rust assignment.
    pub(super) fn copy(&mut self) {
        self.call(super::transfer::copy_address());
    }

    // rcx holds a tagged, live object. Clearing its tag and dropping
    // the owning edge cannot clear the high weak-observer bit.
    pub(super) fn release_object(&mut self) {
        self.bytes(&[0x48, 0xc1, 0xe1, 16, 0x48, 0xc1, 0xe9, 16, 0xff, 0x09]); // dec dword [rcx]
    }

    pub(super) fn count(&mut self, index: usize) {
        if super::super::STATS.get().is_some() {
            // Code blocks are thread confined. The TLS cells have no Drop.
            self.bytes(&[0x49, 0xbb]);
            self.wide(super::super::COUNTS.with(|v| v[index].as_ptr().addr() as u64));
            self.bytes(&[0x49, 0xff, 0x03]); // inc qword [r11]
        }
    }

    // r8 = object, edx = slot. rsi/rdi are source/destination.
    fn slot(&mut self, write: bool) {
        self.bytes(&[0x41, 0x80, 0x78, SLOTS as u8, 0]);
        let heap = self.rel(NE);
        self.bytes(&[
            0x41,
            0x0f,
            0xb6,
            0x40,
            (SLOTS + offset_of!(Inline, len)) as u8,
            0x39,
            0xc2,
        ]);
        self.exit(0x83); // jae
        self.bytes(&[
            0x49,
            0x8d,
            if write { 0x7c } else { 0x74 },
            0xd0,
            (SLOTS + offset_of!(Inline, slots)) as u8,
        ]);
        let done = self.rel(0);
        self.bind(heap);
        self.bytes(&[0x49, 0x8b, 0x40, (SLOTS + PTR) as u8, 0x48, 0x3b, 0x10]);
        self.exit(0x83);
        self.bytes(&[
            0x48,
            0x8d,
            if write { 0x7c } else { 0x74 },
            0xd0,
            DATA as u8,
        ]);
        self.bind(done);
    }

    pub(super) fn test_property(&mut self, site: &InlineCache, base: u8, missing: usize) {
        self.named_address(site, base, false, false, false, Some(missing));
        self.bytes(&[0x48, 0x89, 0xf7]);
        self.test_borrowed();
    }

    // rdi points to the value in the rooted receiver or binding.
    // ToBoolean cannot invoke script. Preserve DDA and BigInt rules.
    pub(super) fn test_borrowed(&mut self) {
        extern "C" fn truth(value: &JsValue) -> u32 {
            u32::from(value.to_boolean())
        }
        self.call(truth as *const () as usize);
        self.bytes(&[0x85, 0xc0]);
    }

    pub(super) fn named(
        &mut self,
        site: &InlineCache,
        reg: u8,
        base: u8,
        op: super::O,
        missing: Option<usize>,
    ) {
        self.count(0);
        let define = op == super::O::DefineOwnPropertyByName;
        let write = define || op == super::O::SetPropertyByName;
        self.named_address(
            site,
            base,
            write,
            op == super::O::GetLengthProperty,
            define,
            missing,
        );
        self.reg_addr(reg, !write);
        self.copy();
        self.count(1);
        self.bytes(DEC);
    }

    // Read guards leave the live source in rsi. Write guards preserve
    // rsi, including across an in-place append. Neither probe calls out.
    // If the two objects alias, a transition cannot relocate the slots.
    pub(super) fn copy_named(&mut self, src: u8, dst: u8, read: &InlineCache, write: &InlineCache) {
        self.named_address(
            read,
            src,
            false,
            read.name == boa_string::StaticJsStrings::LENGTH,
            false,
            None,
        );
        self.named_address(write, dst, true, false, false, None);
        self.copy();
        self.bytes(DEC);
    }

    fn named_address(
        &mut self,
        site: &InlineCache,
        base: u8,
        write: bool,
        length: bool,
        define: bool,
        missing: Option<usize>,
    ) {
        // Array length is slot zero. Array-like records (including
        // objects with a user-defined length) use the ordinary data PIC.
        if length {
            let guards = self.exits.len();
            self.length_receiver(base);
            self.bytes(&[0x31, 0xd2]);
            self.slot(false);
            let hit = self.rel(0);
            for (pos, _) in self.exits.split_off(guards) {
                self.bind(pos);
            }
            self.named_address(site, base, false, false, false, None);
            self.bind(hit);
            return;
        }
        if missing.is_some() {
            // Arrays use ordinary lookup for named data properties.
            // The cache excludes numeric indices and accessors.
            self.load_object(base);
            self.bytes(&[0x48, 0xb8]);
            self.wide(std::ptr::from_ref(&ORDINARY_VTABLE).addr() as u64);
            self.bytes(&[0x49, 0x39, 0x40, VTABLE as u8]);
            let ordinary = self.rel(EQ);
            self.bytes(&[0x48, 0xb8]);
            self.wide(std::ptr::from_ref(&ARRAY_EXOTIC_INTERNAL_METHODS).addr() as u64);
            self.bytes(&[0x49, 0x39, 0x40, VTABLE as u8]);
            self.exit(NE);
            self.bind(ordinary);
        } else {
            self.receiver(base, false);
        }
        let mut appended = None;
        {
            self.bytes(&[0x41, 0x80, 0x78, SHAPE as u8, 1]); // Shared
            self.exit(NE);
            self.bytes(&[
                0x49,
                0x8b,
                0x40,
                (SHAPE + PTR) as u8,
                0x8b,
                0x48,
                SharedShape::ID_OFFSET as u8,
            ]);
            self.bytes(&[0x85, 0xc9]); // never match unissued layout 0
            self.exit(EQ);
            if write {
                self.bytes(&[0x49, 0xb9]);
                self.wide(site.native_transition().addr() as u64);
                self.bytes(&[0x41, 0x39, 0x09]); // cmp [r9], ecx
                if define {
                    self.exit(NE);
                    self.transition(true);
                    return;
                }
                let other = self.rel(NE);
                self.transition(false);
                appended = Some(self.rel(0));
                self.bind(other);
            }
            self.bytes(&[0x49, 0xb9]);
            self.wide(site.native_slots().addr() as u64);
            // Keep the first hit straight-line except for a taken branch
            // over the secondary probes. Never embed a GC shape address.
            let mut found = [0; 3];
            for i in 0..4u8 {
                self.bytes(&[0x41, 0x8b, 0x51, 8 * i + 4, 0x41, 0x39, 0x49, 8 * i]);
                if i < 3 {
                    found[i as usize] = self.rel(EQ);
                } else if let Some(miss) = missing {
                    let hit = self.rel(EQ);
                    self.absent(miss);
                    appended = Some(self.rel(0));
                    self.bind(hit);
                } else {
                    self.exit(NE);
                }
            }
            for pos in found {
                self.bind(pos);
            }
            let reject = SlotAttributes::PROTOTYPE | SlotAttributes::GET | SlotAttributes::SET;
            self.bytes(&[0xf7, 0xc2, 0, 0, 0, reject.bits()]);
            self.exit(NE);
            if write {
                self.bytes(&[0xf7, 0xc2, 0, 0, 0, SlotAttributes::WRITABLE.bits()]);
                self.exit(EQ);
            }
            self.bytes(&[0x81, 0xe2, 0xff, 0xff, 0xff, 0]); // mask off attributes
        }
        self.slot(write);
        if let Some(label) = appended {
            self.bind(label);
        }
    }

    // Reached only after checking the ordinary methods, receiver borrow,
    // pending intrinsics and shared layout. Never bypass lazy globals.
    // r8 holds the allocation, ecx the shared layout. No call between
    // reading the prototype stamp and selecting the undefined value.
    fn absent(&mut self, miss: usize) {
        use super::super::{Missing, direct::Run};
        use crate::object::PROTOTYPE_EPOCH;
        self.bytes(&[
            0x4d,
            0x3b,
            0x44,
            0x24,
            offset_of!(Run<'static>, global_object) as u8,
        ]);
        self.exit(EQ);
        self.bytes(&[0x49, 0xb9]);
        self.wide(miss as u64);
        self.bytes(&[0x41, 0x39, 0x49, offset_of!(Missing, layouts) as u8]);
        let first = self.rel(EQ);
        self.bytes(&[0x41, 0x39, 0x49, offset_of!(Missing, layouts) as u8 + 4]);
        let second = self.rel(EQ);
        self.bytes(&[0x41, 0x39, 0x49, offset_of!(Missing, layouts) as u8 + 8]);
        let third = self.rel(EQ);
        self.bytes(&[0x41, 0x39, 0x49, offset_of!(Missing, layouts) as u8 + 12]);
        self.exit(NE);
        for hit in [first, second, third] {
            self.bind(hit);
        }
        self.bytes(&[0x48, 0xb8]);
        self.wide(PROTOTYPE_EPOCH.with(|epoch| epoch.as_ptr().addr() as u64));
        self.bytes(&[
            0x48,
            0x8b,
            0x00,
            0x49,
            0x39,
            0x41,
            offset_of!(Missing, epoch) as u8,
        ]);
        self.exit(NE);
        self.bytes(&[0x49, 0x8d, 0x71, offset_of!(Missing, empty) as u8]);
    }

    // r8 = receiver, rax = current shape, r9 = live transition feedback.
    // Layout zero never matches. A nonzero match owns a shared target.
    // Check all guards before changing a count, shape or storage length.
    fn transition(&mut self, define: bool) {
        use crate::{
            builtins::OrdinaryObject,
            object::{PROTOTYPE_EPOCH, VTableObject},
            vm::inline_cache::NativeAddition as Add,
        };
        let (off, _) = GcBox::<VTableObject<OrdinaryObject>>::native_vtable();
        self.bytes(&[0x4d, 0x8b, 0x51, offset_of!(Add, vtable) as u8]); // r10=allocation vtable
        self.bytes(&[0x4d, 0x39, 0x50, off as u8]);
        self.exit(NE);
        for (offset, expected) in [
            (EXTENSIBLE, 1),
            (OBJ + offset_of!(ErasedObject, watched), 0),
        ] {
            self.bytes(&[0x41, 0x80, 0x78, offset as u8, expected]);
            self.exit(NE);
        }
        if !define {
            self.bytes(&[0x49, 0xba]);
            self.wide(PROTOTYPE_EPOCH.with(|e| e.as_ptr().addr() as u64));
            self.bytes(&[
                0x4d,
                0x8b,
                0x12,
                0x4d,
                0x39,
                0x51,
                offset_of!(Add, epoch) as u8,
            ]);
            self.exit(NE);
        }
        self.bytes(&[0x41, 0x8b, 0x49, offset_of!(Add, slot) as u8]); // ecx=expected length
        self.bytes(&[
            0x4d,
            0x8b,
            0x49,
            offset_of!(Add, target) as u8,
            0x4d,
            0x8b,
            0x49,
            PTR as u8,
        ]);
        self.bytes(&[
            0x41, 0x8b, 0x11, 0xff, 0xc2, 0xf7, 0xc2, 0xff, 0xff, 0xff, 0x7f,
        ]);
        self.exit(EQ); // no carry into weak-observer bit
        self.bytes(&[0x41, 0x80, 0x78, SLOTS as u8, 0]);
        let heap = self.rel(NE);
        self.bytes(&[0x83, 0xf9, 4]);
        self.exit(0x83);
        self.bytes(&[0x41, 0x38, 0x48, (SLOTS + offset_of!(Inline, len)) as u8]);
        self.exit(NE);
        self.bytes(&[
            0x49,
            0x8d,
            0x7c,
            0xc8,
            (SLOTS + offset_of!(Inline, slots)) as u8,
        ]);
        self.bytes(&[0x41, 0xfe, 0x40, (SLOTS + offset_of!(Inline, len)) as u8]);
        let publish = self.rel(0);
        self.bind(heap);
        // A spill or growth goes to the typed path. An unused heap slot is
        // uninitialized, so install undefined before using the copy stub.
        self.bytes(&[0x4d, 0x8b, 0x50, (SLOTS + PTR) as u8, 0x49, 0x39, 0x0a]); // cmp [r10],rcx
        self.exit(NE);
        self.bytes(&[0x49, 0x3b, 0x4a, offset_of!(Header, cap) as u8]);
        self.exit(0x83); // len >= cap
        self.bytes(&[0x49, 0x8d, 0x7c, 0xca, DATA as u8, 0x48, 0xb9]);
        self.wide(super::NULL | 1);
        self.bytes(&[0x48, 0x89, 0x0f, 0x49, 0xff, 0x02]);
        self.bind(publish);
        self.bytes(&[
            0x41,
            0x89,
            0x11,
            0xff,
            0x08,
            0x4d,
            0x89,
            0x48,
            (SHAPE + PTR) as u8,
        ]);
        self.count(7);
    }

    pub(super) fn keyed_read(&mut self, dst: u8, key: u8, base: u8, site: usize) {
        use super::super::KeySlot;
        self.tag(key);
        self.bytes(&[0x81, 0xfa, 0xf9, 0x7f, 0, 0]);
        let integer = self.rel(EQ);
        self.receiver(base, false);
        self.bytes(&[0x41, 0x80, 0x78, SHAPE as u8, 1]);
        self.exit(NE);
        let slot = self.keys[site].as_ptr();
        self.bytes(&[0x49, 0xb9]);
        self.wide(slot.addr() as u64);
        // ecx = shared layout, rax = uncoerced key. The tag and
        // payload must both match. Numeric array indices bypass this IC.
        const {
            assert!(size_of::<KeySlot>() == 16);
        }
        self.bytes(&[
            0x49,
            0x8b,
            0x40,
            (SHAPE + PTR) as u8,
            0x8b,
            0x48,
            SharedShape::ID_OFFSET as u8,
            0x85,
            0xc9,
        ]);
        self.exit(EQ);
        self.bytes(&[0x49, 0x8b, 0x85]);
        self.reg_disp(key, 0);
        let mut hits = [0; 3];
        for way in 0..4 {
            let entry = (way * size_of::<KeySlot>()) as u8;
            self.bytes(&[0x49, 0x39, 0x41, entry + offset_of!(KeySlot, key) as u8]);
            let miss = self.rel(NE);
            self.bytes(&[0x41, 0x8b, 0x51, entry + offset_of!(KeySlot, index) as u8]);
            self.bytes(&[0x41, 0x39, 0x49, entry + offset_of!(KeySlot, layout) as u8]);
            if way < 3 {
                hits[way] = self.rel(EQ);
                self.bind(miss);
            } else {
                // A key miss arrives here with ZF clear.
                self.bind(miss);
                self.exit(NE);
            }
        }
        for hit in hits {
            self.bind(hit);
        }
        self.slot(false);
        self.reg_addr(dst, true);
        self.copy();
        self.bytes(DEC);
        let done = self.rel(0);
        self.bind(integer);
        self.indexed(dst, key, base, false);
        self.bind(done);
    }

    pub(super) fn indexed(&mut self, reg: u8, key: u8, base: u8, write: bool) {
        self.count(2);
        self.int(key);
        self.receiver(base, true);
        if write {
            self.bytes(&[0x41, 0x80, 0x78, EXTENSIBLE as u8, 0]);
            self.exit(EQ);
        }
        self.rhs(key);
        self.bytes(&[0x85, 0xc9]);
        self.exit(0x88);
        self.bytes(&[0x41, 0x0f, 0xb6, 0x50, INDEX as u8, 0x83, 0xfa, 2]);
        self.exit(0x87); // sparse (including holes and descriptors)
        self.bytes(&[0x49, 0x8b, 0x40, (INDEX + PTR) as u8, 0x48, 0x3b, 0x08]);
        self.exit(0x83);
        self.bytes(&[0x85, 0xd2]);
        let boxed = self.rel(NE);
        if write {
            self.int(reg);
            self.bytes(&[0x41, 0x8b, 0x95]);
            self.reg_disp(reg, 0);
            self.bytes(&[0x89, 0x54, 0x88, DATA as u8]); // [rax+rcx*4+data] = edx
            self.bytes(DEC);
        } else {
            self.bytes(&[0x8b, 0x44, 0x88, DATA as u8]);
            self.box_int(INT);
            self.store(reg, reg == key);
        }
        let done = self.rel(0);
        self.bind(boxed);
        self.bytes(&[0x83, 0xfa, 2]);
        let element = self.rel(EQ);
        // Packed f64, no holes. A NaN must be canonicalized by Boa.
        if write {
            self.double(reg, false);
            self.bytes(&[0xf2, 0x0f, 0x11, 0x44, 0xc8, DATA as u8]);
            self.bytes(DEC);
        } else {
            self.bytes(&[
                0xf2, 0x0f, 0x10, 0x44, 0xc8, DATA as u8, 0x66, 0x0f, 0x2e, 0xc0,
            ]);
            self.exit(0x8a);
            self.bytes(&[0x66, 0x48, 0x0f, 0x7e, 0xc0]);
            self.store(reg, reg == key);
        }
        let float_done = self.rel(0);
        self.bind(element);
        self.bytes(&[
            0x48,
            0x8d,
            if write { 0x7c } else { 0x74 },
            0xc8,
            DATA as u8,
        ]);
        self.reg_addr(reg, !write);
        self.copy();
        self.bytes(DEC);
        self.bind(done);
        self.bind(float_done);
        self.count(3);
    }
}

// repr(u8) variants of Bindings. The init masks distinguish an actual
// undefined from the TDZ. A deleted eval binding also has its bit cleared.
#[repr(C)]
struct Pair {
    tag: u8,
    len: u8,
    init: u8,
    slots: [JsValue; 2],
}
#[repr(C)]
struct Packed {
    tag: u8,
    mask: u32,
    ptr: usize,
}
#[repr(C)]
struct Group {
    init: u8,
    slots: [JsValue; 8],
}

impl Asm {
    fn binding_cell(&mut self, index: u32) {
        use crate::environments::DeclarativeEnvironment as Env;
        const CELL: usize = offset_of!(Env, kind) + PTR;
        const BIND: usize = CELL + Env::BINDING_CELL.1;
        self.bytes(&[0x4c, 0x89, 0xf8]); // rax = r15, current declarative record
        let top = self.buf.len();
        self.bytes(&[0x48, 0x85, 0xc0]);
        self.exit(EQ);
        for flag in [offset_of!(Env, poisoned), offset_of!(Env, with)] {
            self.bytes(&[0x80, 0xb8]);
            self.imm(flag as u32);
            self.bytes(&[0]);
            self.exit(NE);
        }
        self.bytes(&[0x81, 0xb8]);
        self.imm(offset_of!(Env, index) as u32);
        self.imm(index);
        let found = self.rel(EQ);
        self.bytes(&[0x48, 0x8b, 0x80]);
        self.imm(offset_of!(Env, parent) as u32);
        let back = self.rel(0);
        self.patch(back, top);
        self.bind(found);
        // Lexical (0) and function (2) have a leading GcRefCell<Bindings>.
        self.bytes(&[0xf6, 0x80]);
        self.imm(offset_of!(Env, kind) as u32);
        self.bytes(&[1]);
        self.exit(NE);
        self.bytes(&[0x48, 0x83, 0xb8]);
        self.imm((CELL + Env::BINDING_CELL.0) as u32);
        self.bytes(&[0]);
        self.exit(NE);
        self.bytes(&[0x48, 0x05]);
        self.imm(BIND as u32);
    }

    // Invariant of Bindings::new and clear: an unset bit owns undefined.
    // DefVar only has to set that bit, even for a repeated declaration.
    // All range and borrow checks precede publishing the initialized bit.
    pub(super) fn initialize(&mut self, index: u32, slot: u32, src: Option<u8>) {
        self.binding_cell(index);
        self.bytes(&[0x80, 0x38, 1]);
        let pair = self.rel(NE);
        self.bytes(&[
            0x48,
            0x8b,
            0x78,
            offset_of!(Packed, ptr) as u8,
            0x48,
            0x83,
            0x3f,
            slot as u8,
        ]);
        self.exit(0x86);
        self.bytes(&[0x81, 0x48, offset_of!(Packed, mask) as u8]);
        self.imm(1 << slot);
        if src.is_some() {
            self.bytes(&[0x48, 0x81, 0xc7]);
            self.imm(DATA as u32 + slot * 8);
        }
        let ready = self.rel(0);
        self.bind(pair);
        if slot < 2 {
            self.bytes(&[0x80, 0x38, 0]);
            self.exit(NE);
            self.bytes(&[0x80, 0x78, offset_of!(Pair, len) as u8, slot as u8]);
            self.exit(0x86);
            self.bytes(&[0x80, 0x48, offset_of!(Pair, init) as u8, 1 << slot]);
            if src.is_some() {
                self.bytes(&[
                    0x48,
                    0x8d,
                    0x78,
                    offset_of!(Pair, slots) as u8 + slot as u8 * 8,
                ]);
            }
        } else {
            self.exit(0);
        }
        self.bind(ready);
        if let Some(r) = src {
            self.reg_addr(r, false);
            self.copy();
        }
        self.bytes(DEC);
    }

    pub(super) fn binding_address(&mut self, index: u32, slot: u32) {
        self.binding_cell(index);
        self.bytes(&[0x80, 0x38, 2]);
        let wide = self.rel(EQ);
        let mut ready = Vec::new();
        if slot < 32 {
            self.bytes(&[0x80, 0x38, 1]);
            let pair = self.rel(NE);
            self.bytes(&[0xf7, 0x40, offset_of!(Packed, mask) as u8]);
            self.imm(1 << slot);
            self.exit(EQ);
            self.bytes(&[0x48, 0x8b, 0x40, offset_of!(Packed, ptr) as u8, 0x48, 0x05]);
            self.imm(DATA as u32 + slot * 8);
            ready.push(self.rel(0));
            self.bind(pair);
            if slot < 2 {
                self.bytes(&[0xf6, 0x40, offset_of!(Pair, init) as u8, 1 << slot]);
                self.exit(EQ);
                self.bytes(&[
                    0x48,
                    0x83,
                    0xc0,
                    offset_of!(Pair, slots) as u8 + slot as u8 * 8,
                ]);
                ready.push(self.rel(0));
            } else {
                self.exit(0);
            }
        } else {
            self.exit(0);
        }
        self.bind(wide);
        self.bytes(&[
            0x48,
            0x8b,
            0x40,
            offset_of!(Packed, ptr) as u8,
            0x48,
            0x81,
            0x38,
        ]);
        self.imm(slot / 8);
        self.exit(0x86);
        let offset = DATA as u64 + u64::from(slot / 8) * size_of::<Group>() as u64;
        if offset >= i32::MAX as u64 - 80 {
            self.exit(0);
        }
        self.bytes(&[0xf6, 0x80]);
        self.imm(offset as u32);
        self.bytes(&[1 << (slot % 8)]);
        self.exit(EQ);
        self.bytes(&[0x48, 0x05]);
        self.imm((offset + offset_of!(Group, slots) as u64 + u64::from(slot % 8) * 8) as u32);
        for dest in ready {
            self.bind(dest);
        }
    }

    pub(super) fn binding(&mut self, index: u32, slot: u32, reg: u8, write: bool) {
        self.count(4);
        self.binding_address(index, slot);
        self.bytes(&[0x48, 0x89, if write { 0xc7 } else { 0xc6 }]);
        self.reg_addr(reg, !write);
        self.copy();
        self.count(5);
        self.bytes(DEC);
    }
}

impl Asm {
    // Fuse only complete push/argument/call/pop sequences. The caller
    // still owns every value and the callee cannot allocate, throw or
    // reenter. Thus no shadow frame or GC root is needed for this call.
    // All other JS calls retain the checked, stackless VM transfer.
    pub(super) fn scalar_call(&mut self, code: &crate::vm::CodeBlock, binding: u8) -> bool {
        use super::super::Tier;
        use crate::{
            builtins::function::OrdinaryFunction,
            object::{Object, VTableObject},
            vm::{CodeBlock, Opcode as O},
        };
        let Some(&[pair, a, b, call, 2, pop, dst]) =
            code.bytecode.bytes[self.pc + 3..].first_chunk::<7>()
        else {
            return false;
        };
        if pair != O::PushRegisterPair as u8
            || call != O::Call as u8
            || pop != O::PopIntoRegister as u8
            || [a, b, dst]
                .iter()
                .any(|&r| r >= 254 || u32::from(r) >= code.register_count)
        {
            return false;
        }
        let locator = &code.bindings[usize::from(binding)];
        let boa_ast::scope::BindingLocatorScope::Stack(index) = locator.scope() else {
            return false;
        };
        let guards = self.exits.len();
        self.bytes(&[0x85, 0xdb]); // ebx: checked stack and recursion room
        self.exit(EQ);
        self.bytes(&[
            0x41,
            0x83,
            0xfe,
            (crate::vm::leaf::MAX_LEAF_STEPS + 5) as u8,
        ]);
        self.exit(0x82);
        self.binding_address(index, locator.binding_index());
        self.bytes(&[0x66, 0x81, 0x78, 6, 0xfc, 0x7f]); // callee object
        self.exit(NE);
        self.bytes(&[0x4c, 0x8b, 0x00, 0x49, 0xc1, 0xe0, 16, 0x49, 0xc1, 0xe8, 16]);
        let (offset, _) = GcBox::<VTableObject<OrdinaryFunction>>::native_vtable();
        // Only a successful typed downcast can publish a non-null guard.
        // The table itself is static, so no GC handle escapes the call.
        self.bytes(&[0x48, 0xa1]); // mov rax, moffs64
        self.wide(super::super::SCALAR_VTABLE.with(|v| v.as_ptr().addr() as u64));
        self.bytes(&[0x49, 0x39, 0x40, offset as u8]);
        self.exit(NE);
        self.bytes(&[0x49, 0x83, 0x78, BORROW as u8, 0]);
        self.exit(NE);
        self.bytes(&[0x49, 0x8b, 0x80]);
        self.imm(
            (OBJ + offset_of!(Object<OrdinaryFunction>, data) + offset_of!(OrdinaryFunction, code))
                as u32,
        );
        self.bytes(&[0x48, 0x8b, 0x80]);
        self.imm(
            (GcBox::<CodeBlock>::VALUE_OFFSET
                + offset_of!(CodeBlock, native)
                + offset_of!(Tier, scalar_entry)) as u32,
        );
        self.bytes(&[0x48, 0x85, 0xc0]);
        self.exit(EQ);
        self.int(a);
        self.int(b);
        self.bytes(&[0x41, 0x8b, 0xbd]);
        self.reg_disp(a, 0);
        self.bytes(&[0x41, 0x8b, 0xb5]);
        self.reg_disp(b, 0);
        self.bytes(&[0xff, 0xd0, 0x45, 0x85, 0xd2]); // call rax; test r10d,r10d
        self.exit(EQ);
        self.store(dst, dst == a || dst == b);
        self.bytes(&[0x45, 0x29, 0xd6]); // sub r14d,r10d
        self.count(6);
        self.branch(0, self.pc + 10);
        for (pos, _) in self.exits.split_off(guards) {
            self.bind(pos);
        }
        self.bytes(&[0x31, 0xdb]); // fallback pushes the receiver and function
        self.helper(
            helpers::step::<{ O::PushBinding as u8 }>,
            u64::from(binding) | 256,
            None,
        );
        true
    }
}

impl Asm {
    pub(super) fn identity(&mut self, a: u8, b: u8) {
        self.compare_values(a, b, false);
    }

    pub(super) fn truth(&mut self, r: u8) {
        self.tag(r);
        self.guard_dda(r);
        self.bytes(&[0x81, 0xea, 0xf9, 0x7f, 0, 0, 0x83, 0xfa, 1]);
        let word = self.rel(0x86);
        self.bytes(&[0x83, 0xea, 2, 0x83, 0xfa, 2]);
        self.exit(0x87);
        let string = self.rel(EQ);
        self.bytes(&[0x89, 0xd0]); // nullish -> 0, object -> 1
        let done = self.rel(0);
        self.bind(word);
        self.lhs(r);
        let loaded = self.rel(0);
        self.bind(string);
        self.pointer(r);
        self.bytes(&[
            0x48,
            0x83,
            0x78,
            super::transfer::STRING_LEN as u8,
            0,
            0x0f,
            0x95,
            0xc0,
            0x0f,
            0xb6,
            0xc0,
        ]);
        self.bind(done);
        self.bind(loaded);
    }

    // Produce an index in opcode::TYPE_NAMES. Object callability and
    // document.all are observable and remain in the typed helper.
    pub(super) fn type_id(&mut self, r: u8) {
        self.tag(r);
        self.bytes(&[
            0x81, 0xea, 0xfa, 0x7f, 0, 0, 0xb8, 4, 0, 0, 0, 0x83, 0xfa, 5,
        ]);
        let number = self.rel(0x87);
        self.bytes(&[0x83, 0xfa, 2]);
        let object = self.rel(EQ);
        self.bytes(&[0x83, 0xfa, 1]);
        let nullish = self.rel(EQ);
        // 0=boolean, 3=string, 4=symbol, 5=bigint.
        self.bytes(&[0x48, 0xb8]);
        self.wide(0x0607_0300_0005);
        self.bytes(&[
            0x8d, 0x0c, 0xd5, 0, 0, 0, 0, 0x48, 0xd3, 0xe8, 0x0f, 0xb6, 0xc0,
        ]);
        let done = self.rel(0);
        self.bind(nullish);
        self.lhs(r);
        self.bytes(&[0x83, 0xf0, 1]);
        let complete = self.rel(0);
        self.bind(object);
        self.non_callable(r);
        self.bytes(&[0xb8, 1, 0, 0, 0]);
        self.bind(complete);
        self.bind(number);
        self.bind(done);
    }

    pub(super) fn type_test(&mut self, r: u8, tag: u8) -> u8 {
        match tag & !1 {
            crate::vm::opcode::NULL_LOOSE => {
                self.tag(r);
                self.guard_dda(r);
                self.bytes(&[0x81, 0xfa, 0xfb, 0x7f, 0, 0]);
            }
            crate::vm::opcode::NULL_STRICT => {
                self.bytes(&[0x48, 0xb8]);
                self.wide(super::NULL);
                self.bytes(&[0x49, 0x39, 0x85]);
                self.reg_disp(r, 0);
            }
            _ => {
                self.type_id(r);
                self.bytes(&[0x83, 0xf8, tag >> 1]);
            }
        }
        EQ ^ (tag & 1)
    }
}

impl Asm {
    pub(super) fn global_read(&mut self, dst: u8, cache: usize) {
        use super::super::direct::Run;
        use crate::{environments::DeclarativeEnvironment as Env, object::shape::UniqueShape};
        self.bytes(&[0x4d, 0x85, 0xff]); // r15 must be a declarative scope
        self.exit(EQ);
        for flag in [offset_of!(Env, poisoned), offset_of!(Env, with)] {
            self.bytes(&[0x41, 0x80, 0xbf]);
            self.imm(flag as u32);
            self.bytes(&[0]);
            self.exit(NE);
        }
        self.bytes(&[
            0x4d,
            0x8b,
            0x44,
            0x24,
            offset_of!(Run<'static>, global_object) as u8,
            0x4d,
            0x85,
            0xc0,
        ]);
        self.exit(EQ);
        self.bytes(&[0x49, 0x83, 0x78, BORROW as u8, 0]);
        self.exit(NE);
        self.bytes(&[
            0x41,
            0x80,
            0x78,
            (OBJ + offset_of!(ErasedObject, pending_intrinsic)) as u8,
            0,
        ]);
        self.exit(NE);
        self.bytes(&[
            0x49,
            0x8b,
            0x40,
            (SHAPE + PTR) as u8,
            0x41,
            0x80,
            0x78,
            SHAPE as u8,
            1,
        ]);
        let unique = self.rel(NE);
        self.bytes(&[0x8b, 0x48, SharedShape::ID_OFFSET as u8]);
        let check = self.rel(0);
        self.bind(unique);
        self.bytes(&[0x8b, 0x88]);
        self.imm(UniqueShape::ID_OFFSET as u32);
        self.bind(check);
        self.bytes(&[0x85, 0xc9]);
        self.exit(EQ);
        self.bytes(&[0x48, 0xb8]);
        self.wide(cache as u64);
        self.bytes(&[0x39, 0x08]);
        self.exit(NE);
        self.bytes(&[0x8b, 0x50, 4]);
        self.slot(false);
        self.reg_addr(dst, true);
        self.copy();
        self.bytes(DEC);
    }
}
