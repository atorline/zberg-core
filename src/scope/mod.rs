//! Scope ownership. Signals, memos, effects, and nodes belong to a scope and die
//! with it.

use crate::arena::Handle;
use crate::reactive::runtime;

/// A handle to an ownership scope.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Scope(Handle);

/// The scope that new signals and memos are attached to.
pub fn current_scope() -> Scope {
    runtime::with_rt(|rt| Scope(rt.current_scope.get()))
}

/// Create a child of the current scope and make it current for `f`.
pub fn with_scope<R>(scope: Scope, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Handle>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(previous) = self.0 {
                runtime::with_rt(|rt| rt.current_scope.set(previous));
            }
        }
    }

    let previous = runtime::with_rt(|rt| {
        let previous = rt.current_scope.get();
        rt.current_scope.set(scope.0);
        previous
    });
    let _restore = Restore(Some(previous));
    f()
}

/// Create a child scope of the current one.
pub fn create_scope() -> Scope {
    runtime::with_rt(|rt| {
        let parent = rt.current_scope.get();
        Scope(rt.push_scope(Some(parent)))
    })
}

/// Dispose a scope and everything it owns, recursively. Handles created inside
/// become dead and panic on access.
pub fn dispose_scope(scope: Scope) {
    runtime::with_rt(|rt| rt.dispose_scope(scope.0));
}
