use super::bindings::Bindings;
use boa_gc::{Finalize, GcRefCell, Trace};

use crate::JsValue;

#[derive(Debug, Trace, Finalize)]
#[repr(C)]
pub(crate) struct LexicalEnvironment {
    bindings: GcRefCell<Bindings>,
}

impl LexicalEnvironment {
    /// Creates a new `LexicalEnvironment`.
    pub(crate) fn new(bindings: u32) -> Self {
        Self {
            bindings: GcRefCell::new(Bindings::new(bindings as usize)),
        }
    }

    /// Gets the binding value from the environment by it's index.
    ///
    /// # Panics
    ///
    /// Panics if the binding value is out of range or not initialized.
    #[track_caller]
    #[inline]
    pub(crate) fn get(&self, index: u32) -> Option<JsValue> {
        self.bindings.borrow().get(index)
    }

    /// Sets the binding value from the environment by index.
    ///
    /// # Panics
    ///
    /// Panics if the binding value is out of range.
    #[track_caller]
    #[inline]
    pub(crate) fn set(&self, index: u32, value: JsValue) {
        self.bindings.borrow_mut().set(index, value);
    }
}
