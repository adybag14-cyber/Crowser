//! Packed binding slots for lexical blocks and closed-over function
//! variables. An uninitialized binding must differ from a variable that
//! has been initialized with JavaScript undefined. The mask records that
//! distinction without adding an Option discriminant to every small slot.
use crate::JsValue;
use boa_gc::{Finalize, Trace};

#[derive(Debug, Trace, Finalize)]
pub(super) enum Bindings {
    // The most common closures need no second heap allocation.
    Inline {
        len: u8,
        init: u8,
        slots: [JsValue; 2],
    },
    Packed {
        init: u32,
        slots: Box<[JsValue]>,
    },
    // Rare wide frames keep the original representation, with no upper
    // bound on the number of bindings other than the compiler's limits.
    Wide(Box<[Option<JsValue>]>),
}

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
                slots: vec![JsValue::undefined(); len].into_boxed_slice(),
            },
            _ => Self::Wide(vec![None; len].into_boxed_slice()),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => usize::from(*len),
            Self::Packed { slots, .. } => slots.len(),
            Self::Wide(slots) => slots.len(),
        }
    }

    #[inline]
    pub(super) fn get(&self, i: u32) -> Option<JsValue> {
        debug_assert!((i as usize) < self.len());
        match self {
            Self::Inline { init, slots, .. } => {
                (*init & (1u8 << i) != 0).then(|| slots[i as usize].clone())
            }
            Self::Packed { init, slots } => {
                (*init & (1u32 << i) != 0).then(|| slots[i as usize].clone())
            }
            Self::Wide(slots) => slots[i as usize].clone(),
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
            Self::Wide(slots) => slots[i as usize] = Some(value),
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
            Self::Wide(slots) => slots[i as usize] = None,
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
        for n in [1, 2, 3, 8, 31, 32, 33, 4096] {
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
        #[cfg(all(target_pointer_width = "64", not(feature = "jsvalue-enum")))]
        assert!(std::mem::size_of::<Bindings>() <= std::mem::size_of::<Vec<Option<JsValue>>>());
    }
}
