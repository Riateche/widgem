use {
    super::*,
    crate::declarative::{event::event_queue, tree::WidgetId, widgets::Layout},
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

#[test]
fn label_slot_ids_are_distinct() {
    let (a, b) = (LabelSlotId::new(), LabelSlotId::new());
    assert_ne!(a, b);
    assert_eq!(a, a);
}

#[test]
fn update_reports_slot_changes_as_accessibility_modified() {
    let (a, b) = (LabelSlotId::new(), LabelSlotId::new());
    let mut current = Accessibility::default();
    assert_eq!(current.label_for(), None);
    assert_eq!(current.labelled_by(), None);

    let mut label = Accessibility::default();
    label.set_label_for(Some(a));
    assert_eq!(current.update(&label), UpdateFlags::accessibility_modified);
    assert_eq!(current.label_for(), Some(a));
    assert_eq!(current.update(&label), UpdateFlags::empty());
    assert_eq!(
        format!("{current:?}"),
        format!("Accessibility(label_for={})", a.0)
    );

    let mut labelled = Accessibility::default();
    labelled.set_enabled(false);
    labelled.set_labelled_by(Some(a));
    assert_eq!(
        current.update(&labelled),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.label_for(), None);
    assert_eq!(current.labelled_by(), Some(a));
    assert_eq!(
        format!("{current:?}"),
        format!("Accessibility(disabled, labelled_by={})", a.0)
    );

    // A new slot is a change even though the rest is the same.
    labelled.set_labelled_by(Some(b));
    assert_eq!(
        current.update(&labelled),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.labelled_by(), Some(b));
}

#[test]
fn action_request_handlers_are_replaced_without_modification() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut new = Accessibility::default();
    new.action_request
        .add_before_handler(&ctx, |_: &mut Layout, _: Event<'_, ActionRequest>| {
            Ok(false)
        });
    new.action_request
        .add_after_handler(&ctx, |_: &mut Layout, _: Event<'_, ActionRequest>| Ok(()));
    assert_eq!(
        format!("{new:?}"),
        "Accessibility(before_action_request, after_action_request)"
    );

    let mut current = Accessibility::default();
    assert_eq!(current.update(&new), UpdateFlags::empty());
    assert_eq!(current.action_request.handler_counts(), (1, 1));
    assert_eq!(
        current.update(&Accessibility::default()),
        UpdateFlags::empty()
    );
    assert_eq!(current.action_request.handler_counts(), (0, 0));
}
