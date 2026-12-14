//! Derived, lazily recomputed values. Equality stops downstream propagation.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::arena::Handle;
use crate::runtime::{self, MemoSlot, Owned};

/// A derived value. `Memo<T>` is `Copy` and lazily recomputes when dirty.
pub struct Memo<T> {
    id: Handle,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Memo<T> {
    pub(crate) fn from_id(id: Handle) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }

    pub(crate) fn id(&self) -> Handle {
        self.id
    }
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Memo<T> {}

impl<T> PartialEq for Memo<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Memo<T> {}

impl<T> std::hash::Hash for Memo<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T> fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Memo({:?})", self.id)
    }
}

/// Create a memo in the current scope. The closure runs immediately once to
/// establish dependencies.
pub fn memo<T: PartialEq + Clone + 'static>(f: impl Fn() -> T + 'static) -> Memo<T> {
    runtime::with_rt(|rt| {
        let slot = Rc::new(MemoSlot {
            value: RefCell::new(None),
            compute: RefCell::new(Some(Box::new(move || Box::new(f()) as Box<dyn Any>))),
            eq: Box::new(|a: &dyn Any, b: &dyn Any| {
                let a = a.downcast_ref::<T>().expect("memo equality type mismatch");
                let b = b.downcast_ref::<T>().expect("memo equality type mismatch");
                a == b
            }),
            deps: RefCell::new(Vec::new()),
            subscribers: RefCell::new(Vec::new()),
            dirty: Cell::new(true),
        });
        let id = rt.memos.borrow_mut().insert(slot);
        rt.own(Owned::Memo(id));
        runtime::compute_memo(rt, id);
        Memo::from_id(id)
    })
}

impl<T: Clone + 'static> Memo<T> {
    pub fn get(&self) -> T {
        runtime::memo_read(self.id)
    }

    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let value = self.get();
        f(&value)
    }
}
