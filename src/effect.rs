//! Side effects that rerun when their dependencies change.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use crate::arena::Handle;
use crate::runtime::{self, CompRef, EffectSlot, Owned};

/// A handle to a running effect.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Effect(Handle);

impl fmt::Debug for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Effect({:?})", self.0)
    }
}

/// Create an effect in the current scope and run it once immediately.
pub fn effect(f: impl Fn() + 'static) -> Effect {
    runtime::with_rt(|rt| {
        let slot = Rc::new(EffectSlot {
            f: RefCell::new(Some(Box::new(f))),
            deps: RefCell::new(Vec::new()),
            scheduled: Cell::new(false),
        });
        let id = rt.effects.borrow_mut().insert(slot);
        rt.own(Owned::Effect(id));
        rt.mark_dirty(CompRef::Effect(id));
        rt.flush();
        Effect(id)
    })
}
