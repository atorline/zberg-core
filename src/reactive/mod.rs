//! Fine-grained reactivity: signals, memos, effects, batching.
//!
//! Everything here is single-threaded and owned by the current [`crate::Scope`].

mod effect;
mod memo;
pub(crate) mod runtime;
mod signal;

pub use effect::{Effect, effect};
pub use memo::{Memo, memo};
pub use signal::{ReadSignal, Signal, batch, signal, untrack};
