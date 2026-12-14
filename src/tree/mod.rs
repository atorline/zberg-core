//! Retained node tree. Nodes are created once; nothing here knows about layout,
//! painting, or events.

pub(crate) mod node;

pub use node::NODE_RECORD_SIZE;
pub(crate) use node::{NodeRecord, TextRef, append_child, create_node, detach_locked};

use crate::arena::Handle;
use crate::reactive::runtime::{memo_read, with_rt};

pub(crate) type NodeId = Handle;

/// Opaque, `Copy` handle to a fragment root in the tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Element(pub(crate) NodeId);

impl Element {
    pub(crate) fn from_id(id: NodeId) -> Self {
        Self(id)
    }
}

/// What a node draws. Layout and styling arrive in later milestones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    Row,
    Column,
    Stack,
    Text,
    Spacer,
}

/// Children in document order.
pub fn children(element: Element) -> Vec<Element> {
    with_rt(|rt| {
        let nodes = rt.nodes.borrow();
        let mut out = Vec::new();
        let mut cursor = match nodes.get(element.0) {
            Ok(node) => node.first_child,
            Err(_) => return out,
        };
        while let Some(id) = cursor {
            out.push(Element::from_id(id));
            cursor = nodes.get(id).ok().and_then(|node| node.next);
        }
        out
    })
}

pub fn node_kind(element: Element) -> Option<NodeKind> {
    with_rt(|rt| rt.nodes.borrow().get(element.0).ok().map(|node| node.kind))
}

/// Resolve the text of a text node, including a bound signal or memo.
pub fn node_text(element: Element) -> Option<String> {
    let text_ref = with_rt(|rt| {
        rt.nodes
            .borrow()
            .get(element.0)
            .ok()
            .and_then(|node| match &node.text {
                Some(TextRef::Static(id)) => Some(TextRef::Static(*id)),
                Some(TextRef::Memo(id)) => Some(TextRef::Memo(*id)),
                None => None,
            })
    })?;

    match text_ref {
        TextRef::Static(id) => with_rt(|rt| rt.texts.borrow().get(id).ok().cloned()),
        TextRef::Memo(id) => Some(memo_read::<String>(id)),
    }
}

pub fn node_count() -> usize {
    with_rt(|rt| rt.nodes.borrow().len())
}
