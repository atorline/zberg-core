//! Layout containers. Layout itself arrives in M2.

use crate::tree::{Element, NodeKind, append_child, create_node};

/// A container under construction. Call [`Container::build`] to attach it to the tree.
pub struct Container {
    kind: NodeKind,
    children: Vec<Element>,
}

impl Container {
    fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            children: Vec::new(),
        }
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(children);
        self
    }

    pub fn build(self) -> Element {
        let element = create_node(self.kind, None);
        for child in self.children {
            append_child(element, child);
        }
        element
    }
}

pub fn row() -> Container {
    Container::new(NodeKind::Row)
}

pub fn column() -> Container {
    Container::new(NodeKind::Column)
}

pub fn stack() -> Container {
    Container::new(NodeKind::Stack)
}
