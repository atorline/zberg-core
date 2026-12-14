//! Public element construction API. This is the path used by `view!`.

mod container;
mod text;

pub use container::{Container, column, row, stack};
pub use text::{TextSource, text};

use crate::tree::{Element, NodeKind, create_node};

/// An empty leaf. Spacing lives in the layout style, not in the node.
pub fn spacer() -> Element {
    create_node(NodeKind::Spacer, None)
}
