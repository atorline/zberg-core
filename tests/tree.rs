use zberg_core::{
    NodeKind, children, column, node_kind, node_text, row, signal, spacer, stack, text, view,
};

#[test]
fn builders_attach_in_order() {
    let root = column()
        .child(text("a"))
        .child(text("b"))
        .child(spacer())
        .build();
    let kids = children(root);
    assert_eq!(kids.len(), 3);
    assert_eq!(node_text(kids[0]).as_deref(), Some("a"));
    assert_eq!(node_text(kids[1]).as_deref(), Some("b"));
    assert_eq!(node_kind(kids[2]), Some(NodeKind::Spacer));
}

#[test]
fn view_macro_builds_nested_elements() {
    let root = view! {
        <column>
            <text>{"hello"}</text>
            <row>
                <text>{"a"}</text>
                <spacer />
            </row>
        </column>
    };
    assert_eq!(node_kind(root), Some(NodeKind::Column));
    let kids = children(root);
    assert_eq!(kids.len(), 2);
    assert_eq!(node_text(kids[0]).as_deref(), Some("hello"));
    assert_eq!(node_kind(kids[1]), Some(NodeKind::Row));
    let nested = children(kids[1]);
    assert_eq!(nested.len(), 2);
    assert_eq!(node_text(nested[0]).as_deref(), Some("a"));
}

#[test]
fn bound_text_tracks_signal() {
    let name = signal("Zberg".to_string());
    let read = name.read_only();
    let root = view! {
        <stack>
            <text>{read}</text>
        </stack>
    };
    let label = children(root)[0];
    assert_eq!(node_text(label).as_deref(), Some("Zberg"));
    name.set("Atorline".to_string());
    assert_eq!(node_text(label).as_deref(), Some("Atorline"));
}

#[allow(non_snake_case)]
fn Badge() -> zberg_core::Element {
    text("badge")
}

#[test]
fn component_without_props() {
    let root = view! {
        <column>
            <Badge />
        </column>
    };
    let badge = children(root)[0];
    assert_eq!(node_text(badge).as_deref(), Some("badge"));
}

#[test]
fn stack_and_row_kinds() {
    let root = stack().child(row().build()).build();
    assert_eq!(node_kind(root), Some(NodeKind::Stack));
    assert_eq!(node_kind(children(root)[0]), Some(NodeKind::Row));
}

#[test]
fn empty_container_builds() {
    let root = column().build();
    assert!(children(root).is_empty());
}
