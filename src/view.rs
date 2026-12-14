//! Element builders. These know nothing about layout or painting.

use crate::memo::{Memo, memo};
use crate::runtime::with_rt;
use crate::signal::ReadSignal;
use crate::tree::{Element, NodeKind, TextRef, append_child, create_node};

/// Static or reactive text content.
pub enum TextSource {
    Static(String),
    Bound(ReadSignal<String>),
    Memo(Memo<String>),
}

impl From<&str> for TextSource {
    fn from(value: &str) -> Self {
        Self::Static(value.to_owned())
    }
}

impl From<String> for TextSource {
    fn from(value: String) -> Self {
        Self::Static(value)
    }
}

impl From<ReadSignal<String>> for TextSource {
    fn from(value: ReadSignal<String>) -> Self {
        Self::Bound(value)
    }
}

impl From<Memo<String>> for TextSource {
    fn from(value: Memo<String>) -> Self {
        Self::Memo(value)
    }
}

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

/// Create a text node. A bound source is stored as a memo so later renders can
/// read the latest value without rebuilding the tree.
pub fn text(content: impl Into<TextSource>) -> Element {
    match content.into() {
        TextSource::Static(value) => {
            let id = with_rt(|rt| rt.texts.borrow_mut().insert(value));
            create_node(NodeKind::Text, Some(TextRef::Static(id)))
        }
        TextSource::Bound(read) => {
            let derived = memo(move || read.get());
            create_node(NodeKind::Text, Some(TextRef::Memo(derived.id())))
        }
        TextSource::Memo(derived) => create_node(NodeKind::Text, Some(TextRef::Memo(derived.id()))),
    }
}

pub fn spacer() -> Element {
    create_node(NodeKind::Spacer, None)
}
