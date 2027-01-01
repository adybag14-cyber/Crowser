//! Implements a map type that preserves insertion order.

use crate::{JsData, JsValue, object::JsObject};
use boa_gc::{Finalize, Trace, custom_trace};
use indexmap::{Equivalent, IndexMap};
use std::{
    fmt::Debug,
    hash::{BuildHasher, Hash, Hasher},
};

/// Fast non-cryptographic hasher with full bit avalanche in `finish()`.
/// Plain multiplicative hashing (e.g. FxHash) leaves low bits zero when
/// hashing `f64::to_bits()` of small integers, causing severe bucket
/// collisions in hashbrown.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct MixingBuildHasher;

pub(crate) struct MixingHasher(u64);

impl BuildHasher for MixingBuildHasher {
    type Hasher = MixingHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        MixingHasher(0)
    }
}

impl Hasher for MixingHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let word = u64::from_ne_bytes(chunk.try_into().expect("8-byte chunk"));
            h = (h.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            let mut word = 0u64;
            for (i, &b) in rem.iter().enumerate() {
                word |= u64::from(b) << (i * 8);
            }
            h = (h.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write_u64(u64::from(i));
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        let mut h = self.0;
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^= h >> 33;
        h
    }
}

#[derive(PartialEq, Eq, Clone, Debug)]
pub(crate) enum MapKey {
    Key(JsValue),
    Empty(usize), // Necessary to ensure empty keys are still unique.
}

// This ensures that a MapKey::Key(value) hashes to the same as value. The derived PartialEq implementation still holds.
impl Hash for MapKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Key(v) => v.hash(state),
            Self::Empty(e) => e.hash(state),
        }
    }
}

impl Equivalent<MapKey> for JsValue {
    fn equivalent(&self, key: &MapKey) -> bool {
        match key {
            MapKey::Key(v) => v == self,
            MapKey::Empty(_) => false,
        }
    }
}

type Table<V> = IndexMap<MapKey, Option<V>, MixingBuildHasher>;

/// In a run of consecutive nonnegative integer keys starting at zero,
/// insertion order is already the lookup index. Keep the keys themselves
/// so iterators and host code can still borrow the original entries.
#[derive(Clone, Debug)]
enum Entries<V> {
    Dense(Vec<(JsValue, V)>),
    Hashed(Table<V>),
}

#[inline]
fn dense_index(key: &JsValue) -> Option<usize> {
    // Map callers canonicalize -0 to +0 before lookup.
    usize::try_from(key.as_i32()?).ok()
}

/// A map that preserves insertion order across representation changes.
#[derive(Clone, Finalize, JsData)]
pub struct OrderedMap<V> {
    entries: Entries<V>,
    lock: u32,
    empty_count: usize,
}

unsafe impl<V: Trace> Trace for OrderedMap<V> {
    custom_trace!(this, mark, {
        for (key, value) in this.iter() {
            mark(key);
            mark(value);
        }
    });
}

impl<V: Debug> Debug for OrderedMap<V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        self.entries.fmt(formatter)
    }
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> OrderedMap<V> {
    /// Creates a new empty `OrderedMap`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Entries::Dense(Vec::new()),
            lock: 0,
            empty_count: 0,
        }
    }

    /// Creates a new empty `OrderedMap` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Entries::Dense(Vec::with_capacity(capacity)),
            lock: 0,
            empty_count: 0,
        }
    }

    /// Return the number of key-value pairs in the map, including empty values.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn full_len(&self) -> usize {
        match &self.entries {
            Entries::Dense(v) => v.len(),
            Entries::Hashed(map) => map.len(),
        }
    }

    /// A gap, a different kind of key, or a deletion ends the dense
    /// representation. Preserve all positions, including those already
    /// passed by an active iterator.
    fn table(&mut self) -> &mut Table<V> {
        if let Entries::Dense(entries) = &mut self.entries {
            let mut map = Table::with_capacity_and_hasher(entries.len() + 1, MixingBuildHasher);
            map.extend(
                entries
                    .drain(..)
                    .map(|(key, v)| (MapKey::Key(key), Some(v))),
            );
            self.entries = Entries::Hashed(map);
        }
        let Entries::Hashed(map) = &mut self.entries else {
            unreachable!()
        };
        map
    }

    /// Gets the number of key-value pairs in the map, not including empty values.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn len(&self) -> usize {
        self.full_len() - self.empty_count
    }

    /// Returns true if the map contains no elements.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Insert a key-value pair in the map.
    ///
    /// If an equivalent key already exists in the map: the key remains and
    /// retains in its place in the order, its corresponding value is updated
    /// with `value` and the older value is returned inside `Some(_)`.
    ///
    /// If no equivalent key existed in the map: the new key-value pair is
    /// inserted, last in order, and `None` is returned.
    ///
    /// Computes in **O(1)** time (amortized average).
    pub fn insert(&mut self, key: JsValue, value: V) -> Option<V> {
        if let Entries::Dense(entries) = &mut self.entries
            && let Some(index) = dense_index(&key)
        {
            if index == entries.len() {
                entries.push((key, value));
                return None;
            }
            if let Some((_, old)) = entries.get_mut(index) {
                return Some(std::mem::replace(old, value));
            }
        }
        self.table().insert(MapKey::Key(key), Some(value)).flatten()
    }

    /// Remove the key-value pair equivalent to `key` and return
    /// its value.
    ///
    /// Like `Vec::remove`, the pair is removed by shifting all of the
    /// elements that follow it, preserving their relative order.
    /// **This perturbs the index of all of those elements!**
    ///
    /// Return `None` if `key` is not in map.
    ///
    /// Computes in **O(n)** time (average).
    pub fn remove(&mut self, key: &JsValue) -> Option<V> {
        if let Entries::Dense(entries) = &mut self.entries {
            let index = dense_index(key)?;
            if index >= entries.len() {
                return None;
            }
            if self.lock == 0 && index + 1 == entries.len() {
                return entries.pop().map(|(_, value)| value);
            }
        }
        if self.lock == 0 {
            return self.table().shift_remove(key).flatten();
        }
        let empty = self.empty_count;
        let map = self.table();
        if !map.contains_key(key) {
            return None;
        }
        map.insert(MapKey::Empty(empty), None);
        let value = map.swap_remove(key).flatten();
        self.empty_count += 1;
        value
    }

    /// Removes all elements from the map and resets the counter of
    /// empty entries.
    pub fn clear(&mut self) {
        if self.lock == 0 {
            self.entries = Entries::Dense(Vec::new());
            self.empty_count = 0;
        } else {
            // Existing iterators must still visit keys inserted after clear.
            let count = self.full_len();
            let mut map = Table::with_capacity_and_hasher(count, MixingBuildHasher);
            map.extend((0..count).map(|i| (MapKey::Empty(i), None)));
            self.entries = Entries::Hashed(map);
            self.empty_count = count;
        }
    }

    /// Return a reference to the value stored for `key`, if it is present,
    /// else `None`.
    ///
    /// Computes in **O(1)** time (average).
    pub fn get(&self, key: &JsValue) -> Option<&V> {
        match &self.entries {
            Entries::Dense(v) => Some(&v.get(dense_index(key)?)?.1),
            Entries::Hashed(map) => map.get(key).and_then(Option::as_ref),
        }
    }

    /// Get a key-value pair by index.
    ///
    /// Valid indices are `0 <= index < self.full_len()`.
    ///
    /// Computes in O(1) time.
    #[must_use]
    pub fn get_index(&self, index: usize) -> Option<(&JsValue, &V)> {
        match &self.entries {
            Entries::Dense(v) => v.get(index).map(|(k, v)| (k, v)),
            Entries::Hashed(map) => match map.get_index(index)? {
                (MapKey::Key(key), Some(value)) => Some((key, value)),
                _ => None,
            },
        }
    }

    /// Return an iterator over the key-value pairs of the map, in their order
    pub fn iter(&self) -> impl Iterator<Item = (&JsValue, &V)> {
        (0..self.full_len()).filter_map(|i| self.get_index(i))
    }

    /// Return `true` if an equivalent to `key` exists in the map.
    ///
    /// Computes in **O(1)** time (average).
    #[must_use]
    pub fn contains_key(&self, key: &JsValue) -> bool {
        self.get(key).is_some()
    }

    /// Increases the lock counter.
    ///
    /// This allows objects to be removed from the map during iteration without affecting the indexes until the iteration has completed.
    pub(crate) fn lock(&mut self) {
        self.lock += 1;
    }

    /// Decreases the lock counter and, if 0, removes all empty entries.
    pub(crate) fn unlock(&mut self) {
        self.lock -= 1;
        if self.lock == 0 && self.empty_count != 0 {
            self.table().retain(|k, _| matches!(k, MapKey::Key(_)));
            self.empty_count = 0;
        }
    }
}

pub(crate) struct MapLock<'a, V: Trace + 'static>(&'a JsObject<OrderedMap<V>>);

impl<'a, V: Trace + 'static> MapLock<'a, V> {
    pub(crate) fn new(js_object: &'a JsObject<OrderedMap<V>>) -> Self {
        js_object.borrow_mut().data_mut().lock();
        Self(js_object)
    }
}

impl<V: Trace + 'static> Drop for MapLock<'_, V> {
    fn drop(&mut self) {
        self.0.borrow_mut().data_mut().unlock();
    }
}
