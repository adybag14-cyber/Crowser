//! Contiguous property slots with a stable representation for native loads.
//! A spill moves the entire slice, including the first four entries. Spare
//! inline slots are always undefined, so ordinary derived Drop works.
mod pool;
use crate::JsValue;
use boa_gc::{Finalize, Trace, custom_trace};
pub(crate) use pool::Buffer;
use thin_vec::ThinVec;

#[repr(u8)]
#[derive(Debug, Clone)]
pub(crate) enum ObjectStorage {
    Inline { len: u8, slots: [JsValue; 4] },
    Heap(ThinVec<JsValue>),
    Pooled(Buffer),
}

impl Finalize for ObjectStorage {}
unsafe impl Trace for ObjectStorage {
    custom_trace!(this, mark, {
        for v in this.iter() {
            mark(v);
        }
    });
}

impl Default for ObjectStorage {
    fn default() -> Self {
        Self::new()
    }
}
impl ObjectStorage {
    #[inline]
    pub(crate) fn new() -> Self {
        Self::Inline {
            len: 0,
            slots: [const { JsValue::undefined() }; 4],
        }
    }

    pub(crate) fn with_capacity(capacity: usize) -> Self {
        if capacity <= 4 {
            Self::new()
        } else if capacity <= 32 {
            Self::Pooled(Buffer::new(capacity))
        } else {
            Self::Heap(ThinVec::with_capacity(capacity))
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, value: JsValue) {
        match self {
            Self::Inline { len, slots } if *len < 4 => {
                slots[usize::from(*len)] = value;
                *len += 1;
            }
            Self::Heap(v) => v.push(value),
            Self::Pooled(v) if v.spare() => v.push(value),
            _ => self.grow(self.len(), value),
        }
    }

    pub(crate) fn insert(&mut self, index: usize, value: JsValue) {
        match self {
            Self::Inline { len, slots } if *len < 4 => {
                assert!(index <= usize::from(*len));
                slots[index..=usize::from(*len)].rotate_right(1);
                slots[index] = value;
                *len += 1;
            }
            Self::Heap(v) => v.insert(index, value),
            Self::Pooled(v) if v.spare() => {
                assert!(index <= v.len());
                v.push(value);
                v[index..].rotate_right(1);
            }
            _ => self.grow(index, value),
        }
    }

    #[cold]
    fn grow(&mut self, index: usize, value: JsValue) {
        assert!(index <= self.len());
        let mut out = Self::with_capacity(self.len() * 2);
        for v in self.iter_mut() {
            out.push(std::mem::take(v));
        }
        out.insert(index, value);
        *self = out;
    }

    pub(crate) fn remove(&mut self, index: usize) -> JsValue {
        match self {
            Self::Inline { len, slots } => {
                assert!(index < usize::from(*len));
                slots[index..usize::from(*len)].rotate_left(1);
                *len -= 1;
                std::mem::take(&mut slots[usize::from(*len)])
            }
            Self::Heap(v) => v.remove(index),
            Self::Pooled(v) => v.remove(index),
        }
    }
}
impl std::ops::Deref for ObjectStorage {
    type Target = [JsValue];
    #[inline]
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Inline { len, slots } => &slots[..usize::from(*len)],
            Self::Heap(v) => v,
            Self::Pooled(v) => v,
        }
    }
}
impl std::ops::DerefMut for ObjectStorage {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Inline { len, slots } => &mut slots[..usize::from(*len)],
            Self::Heap(v) => v,
            Self::Pooled(v) => v,
        }
    }
}
impl From<Vec<JsValue>> for ObjectStorage {
    fn from(v: Vec<JsValue>) -> Self {
        v.into_iter().collect()
    }
}
impl From<[JsValue; 4]> for ObjectStorage {
    #[inline]
    fn from(slots: [JsValue; 4]) -> Self {
        Self::Inline { len: 4, slots }
    }
}
impl From<[JsValue; 3]> for ObjectStorage {
    fn from([a, b, c]: [JsValue; 3]) -> Self {
        Self::Inline {
            len: 3,
            slots: [a, b, c, JsValue::undefined()],
        }
    }
}
impl From<[JsValue; 2]> for ObjectStorage {
    #[inline]
    fn from([a, b]: [JsValue; 2]) -> Self {
        Self::Inline {
            len: 2,
            slots: [a, b, JsValue::undefined(), JsValue::undefined()],
        }
    }
}
impl From<[JsValue; 1]> for ObjectStorage {
    #[inline]
    fn from([a]: [JsValue; 1]) -> Self {
        Self::Inline {
            len: 1,
            slots: [
                a,
                JsValue::undefined(),
                JsValue::undefined(),
                JsValue::undefined(),
            ],
        }
    }
}
impl FromIterator<JsValue> for ObjectStorage {
    #[inline]
    fn from_iter<I: IntoIterator<Item = JsValue>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let mut out = Self::with_capacity(iter.size_hint().0);
        for v in iter {
            out.push(v);
        }
        out
    }
}
