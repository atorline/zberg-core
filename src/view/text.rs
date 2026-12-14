//! Text sources and text leaf construction.

use crate::reactive::runtime::with_rt;
use crate::reactive::{Memo, ReadSignal, memo};
use crate::tree::{Element, NodeKind, TextRef, create_node};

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
