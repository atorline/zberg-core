//! Retained node tree. Nodes are created once; nothing here knows about layout,
//! painting, or events.

use crate::arena::Handle;
use crate::runtime::with_rt;

pub(crate) type NodeId = Handle;

/// Opaque, `Copy` handle to a fragment root in the tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Element(NodeId);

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

pub(crate) enum TextRef {
    Static(Handle),
    Memo(Handle),
}

pub(crate) struct NodeRecord {
    pub parent: Option<NodeId>,
    pub first_child: Option<NodeId>,
    pub last_child: Option<NodeId>,
    pub prev: Option<NodeId>,
    pub next: Option<NodeId>,
    pub kind: NodeKind,
    pub text: Option<TextRef>,
}

impl NodeRecord {
    fn new(kind: NodeKind, text: Option<TextRef>) -> Self {
        Self {
            parent: None,
            first_child: None,
            last_child: None,
            prev: None,
            next: None,
            kind,
            text,
        }
    }
}

/// Size of one node record. The budget is 192 bytes; this is asserted in tests.
pub const NODE_RECORD_SIZE: usize = std::mem::size_of::<NodeRecord>();
const _: () = assert!(NODE_RECORD_SIZE <= 192, "NodeRecord budget is 192 bytes");

pub(crate) fn create_node(kind: NodeKind, text: Option<TextRef>) -> Element {
    with_rt(|rt| {
        let id = {
            let mut nodes = rt.nodes.borrow_mut();
            nodes.insert(NodeRecord::new(kind, text))
        };
        rt.own(crate::runtime::Owned::Node(id));
        Element::from_id(id)
    })
}

/// Attach `child` as the last child of `parent`. Detaches it from any previous
/// parent and rejects cycles.
pub(crate) fn append_child(parent: Element, child: Element) {
    if parent == child {
        panic!("cannot attach a node to itself");
    }
    with_rt(|rt| {
        let mut nodes = rt.nodes.borrow_mut();

        // Cycle check: walk up from the parent.
        let mut cursor = Some(parent.0);
        while let Some(id) = cursor {
            if id == child.0 {
                panic!("cannot attach an ancestor as a child");
            }
            cursor = nodes.get(id).ok().and_then(|node| node.parent);
        }

        detach_locked(&mut nodes, child.0);

        let parent_record = nodes
            .get_mut(parent.0)
            .unwrap_or_else(|e| panic!("parent handle is dead: {e}"));
        let previous_last = parent_record.last_child;
        parent_record.last_child = Some(child.0);
        if parent_record.first_child.is_none() {
            parent_record.first_child = Some(child.0);
        }

        let child_record = nodes
            .get_mut(child.0)
            .unwrap_or_else(|e| panic!("child handle is dead: {e}"));
        child_record.parent = Some(parent.0);
        child_record.prev = previous_last;
        child_record.next = None;

        if let Some(previous) = previous_last
            && let Ok(record) = nodes.get_mut(previous)
        {
            record.next = Some(child.0);
        }
    });
}

pub(crate) fn detach_locked(nodes: &mut crate::arena::Arena<NodeRecord>, id: NodeId) {
    let (parent, prev, next) = match nodes.get(id) {
        Ok(node) => (node.parent, node.prev, node.next),
        Err(_) => return,
    };
    if let Some(prev) = prev
        && let Ok(record) = nodes.get_mut(prev)
    {
        record.next = next;
    }
    if let Some(next) = next
        && let Ok(record) = nodes.get_mut(next)
    {
        record.prev = prev;
    }
    if let Some(parent) = parent
        && let Ok(record) = nodes.get_mut(parent)
    {
        if record.first_child == Some(id) {
            record.first_child = next;
        }
        if record.last_child == Some(id) {
            record.last_child = prev;
        }
    }
    if let Ok(record) = nodes.get_mut(id) {
        record.parent = None;
        record.prev = None;
        record.next = None;
    }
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
        TextRef::Memo(id) => Some(crate::runtime::memo_read::<String>(id)),
    }
}

pub fn node_count() -> usize {
    with_rt(|rt| rt.nodes.borrow().len())
}
