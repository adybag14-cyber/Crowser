//! Packed binding slots for lexical blocks and closed-over function
//! variables. An uninitialized binding must differ from a variable that
//! has been initialized with JavaScript undefined. The mask records that
//! distinction without adding an Option discriminant to every small slot.
use crate::JsValue;
use boa_gc::{Finalize, Trace};

#[derive(Debug, Trace, Finalize)]
#[repr(u8)]
pub(super) enum Bindings {
    // The most common closures need no second heap allocation.
    Inline {
        len: u8,
        init: u8,
        slots: [JsValue; 2],
    },
    Packed {
        init: u32,
        slots: thin_vec::ThinVec<JsValue>,
    },
    // Wide frames use one allocation, with at most seven unused slots.
    Wide {
        len: u32,
        groups: thin_vec::ThinVec<SlotGroup>,
    },
}

#[derive(Debug, Trace, Finalize)]
#[repr(C)]
pub(super) struct SlotGroup {
    init: u8,
    slots: [JsValue; 8],
}

#[cfg(all(target_pointer_width = "64", not(feature = "jsvalue-enum")))]
const _: () = {
    assert!(size_of::<Bindings>() == 24);
    assert!(size_of::<SlotGroup>() == 72);
    assert!(std::mem::offset_of!(SlotGroup, slots) == 8);
};

impl Bindings {
    pub(super) fn new(len: usize) -> Self {
        match len {
            0..=2 => Self::Inline {
                len: len as u8,
                init: 0,
                slots: std::array::from_fn(|_| JsValue::undefined()),
            },
            3..=32 => Self::Packed {
                init: 0,
                slots: thin_vec::thin_vec![JsValue::undefined(); len],
            },
            _ => Self::Wide {
                len: u32::try_from(len).expect("compiler binding index"),
                groups: std::iter::repeat_with(|| SlotGroup {
                    init: 0,
                    slots: std::array::from_fn(|_| JsValue::undefined()),
                })
                .take(len.div_ceil(8))
                .collect(),
            },
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => usize::from(*len),
            Self::Packed { slots, .. } => slots.len(),
            Self::Wide { len, .. } => *len as usize,
        }
    }

    #[inline(always)]
    pub(super) fn get(&self, i: u32) -> Option<JsValue> {
        debug_assert!((i as usize) < self.len());
        match self {
            Self::Inline { init, slots, .. } => {
                (*init & (1u8 << i) != 0).then(|| slots[i as usize].clone())
            }
            Self::Packed { init, slots } => {
                (*init & (1u32 << i) != 0).then(|| slots[i as usize].clone())
            }
            Self::Wide { groups, .. } => {
                let group = &groups[(i >> 3) as usize];
                let bit = i & 7;
                (group.init & (1u8 << bit) != 0).then(|| group.slots[bit as usize].clone())
            }
        }
    }

    #[inline]
    pub(super) fn set(&mut self, i: u32, value: JsValue) {
        debug_assert!((i as usize) < self.len());
        match self {
            Self::Inline { init, slots, .. } => {
                slots[i as usize] = value;
                *init |= 1u8 << i;
            }
            Self::Packed { init, slots } => {
                slots[i as usize] = value;
                *init |= 1u32 << i;
            }
            Self::Wide { groups, .. } => {
                let group = &mut groups[(i >> 3) as usize];
                let bit = i & 7;
                group.slots[bit as usize] = value;
                group.init |= 1u8 << bit;
            }
        }
    }

    pub(super) fn clear(&mut self, i: u32) {
        debug_assert!((i as usize) < self.len());
        match self {
            Self::Inline { init, slots, .. } => {
                slots[i as usize] = JsValue::undefined();
                *init &= !(1u8 << i);
            }
            Self::Packed { init, slots } => {
                slots[i as usize] = JsValue::undefined();
                *init &= !(1u32 << i);
            }
            Self::Wide { groups, .. } => {
                let group = &mut groups[(i >> 3) as usize];
                let bit = i & 7;
                group.slots[bit as usize] = JsValue::undefined();
                group.init &= !(1u8 << bit);
            }
        }
    }

    // Sloppy direct eval may introduce new vars into a running function.
    // Keep every slot number and its initialization state during promotion.
    pub(super) fn grow(&mut self, len: usize) {
        if len <= self.len() {
            return;
        }
        let mut expanded = Self::new(len);
        for i in 0..self.len() as u32 {
            if let Some(v) = self.get(i) {
                expanded.set(i, v);
            }
        }
        *self = expanded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promote_live_slots_and_keep_deleted_entries_empty() {
        let mut frame = Bindings::new(0);
        for n in [1, 2, 3, 8, 31, 32, 33, 39, 40, 41, 256, 4096] {
            frame.grow(n);
            assert_eq!(frame.len(), n);
            let k = (n - 1) as u32;
            assert!(frame.get(k).is_none());
            frame.set(k, JsValue::undefined());
            assert!(frame.get(k).unwrap().is_undefined());
            frame.set(k, JsValue::from(k));
            if k != 0 {
                assert_eq!(frame.get(0).unwrap().as_i32(), Some(0));
            }
            if k == 31 {
                frame.clear(2);
            }
            if k > 31 {
                assert!(frame.get(2).is_none());
                assert_eq!(frame.get(31).unwrap().as_i32(), Some(31));
            }
        }
        for i in 0..4096 {
            frame.set(i, JsValue::from(i));
        }
        for i in (0..4096).step_by(3) {
            frame.clear(i);
        }
        for i in 0..4096 {
            assert_eq!(
                frame.get(i).and_then(|v| v.as_i32()),
                (i % 3 != 0).then_some(i as i32)
            );
        }
        #[cfg(all(target_pointer_width = "64", not(feature = "jsvalue-enum")))]
        assert!(size_of::<Bindings>() <= size_of::<Vec<Option<JsValue>>>());
    }
}
