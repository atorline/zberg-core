//! Headless harness for Zberg. Mounts a tree, lets tests query text and nodes,
//! and offers a counting allocator for leak checks. No window, no renderer.

use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use zberg_core::scope::{Scope, create_scope, dispose_scope, with_scope};
use zberg_core::tree::{Element, children, node_kind, node_text};

/// Install with `#[global_allocator]` in the test binary that needs leak checks.
pub struct CountingAlloc;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            LIVE.fetch_add(new_size - layout.size(), Ordering::Relaxed);
        } else {
            LIVE.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
        }
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

pub fn live_bytes() -> usize {
    LIVE.load(Ordering::Relaxed)
}

pub fn alloc_count() -> usize {
    ALLOCS.load(Ordering::Relaxed)
}

/// A mounted tree plus its owning scope.
pub struct Mounted {
    pub root: Element,
    scope: Scope,
}

impl Mounted {
    pub fn texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.walk(|node| {
            if let Some(text) = node_text(node) {
                out.push(text);
            }
        });
        out
    }

    pub fn find_text(&self, needle: &str) -> Option<Element> {
        let mut found = None;
        self.walk(|node| {
            if found.is_none()
                && let Some(text) = node_text(node)
                && text.contains(needle)
            {
                found = Some(node);
            }
        });
        found
    }

    pub fn node_count(&self) -> usize {
        let mut count = 0;
        self.walk(|_| count += 1);
        count
    }

    pub fn root_kind(&self) -> Option<zberg_core::NodeKind> {
        node_kind(self.root)
    }

    pub fn dispose(self) {
        dispose_scope(self.scope);
    }

    fn walk(&self, mut visit: impl FnMut(Element)) {
        let mut stack = vec![self.root];
        while let Some(node) = stack.pop() {
            visit(node);
            let mut kids = children(node);
            kids.reverse();
            stack.extend(kids);
        }
    }
}

/// Mount a view in a fresh scope.
pub fn mount(view: impl FnOnce() -> Element) -> Mounted {
    let scope = create_scope();
    let root = with_scope(scope, view);
    Mounted { root, scope }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zberg_core::{column, text};

    #[test]
    fn mount_and_find_text() {
        let app = mount(|| column().child(text("hello")).child(text("world")).build());
        assert_eq!(app.node_count(), 3);
        assert!(app.find_text("world").is_some());
        assert_eq!(app.texts(), vec!["hello".to_string(), "world".to_string()]);
        app.dispose();
    }
}
