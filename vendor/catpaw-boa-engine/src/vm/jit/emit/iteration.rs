//! Direct cursor steps. The Rust path remains authoritative for arbitrary
//! next methods, holes, accessor indices and mutation during enumeration.
use super::super::{
    Enumeration,
    direct::{Activation, Run},
};
use super::{
    Asm, BOOL, DEC, EQ, INT, NE, NULL, O,
    inline::{BORROW, DATA, INDEX, OBJ, PTR, SHAPE, VTABLE},
    transfer,
};
use crate::{
    builtins::{
        array::{ARRAY_EXOTIC_INTERNAL_METHODS, ArrayIterator},
        iterable::IteratorRecord as Record,
        object::for_in_iterator::ForInIterator,
    },
    object::{Object, PROTOTYPE_EPOCH, VTableObject, shape::SharedShape},
    property::PropertyNameKind,
};
use boa_gc::GcBox;
use std::mem::offset_of;
type State = Run<'static>;
const DONE: u8 = offset_of!(Record, done) as u8;
const DIRECT: u8 = offset_of!(Record, direct) as u8;
const VALUE: u8 = offset_of!(Record, direct_value) as u8;
const CURSOR: u8 = (offset_of!(Record, enumeration) + offset_of!(ForInIterator, cursor)) as u8;
const LAYOUT: u8 =
    (offset_of!(Record, enumeration) + offset_of!(ForInIterator, native_layout)) as u8;
const _: () = {
    assert!(size_of::<Record>() < 128 && size_of::<crate::JsObject>() == 8);
    assert!(offset_of!(State, array_next) < 128);
};

impl Asm {
    // rdi = last record of the current frame's ThinVec. Never cache
    // an element address over a VM call, push, pop or transfer.
    pub(super) fn iterator(&mut self, op: O, reg: u8) {
        let root = self.activation();
        self.bytes(&[0x48, 0x8b, 0x40, offset_of!(Activation, iterators) as u8]);
        let ready = self.rel(0);
        self.bind(root);
        self.bytes(&[
            0x49,
            0x8b,
            0x44,
            0x24,
            offset_of!(State, root_iterators) as u8,
            0x48,
            0x8b,
            0x00,
        ]);
        self.bind(ready);
        self.bytes(&[0x48, 0x8b, 0x08, 0x48, 0x83, 0xe9, 1]);
        self.exit(0x82);
        self.bytes(&[
            0x48,
            0x6b,
            0xc9,
            size_of::<Record>() as u8,
            0x48,
            0x8d,
            0x7c,
            0x08,
            DATA as u8,
        ]);
        match op {
            O::IteratorDone => {
                self.bytes(&[0x0f, 0xb6, 0x47, DONE]);
                self.box_int(BOOL);
                self.reg_addr(reg, true);
                self.release_dst();
                self.store(reg, true);
            }
            O::IteratorValue => {
                self.bytes(&[0x80, 0x7f, DIRECT, 0]);
                self.exit(EQ);
                self.bytes(&[0x48, 0x8d, 0x77, VALUE]);
                self.reg_addr(reg, true);
                self.copy();
                self.bytes(DEC);
            }
            _ => self.next_record(),
        }
    }

    fn next_record(&mut self) {
        let cache = self.enumerations[self.iterator_count].as_ptr();
        self.iterator_count += 1;
        // Check depth and stack limits exactly as step_local's wrapper.
        self.bytes(&[0x41, 0x8b, 0x84, 0x24]);
        self.imm(transfer::DEPTH as u32);
        self.bytes(&[0x49, 0x3b, 0x44, 0x24, offset_of!(State, depth_limit) as u8]);
        self.exit(0x83);
        self.bytes(&[
            0x49,
            0x8b,
            0x44,
            0x24,
            offset_of!(State, len) as u8,
            0x49,
            0x3b,
            0x44,
            0x24,
            offset_of!(State, limit) as u8,
        ]);
        self.exit(0x83);
        self.bytes(&[
            0x4c,
            0x8b,
            0x47,
            offset_of!(Record, iterator) as u8,
            0x49,
            0x83,
            0x78,
            BORROW as u8,
            0,
        ]);
        self.exit(NE);
        self.bytes(&[0x8b, 0x4f, LAYOUT, 0x85, 0xc9]);
        let array = self.rel(EQ);
        self.bytes(&[0x48, 0xb8]);
        self.wide(cache.addr() as u64);
        self.bytes(&[0x39, 0x08]);
        self.exit(NE);
        self.bytes(&[0x41, 0x80, 0x78, SHAPE as u8, 1]);
        self.exit(NE);
        self.bytes(&[
            0x49,
            0x8b,
            0x50,
            (SHAPE + PTR) as u8,
            0x39,
            0x4a,
            SharedShape::ID_OFFSET as u8,
        ]);
        self.exit(NE);
        self.bytes(&[
            0x48,
            0x8b,
            0x4f,
            CURSOR,
            0x48,
            0x8b,
            0x50,
            offset_of!(Enumeration, keys) as u8,
            0x48,
            0x3b,
            0x0a,
        ]);
        let end = self.rel(0x83);
        self.bytes(&[0x48, 0x8d, 0x74, 0xca, DATA as u8, 0x48, 0xff, 0x47, CURSOR]);
        let element = self.rel(0);
        self.bind(end);
        self.bytes(&[0x48, 0xb9]);
        self.wide(PROTOTYPE_EPOCH.with(|e| e.as_ptr().addr() as u64));
        self.bytes(&[
            0x48,
            0x8b,
            0x09,
            0x48,
            0x3b,
            0x48,
            offset_of!(Enumeration, epoch) as u8,
        ]);
        self.exit(NE);
        self.bytes(&[0x48, 0xb8]);
        self.wide(NULL | 1);
        self.bytes(&[0xc6, 0x47, DONE, 1]);
        let finished = self.rel(0);

        self.bind(array);
        let number = self.dense_step();
        self.bind(element);
        self.bytes(&[0xc6, 0x47, DONE, 0]);
        let copy = self.rel(0);
        self.bind(number);
        self.bind(finished);
        self.bytes(&[
            0x48, 0x83, 0xec, 16, 0x48, 0x89, 0x04, 0x24, 0x48, 0x89, 0xe6,
        ]);
        self.write_iterator_value();
        self.bytes(&[0x48, 0x83, 0xc4, 16]);
        let done = self.rel(0);
        self.bind(copy);
        self.write_iterator_value();
        self.bind(done);
        self.bytes(DEC);
    }

    fn write_iterator_value(&mut self) {
        self.bytes(&[0xc6, 0x47, DIRECT, 1, 0x48, 0x83, 0xc7, VALUE]);
        self.copy();
    }

    // r8 = rooted iterator. Only the realm intrinsic with an exact
    // ArrayIterator payload can advance an externally observable cursor.
    fn dense_step(&mut self) -> usize {
        type Payload = VTableObject<ArrayIterator>;
        const BASE: usize = OBJ + offset_of!(Object<ArrayIterator>, data);
        let (off, vt) = GcBox::<Payload>::native_vtable();
        self.bytes(&[
            0x49,
            0x8b,
            0x44,
            0x24,
            offset_of!(State, array_next) as u8,
            0x48,
            0x39,
            0x47,
            offset_of!(Record, next_method) as u8,
        ]);
        self.exit(NE);
        self.bytes(&[0x48, 0xb8]);
        self.wide(vt as u64);
        self.bytes(&[0x49, 0x39, 0x40, off as u8]);
        self.exit(NE);
        // A watched iterator must observe ordinary mutation invalidation.
        self.bytes(&[
            0x41,
            0x80,
            0x78,
            (OBJ + offset_of!(crate::object::ErasedObject, watched)) as u8,
            0,
        ]);
        self.exit(NE);
        self.bytes(&[0x4d, 0x8d, 0x88]);
        self.imm(BASE as u32); // r9 = payload
        self.bytes(&[0x41, 0x80, 0x79, offset_of!(ArrayIterator, done) as u8, 0]);
        self.exit(NE);
        self.bytes(&[
            0x41,
            0x80,
            0x79,
            offset_of!(ArrayIterator, kind) as u8,
            PropertyNameKind::Value as u8,
        ]);
        self.exit(NE);
        self.bytes(&[
            0x49,
            0x8b,
            0x49,
            offset_of!(ArrayIterator, next_index) as u8,
            0x4d,
            0x8b,
            0x41,
            offset_of!(ArrayIterator, array) as u8,
            0x48,
            0xb8,
        ]);
        self.wide(std::ptr::from_ref(&ARRAY_EXOTIC_INTERNAL_METHODS).addr() as u64);
        self.bytes(&[0x49, 0x39, 0x40, VTABLE as u8]);
        self.exit(NE);
        self.bytes(&[0x49, 0x83, 0x78, BORROW as u8, 0]);
        self.exit(NE);
        // A dense buffer never extends beyond the array length. Falling
        // off its end (including a trailing hole) must use ordinary next.
        self.bytes(&[0x41, 0x0f, 0xb6, 0x50, INDEX as u8, 0x83, 0xfa, 2]);
        self.exit(0x87);
        self.bytes(&[0x49, 0x8b, 0x40, (INDEX + PTR) as u8, 0x48, 0x3b, 0x08]);
        self.exit(0x83);
        self.bytes(&[0x85, 0xd2]);
        let other = self.rel(NE);
        self.bytes(&[0x8b, 0x44, 0x88, DATA as u8]);
        self.box_int(INT);
        let scalar = self.rel(0);
        self.bind(other);
        self.bytes(&[0x48, 0x8d, 0x74, 0xc8, DATA as u8, 0x83, 0xfa, 2]);
        let boxed = self.rel(EQ);
        self.bytes(&[0xf2, 0x0f, 0x10, 0x06, 0x66, 0x0f, 0x2e, 0xc0]);
        self.exit(0x8a);
        self.bytes(&[0x48, 0x8b, 0x06]);
        self.bind(scalar);
        self.bytes(&[
            0x49,
            0xff,
            0x41,
            offset_of!(ArrayIterator, next_index) as u8,
            0xc6,
            0x47,
            DONE,
            0,
        ]);
        let number = self.rel(0);
        self.bind(boxed);
        self.bytes(&[
            0x49,
            0xff,
            0x41,
            offset_of!(ArrayIterator, next_index) as u8,
        ]);
        number
    }
}
