//! Fine-grained signals. Writes propagate to memos and effects through the runtime.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use super::runtime::{self, BatchGuard, Owned, SignalSlot};
use crate::arena::Handle;

/// A readable and writable handle to a value in the current scope.
///
/// `Signal<T>` is `Copy`; cloning it is free and does not clone the value.
pub struct Signal<T> {
    id: Handle,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Signal<T> {
    pub(crate) fn from_id(id: Handle) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Signal<T> {}

impl<T> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Signal<T> {}

impl<T> std::hash::Hash for Signal<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Signal({:?})", self.id)
    }
}

/// A read-only view of a [`Signal`]. Components take this so they cannot write
/// to state they do not own.
pub struct ReadSignal<T>(Signal<T>);

impl<T: 'static> ReadSignal<T> {
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        runtime::signal_read(self.0.id, f)
    }
}

impl<T: Clone + 'static> ReadSignal<T> {
    pub fn get(&self) -> T {
        runtime::signal_read(self.0.id, |value: &T| value.clone())
    }
}

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ReadSignal<T> {}

impl<T> PartialEq for ReadSignal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> Eq for ReadSignal<T> {}

impl<T> fmt::Debug for ReadSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReadSignal({:?})", self.0.id)
    }
}

/// Create a signal in the current scope.
pub fn signal<T: 'static>(value: T) -> Signal<T> {
    runtime::with_rt(|rt| {
        let slot = Rc::new(SignalSlot {
            value: RefCell::new(Box::new(value)),
            version: Cell::new(0),
            subscribers: RefCell::new(Vec::new()),
        });
        let id = rt.signals.borrow_mut().insert(slot);
        rt.own(Owned::Signal(id));
        Signal::from_id(id)
    })
}

impl<T: 'static> Signal<T> {
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        runtime::signal_read(self.id, f)
    }

    pub fn set(&self, value: T) {
        self.update(|current| *current = value);
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        runtime::signal_write(self.id, f);
    }

    pub fn read_only(&self) -> ReadSignal<T> {
        ReadSignal(*self)
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn get(&self) -> T {
        runtime::signal_read(self.id, |value: &T| value.clone())
    }
}

/// Run `f` without registering dependencies, even if called inside a memo or effect.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::untrack(f)
}

/// Coalesce many writes into one flush.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    let _guard = BatchGuard::new();
    f()
}
