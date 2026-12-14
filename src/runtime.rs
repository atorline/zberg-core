//! Single-threaded reactive runtime: storage, dependency tracking, and flush.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::arena::{Arena, Handle};
use crate::tree::NodeRecord;

pub(crate) type SignalId = Handle;
pub(crate) type MemoId = Handle;
pub(crate) type EffectId = Handle;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CompRef {
    Memo(MemoId),
    Effect(EffectId),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Dep {
    Signal(SignalId),
    Memo(MemoId),
}

pub(crate) struct SignalSlot {
    pub value: RefCell<Box<dyn Any>>,
    pub version: Cell<u64>,
    pub subscribers: RefCell<Vec<CompRef>>,
}

pub(crate) type ComputeFn = Box<dyn Fn() -> Box<dyn Any>>;
pub(crate) type EqFn = Box<dyn Fn(&dyn Any, &dyn Any) -> bool>;

pub(crate) struct MemoSlot {
    pub value: RefCell<Option<Box<dyn Any>>>,
    pub compute: RefCell<Option<ComputeFn>>,
    pub eq: EqFn,
    pub deps: RefCell<Vec<Dep>>,
    pub subscribers: RefCell<Vec<CompRef>>,
    pub dirty: Cell<bool>,
}

pub(crate) struct EffectSlot {
    pub f: RefCell<Option<Box<dyn Fn()>>>,
    pub deps: RefCell<Vec<Dep>>,
    pub scheduled: Cell<bool>,
}

#[derive(Clone, Copy)]
pub(crate) enum Owned {
    Signal(SignalId),
    Memo(MemoId),
    Effect(EffectId),
    Node(Handle),
}

pub(crate) struct ScopeSlot {
    pub parent: Option<Handle>,
    pub children: Vec<Handle>,
    pub owned: Vec<Owned>,
    pub alive: bool,
}

pub(crate) struct Runtime {
    pub signals: RefCell<Arena<Rc<SignalSlot>>>,
    pub memos: RefCell<Arena<Rc<MemoSlot>>>,
    pub effects: RefCell<Arena<Rc<EffectSlot>>>,
    pub scopes: RefCell<Arena<ScopeSlot>>,
    pub nodes: RefCell<Arena<NodeRecord>>,
    pub texts: RefCell<Arena<String>>,
    pending_memos: RefCell<Vec<MemoId>>,
    pending_effects: RefCell<Vec<EffectId>>,
    batch_depth: Cell<u32>,
    flushing: Cell<bool>,
    pub current_scope: Cell<Handle>,
}

impl Runtime {
    fn new() -> Self {
        let mut scopes = Arena::new();
        let root = scopes.insert(ScopeSlot {
            parent: None,
            children: Vec::new(),
            owned: Vec::new(),
            alive: true,
        });
        Self {
            signals: RefCell::new(Arena::new()),
            memos: RefCell::new(Arena::new()),
            effects: RefCell::new(Arena::new()),
            scopes: RefCell::new(scopes),
            nodes: RefCell::new(Arena::new()),
            texts: RefCell::new(Arena::new()),
            pending_memos: RefCell::new(Vec::new()),
            pending_effects: RefCell::new(Vec::new()),
            batch_depth: Cell::new(0),
            flushing: Cell::new(false),
            current_scope: Cell::new(root),
        }
    }

    pub fn signal_slot(&self, id: SignalId) -> Rc<SignalSlot> {
        self.signals
            .borrow()
            .get(id)
            .cloned()
            .unwrap_or_else(|e| panic!("signal handle is dead: {e}"))
    }

    pub fn memo_slot(&self, id: MemoId) -> Rc<MemoSlot> {
        self.memos
            .borrow()
            .get(id)
            .cloned()
            .unwrap_or_else(|e| panic!("memo handle is dead: {e}"))
    }

    pub fn try_memo_slot(&self, id: MemoId) -> Option<Rc<MemoSlot>> {
        self.memos.borrow().get(id).ok().cloned()
    }

    pub fn try_effect_slot(&self, id: EffectId) -> Option<Rc<EffectSlot>> {
        self.effects.borrow().get(id).ok().cloned()
    }

    pub fn own(&self, owned: Owned) {
        let scope = self.current_scope.get();
        let mut scopes = self.scopes.borrow_mut();
        let slot = scopes
            .get_mut(scope)
            .unwrap_or_else(|e| panic!("current scope is dead: {e}"));
        slot.owned.push(owned);
    }

    pub fn push_scope(&self, parent: Option<Handle>) -> Handle {
        let mut scopes = self.scopes.borrow_mut();
        let id = scopes.insert(ScopeSlot {
            parent,
            children: Vec::new(),
            owned: Vec::new(),
            alive: true,
        });
        if let Some(parent) = parent
            && let Ok(slot) = scopes.get_mut(parent)
        {
            slot.children.push(id);
        }
        id
    }

    pub fn dispose_scope(&self, id: Handle) {
        let (children, owned, parent) = {
            let mut scopes = self.scopes.borrow_mut();
            let Ok(slot) = scopes.get_mut(id) else {
                return;
            };
            if !slot.alive {
                return;
            }
            slot.alive = false;
            (
                std::mem::take(&mut slot.children),
                std::mem::take(&mut slot.owned),
                slot.parent,
            )
        };

        for child in children {
            self.dispose_scope(child);
        }
        for item in owned {
            self.remove_owned(item);
        }
        if let Some(parent) = parent
            && let Ok(slot) = self.scopes.borrow_mut().get_mut(parent)
        {
            slot.children.retain(|c| *c != id);
        }
        let _ = self.scopes.borrow_mut().remove(id);
    }

    fn remove_owned(&self, owned: Owned) {
        match owned {
            Owned::Signal(id) => {
                let _ = self.signals.borrow_mut().remove(id);
            }
            Owned::Memo(id) => {
                if let Some(slot) = self.try_memo_slot(id) {
                    let deps = std::mem::take(&mut *slot.deps.borrow_mut());
                    self.unsubscribe(&deps, CompRef::Memo(id));
                }
                let _ = self.memos.borrow_mut().remove(id);
            }
            Owned::Effect(id) => {
                if let Some(slot) = self.try_effect_slot(id) {
                    let deps = std::mem::take(&mut *slot.deps.borrow_mut());
                    self.unsubscribe(&deps, CompRef::Effect(id));
                }
                let _ = self.effects.borrow_mut().remove(id);
            }
            Owned::Node(id) => {
                let mut nodes = self.nodes.borrow_mut();
                crate::tree::detach_locked(&mut nodes, id);
                let text = nodes.get(id).ok().and_then(|node| match node.text {
                    Some(crate::tree::TextRef::Static(text)) => Some(text),
                    _ => None,
                });
                if let Some(text) = text {
                    let _ = self.texts.borrow_mut().remove(text);
                }
                let _ = nodes.remove(id);
            }
        }
    }

    pub fn unsubscribe(&self, deps: &[Dep], who: CompRef) {
        for dep in deps {
            match dep {
                Dep::Signal(id) => {
                    if let Ok(slot) = self.signals.borrow().get(*id) {
                        slot.subscribers.borrow_mut().retain(|c| *c != who);
                    }
                }
                Dep::Memo(id) => {
                    if let Ok(slot) = self.memos.borrow().get(*id) {
                        slot.subscribers.borrow_mut().retain(|c| *c != who);
                    }
                }
            }
        }
    }

    pub fn mark_dirty(&self, who: CompRef) {
        match who {
            CompRef::Memo(id) => {
                if let Some(slot) = self.try_memo_slot(id)
                    && !slot.dirty.get()
                {
                    slot.dirty.set(true);
                    self.pending_memos.borrow_mut().push(id);
                }
            }
            CompRef::Effect(id) => {
                if let Some(slot) = self.try_effect_slot(id)
                    && !slot.scheduled.get()
                {
                    slot.scheduled.set(true);
                    self.pending_effects.borrow_mut().push(id);
                }
            }
        }
    }

    pub fn stats(&self) -> crate::diagnostics::Stats {
        crate::diagnostics::Stats {
            signals: self.signals.borrow().len(),
            memos: self.memos.borrow().len(),
            effects: self.effects.borrow().len(),
            nodes: self.nodes.borrow().len(),
        }
    }

    pub fn batch_depth(&self) -> u32 {
        self.batch_depth.get()
    }

    pub fn enter_batch(&self) {
        self.batch_depth.set(self.batch_depth.get() + 1);
    }

    pub fn leave_batch(&self) {
        let next = self.batch_depth.get().saturating_sub(1);
        self.batch_depth.set(next);
        if next == 0 {
            self.flush();
        }
    }

    pub fn flush(&self) {
        if self.flushing.get() {
            return;
        }
        self.flushing.set(true);
        let _guard = FlushGuard { rt: self };
        let mut rounds = 0;
        loop {
            rounds += 1;
            if rounds > 100 {
                panic!("reactive cycle: more than 100 flush rounds");
            }
            let memos = std::mem::take(&mut *self.pending_memos.borrow_mut());
            for memo in memos {
                compute_memo(self, memo);
            }
            let effects = std::mem::take(&mut *self.pending_effects.borrow_mut());
            for effect in effects {
                run_effect(self, effect);
            }
            if self.pending_memos.borrow().is_empty() && self.pending_effects.borrow().is_empty() {
                break;
            }
        }
    }
}

struct FlushGuard<'a> {
    rt: &'a Runtime,
}

impl Drop for FlushGuard<'_> {
    fn drop(&mut self) {
        self.rt.flushing.set(false);
    }
}

thread_local! {
    static RT: Runtime = Runtime::new();
    static CURRENT: Cell<Option<CompRef>> = const { Cell::new(None) };
    static DEPS: RefCell<Vec<Dep>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn with_rt<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RT.with(f)
}

pub(crate) fn current_comp() -> Option<CompRef> {
    CURRENT.with(Cell::get)
}

fn set_current(comp: Option<CompRef>) {
    CURRENT.with(|c| c.set(comp));
}

fn clear_deps() {
    DEPS.with(|d| d.borrow_mut().clear());
}

fn take_deps() -> Vec<Dep> {
    DEPS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// Register a dependency for the currently running computation, if any.
pub(crate) fn track(dep: Dep, subscribers: &RefCell<Vec<CompRef>>) {
    let Some(current) = current_comp() else {
        return;
    };
    {
        let mut subs = subscribers.borrow_mut();
        if !subs.contains(&current) {
            subs.push(current);
        }
    }
    DEPS.with(|deps| {
        let mut deps = deps.borrow_mut();
        if !deps.contains(&dep) {
            deps.push(dep);
        }
    });
}

pub(crate) fn signal_read<T: 'static, R>(id: SignalId, f: impl FnOnce(&T) -> R) -> R {
    with_rt(|rt| {
        let slot = rt.signal_slot(id);
        track(Dep::Signal(id), &slot.subscribers);
        let value = slot.value.borrow();
        let typed = value.downcast_ref::<T>().unwrap_or_else(|| {
            panic!(
                "signal type mismatch: expected {}",
                std::any::type_name::<T>()
            )
        });
        f(typed)
    })
}

pub(crate) fn signal_write<T: 'static>(id: SignalId, f: impl FnOnce(&mut T)) {
    let slot = with_rt(|rt| rt.signal_slot(id));
    {
        let mut value = slot.value.borrow_mut();
        let typed = value.downcast_mut::<T>().unwrap_or_else(|| {
            panic!(
                "signal type mismatch: expected {}",
                std::any::type_name::<T>()
            )
        });
        f(typed);
    }
    slot.version.set(slot.version.get().wrapping_add(1));
    let subscribers = slot.subscribers.borrow().clone();
    with_rt(|rt| {
        for who in subscribers {
            rt.mark_dirty(who);
        }
    });
    maybe_flush();
}

pub(crate) fn memo_read<T: Clone + 'static>(id: MemoId) -> T {
    with_rt(|rt| {
        if current_comp() == Some(CompRef::Memo(id)) {
            panic!("memo cycle detected while reading its own value");
        }
        let slot = rt.memo_slot(id);
        track(Dep::Memo(id), &slot.subscribers);
        if slot.dirty.get() {
            compute_memo(rt, id);
        }
        let value = slot.value.borrow();
        value
            .as_ref()
            .unwrap_or_else(|| panic!("memo has no value"))
            .downcast_ref::<T>()
            .unwrap_or_else(|| {
                panic!(
                    "memo type mismatch: expected {}",
                    std::any::type_name::<T>()
                )
            })
            .clone()
    })
}

pub(crate) fn compute_memo(rt: &Runtime, id: MemoId) {
    let Some(slot) = rt.try_memo_slot(id) else {
        return;
    };
    if !slot.dirty.get() {
        return;
    }

    let old_deps = std::mem::take(&mut *slot.deps.borrow_mut());
    rt.unsubscribe(&old_deps, CompRef::Memo(id));

    let Some(compute) = slot.compute.borrow_mut().take() else {
        return;
    };

    let previous = current_comp();
    set_current(Some(CompRef::Memo(id)));
    clear_deps();
    let new_value = compute();
    let new_deps = take_deps();
    set_current(previous);

    *slot.compute.borrow_mut() = Some(compute);
    *slot.deps.borrow_mut() = new_deps;
    slot.dirty.set(false);

    let changed = match slot.value.borrow().as_ref() {
        None => true,
        Some(old) => !(slot.eq)(old.as_ref(), new_value.as_ref()),
    };

    if changed {
        *slot.value.borrow_mut() = Some(new_value);
        let subscribers = slot.subscribers.borrow().clone();
        for who in subscribers {
            rt.mark_dirty(who);
        }
    }
}

pub(crate) fn run_effect(rt: &Runtime, id: EffectId) {
    let Some(slot) = rt.try_effect_slot(id) else {
        return;
    };
    if !slot.scheduled.get() {
        return;
    }
    slot.scheduled.set(false);

    let old_deps = std::mem::take(&mut *slot.deps.borrow_mut());
    rt.unsubscribe(&old_deps, CompRef::Effect(id));

    let Some(f) = slot.f.borrow_mut().take() else {
        return;
    };

    let previous = current_comp();
    set_current(Some(CompRef::Effect(id)));
    clear_deps();
    f();
    let new_deps = take_deps();
    set_current(previous);

    *slot.f.borrow_mut() = Some(f);
    *slot.deps.borrow_mut() = new_deps;
}

pub(crate) fn untrack<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(Option<CompRef>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|current| current.set(self.0));
        }
    }
    let previous = current_comp();
    set_current(None);
    let _restore = Restore(previous);
    f()
}

pub(crate) fn maybe_flush() {
    with_rt(|rt| {
        if rt.batch_depth() == 0 {
            rt.flush();
        }
    });
}

pub struct BatchGuard;

impl BatchGuard {
    pub(crate) fn new() -> Self {
        with_rt(|rt| rt.enter_batch());
        Self
    }
}

impl Drop for BatchGuard {
    fn drop(&mut self) {
        with_rt(|rt| rt.leave_batch());
    }
}
