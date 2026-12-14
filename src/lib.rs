//! Zberg core: arena handles, fine-grained signals, scopes, and a retained node tree.
//!
//! The public surface is intentionally small. Rendering, layout, styling, and
//! widgets live in other crates; this crate must stay headless and dependency-free.
//!
//! # Mental model
//!
//! - `signal` stores a value in an arena owned by the current [`Scope`].
//! - [`memo`] derives a value lazily and stops propagation when `PartialEq` says equal.
//! - Element builders create nodes in a retained tree; nothing is re-run on change.
//! - All handles are `Copy`, `!Send`, and become invalid when their scope is disposed.
//!
//! # Modules
//!
//! - [`reactive`]: signals, memos, effects, batching.
//! - [`scope`]: ownership and disposal.
//! - [`tree`]: retained node storage and traversal.
//! - [`view`]: builders used by `view!`.
//! - [`diagnostics`]: live arena counts for tests and devtools.

#![forbid(unsafe_code)]

mod arena;

pub mod diagnostics;
pub mod reactive;
pub mod scope;
pub mod tree;
pub mod view;

pub use reactive::{Effect, Memo, ReadSignal, Signal, batch, effect, memo, signal, untrack};
pub use scope::{Scope, create_scope, current_scope, dispose_scope, with_scope};
pub use tree::{Element, NodeKind, children, node_count, node_kind, node_text};
pub use view::{Container, TextSource, column, row, spacer, stack, text};

#[cfg(feature = "macros")]
pub use zberg_macros::view;
