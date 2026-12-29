use std::any::{Any, TypeId};

use boa_gc::{Finalize, Trace, custom_trace};
use hashbrown::hash_map::HashMap;

use crate::object::NativeObject;

/// This represents a `ECMAScript` specification \[`HostDefined`\] field.
///
/// This allows storing types which are mapped by their [`TypeId`].
#[allow(missing_debug_implementations)]
pub struct HostDefined<T: ?Sized = dyn NativeObject> {
    // INVARIANT: All key-value pairs `(id, obj)` satisfy:
    //  `id == TypeId::of::<T>() && obj.is::<T>()`
    // for some type `T : NativeObject`.
    // Most contexts hold just the browser runtime. Store that value
    // directly until another type or a disjoint borrow needs the map.
    single: Option<(TypeId, Box<T>)>,
    types: HashMap<TypeId, Box<T>>,
}

impl<T: ?Sized> Default for HostDefined<T> {
    fn default() -> Self {
        Self {
            single: None,
            types: HashMap::default(),
        }
    }
}

// SAFETY: All traceable values are marked here, making this implementation
// safe.
unsafe impl<T: ?Sized + Trace> Trace for HostDefined<T> {
    custom_trace!(this, mark, {
        if let Some((_, value)) = &this.single {
            mark(value);
        }
        for value in this.types.values() {
            mark(value);
        }
    });
}

impl<T: ?Sized + Finalize> Finalize for HostDefined<T> {}

impl HostDefined<dyn Any> {
    fn promote(&mut self) {
        if let Some((id, value)) = self.single.take() {
            self.types.insert(id, value);
        }
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert_default<T: Any + Default>(&mut self) -> Option<Box<T>> {
        self.insert(T::default())
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert<T: Any>(&mut self, value: T) -> Option<Box<T>> {
        let id = TypeId::of::<T>();
        if self.types.is_empty() && self.single.as_ref().is_none_or(|(key, _)| *key == id) {
            return self
                .single
                .replace((id, Box::new(value)))
                .and_then(|(_, v)| v.downcast().ok());
        }
        self.promote();
        self.types
            .insert(id, Box::new(value))
            .and_then(|v| v.downcast().ok())
    }

    /// Remove type T from [`HostDefined`], if it exists.
    ///
    /// Returns [`Some`] with the object if it exits, [`None`] otherwise.
    #[track_caller]
    pub fn remove<T: Any>(&mut self) -> Option<Box<T>> {
        if let Some((key, _)) = &self.single {
            if *key != TypeId::of::<T>() {
                return None;
            }
            return self.single.take().and_then(|(_, v)| v.downcast().ok());
        }
        self.types
            .remove(&TypeId::of::<T>())
            .and_then(|t| t.downcast().ok())
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    #[inline]
    pub fn get<T: Any>(&self) -> Option<&T> {
        if let Some((_, item)) = &self.single {
            return item.downcast_ref::<T>();
        }
        self.types
            .get(&TypeId::of::<T>())
            .map(Box::as_ref)
            .and_then(<dyn Any>::downcast_ref::<T>)
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get_mut<T: Any>(&mut self) -> Option<&mut T> {
        if let Some((_, item)) = &mut self.single {
            return item.downcast_mut::<T>();
        }
        self.types
            .get_mut(&TypeId::of::<T>())
            .map(Box::as_mut)
            .and_then(<dyn Any>::downcast_mut::<T>)
    }

    /// Get a tuple of types from [`HostDefined`], returning `None` for the types that are not on the map.
    #[track_caller]
    pub fn get_many_mut<T, const SIZE: usize>(&mut self) -> T::NativeTupleMutRef<'_>
    where
        T: NativeTuple<SIZE>,
    {
        self.promote();
        let ids = T::as_type_ids();
        let refs: [&TypeId; SIZE] = std::array::from_fn(|i| &ids[i]);
        let anys = self
            .types
            .get_disjoint_mut(refs)
            .map(|o| o.map(|v| &mut **v));

        T::mut_ref_from_anys(anys)
    }
}

impl HostDefined<dyn NativeObject> {
    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert_default<T: NativeObject + Default>(&mut self) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::<T>::default())
            .and_then(|t| {
                // triggers downcast from NativeObject to Any
                let t: Box<dyn Any> = t;
                t.downcast().ok()
            })
    }

    /// Insert a type into the [`HostDefined`].
    #[track_caller]
    pub fn insert<T: NativeObject>(&mut self, value: T) -> Option<Box<T>> {
        self.types
            .insert(TypeId::of::<T>(), Box::new(value))
            .and_then(|t| {
                // triggers downcast from NativeObject to Any
                let t: Box<dyn Any> = t;
                t.downcast().ok()
            })
    }

    /// Remove type T from [`HostDefined`], if it exists.
    ///
    /// Returns [`Some`] with the object if it exits, [`None`] otherwise.
    #[track_caller]
    pub fn remove<T: NativeObject>(&mut self) -> Option<Box<T>> {
        self.types.remove(&TypeId::of::<T>()).and_then(|t| {
            // triggers downcast from NativeObject to Any
            let t: Box<dyn Any> = t;
            t.downcast().ok()
        })
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get<T: NativeObject>(&self) -> Option<&T> {
        self.types
            .get(&TypeId::of::<T>())
            .map(Box::as_ref)
            .and_then(<dyn NativeObject>::downcast_ref::<T>)
    }

    /// Get type T from [`HostDefined`], if it exists.
    #[track_caller]
    pub fn get_mut<T: NativeObject>(&mut self) -> Option<&mut T> {
        self.types
            .get_mut(&TypeId::of::<T>())
            .map(Box::as_mut)
            .and_then(<dyn NativeObject>::downcast_mut::<T>)
    }

    /// Get a tuple of types from [`HostDefined`], returning `None` for the types that are not on the map.
    #[track_caller]
    pub fn get_many_mut<T, const SIZE: usize>(&mut self) -> T::NativeTupleMutRef<'_>
    where
        T: NativeTuple<SIZE>,
    {
        let ids = T::as_type_ids();
        let refs: [&TypeId; SIZE] = std::array::from_fn(|i| &ids[i]);
        let anys = self.types.get_disjoint_mut(refs).map(|o| {
            o.map(|v| {
                let v: &mut dyn Any = &mut **v;
                v
            })
        });

        T::mut_ref_from_anys(anys)
    }
}

impl<T: ?Sized> HostDefined<T> {
    /// Check if the [`HostDefined`] has type T.
    #[must_use]
    #[track_caller]
    pub fn has<U: 'static>(&self) -> bool {
        let id = TypeId::of::<U>();
        self.single.as_ref().is_some_and(|(key, _)| *key == id) || self.types.contains_key(&id)
    }

    /// Clears all the objects.
    #[track_caller]
    pub fn clear(&mut self) {
        self.single = None;
        self.types.clear();
    }
}

/// This trait represents a tuple of [`NativeObject`]s capable of being
/// used in [`HostDefined`].
///
/// This allows accessing multiple types from [`HostDefined`] at once.
pub trait NativeTuple<const SIZE: usize> {
    type NativeTupleMutRef<'a>;

    fn as_type_ids() -> [TypeId; SIZE];

    fn mut_ref_from_anys(anys: [Option<&'_ mut dyn Any>; SIZE]) -> Self::NativeTupleMutRef<'_>;
}

macro_rules! impl_native_tuple {
    ($size:literal $(,$name:ident)* ) => {
        impl<$($name: Any,)*> NativeTuple<$size> for ($($name,)*) {
            type NativeTupleMutRef<'a> = ($(Option<&'a mut $name>,)*);

            fn as_type_ids() -> [TypeId; $size] {
                [$(TypeId::of::<$name>(),)*]
            }

            #[allow(unused_variables, unused_mut, clippy::unused_unit)]
            fn mut_ref_from_anys(
                anys: [Option<&'_ mut dyn Any>; $size],
            ) -> Self::NativeTupleMutRef<'_> {
                let mut anys = anys.into_iter();
                ($(
                    anys.next().flatten().and_then(|v| v.downcast_mut::<$name>()),
                )*)
            }
        }
    }
}

impl_native_tuple!(0);
impl_native_tuple!(1, A);
impl_native_tuple!(2, A, B);
impl_native_tuple!(3, A, B, C);
impl_native_tuple!(4, A, B, C, D);
impl_native_tuple!(5, A, B, C, D, E);
impl_native_tuple!(6, A, B, C, D, E, F);
impl_native_tuple!(7, A, B, C, D, E, F, G);
impl_native_tuple!(8, A, B, C, D, E, F, G, H);
impl_native_tuple!(9, A, B, C, D, E, F, G, H, I);
impl_native_tuple!(10, A, B, C, D, E, F, G, H, I, J);
impl_native_tuple!(11, A, B, C, D, E, F, G, H, I, J, K);
impl_native_tuple!(12, A, B, C, D, E, F, G, H, I, J, K, L);
