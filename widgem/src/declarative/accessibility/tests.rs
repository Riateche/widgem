use {
    super::*,
    accesskit::{Node, Role},
};

#[test]
fn accessibility_is_enabled_by_default() {
    assert!(Accessibility::default().is_enabled());
    assert_eq!(format!("{:?}", Accessibility::default()), "Accessibility");
}

#[test]
fn update_reports_only_changes() {
    let mut current = Accessibility::default();
    assert_eq!(
        current.update(&Accessibility::default()),
        UpdateFlags::empty()
    );

    let mut disabled = Accessibility::default();
    disabled.set_enabled(false);
    assert_eq!(
        current.update(&disabled),
        UpdateFlags::accessibility_modified
    );
    assert!(!current.is_enabled());
    assert_eq!(format!("{current:?}"), "Accessibility(disabled)");
    assert_eq!(current.update(&disabled), UpdateFlags::empty());
}

#[test]
fn single_node_converts_into_nodes() {
    let node = Node::new(Role::Button);
    let nodes = AccessibilityNodes::from(node.clone());
    assert_eq!(nodes.primary(), &node);
    assert!(nodes.children().is_empty());
    assert_eq!(nodes.text_selection(), None);
}

#[test]
fn additional_nodes_keep_their_order() {
    let position = TextPosition {
        node: NodeKey(7),
        character_index: 2,
    };
    let selection = TextSelection {
        anchor: position,
        focus: position,
    };
    let nodes = AccessibilityNodes::new(Node::new(Role::Label))
        .with_child(NodeKey(7), Node::new(Role::TextRun))
        .unwrap()
        .with_child(NodeKey(3), Node::new(Role::TextRun))
        .unwrap()
        .with_text_selection(selection);
    let keys: Vec<NodeKey> = nodes.children().iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, [NodeKey(7), NodeKey(3)]);
    assert_eq!(nodes.text_selection(), Some(selection));
}

#[test]
fn additional_node_with_duplicate_key_is_rejected() {
    let nodes = AccessibilityNodes::new(Node::new(Role::Label))
        .with_child(NodeKey(1), Node::new(Role::TextRun))
        .unwrap();
    let error = nodes
        .with_child(NodeKey(1), Node::new(Role::TextRun))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "duplicate key of an additional accessibility node: NodeKey(1)"
    );
}
