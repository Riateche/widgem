use {
    super::*,
    crate::{event::event_queue, tree::WidgetId, widget_ref::WidgetRef, widgets::Block},
    accesskit::{Node, Role},
};

#[test]
fn accessibility_is_enabled_by_default() {
    assert!(Accessibility::default().is_enabled());
    assert_eq!(
        format!("{:?}", Accessibility::default()),
        "Accessibility { is_enabled: true, labelled_by: [], radio_group: None, .. }"
    );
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
fn update_reports_label_changes_as_accessibility_modified() {
    let (a, b) = (DynWidgetRef::new(), DynWidgetRef::new());
    let mut current = Accessibility::default();
    assert_eq!(current.labelled_by(), []);

    let mut labelled = Accessibility::default();
    labelled.set_enabled(false);
    labelled.add_labelled_by(a);
    assert_eq!(
        current.update(&labelled),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.labelled_by(), [a.id()]);
    assert!(!current.is_enabled());
    assert_eq!(
        format!("{current:?}"),
        format!(
            "Accessibility {{ is_enabled: false, labelled_by: [{:?}], radio_group: None, .. }}",
            a.id()
        )
    );
    assert_eq!(current.update(&labelled), UpdateFlags::empty());

    // A reference with another id is a change even though the rest is the same.
    let mut other = Accessibility::default();
    other.set_enabled(false);
    other.add_labelled_by(b);
    assert_eq!(current.update(&other), UpdateFlags::accessibility_modified);
    assert_eq!(current.labelled_by(), [b.id()]);

    // One more label is a change too.
    other.add_labelled_by(a);
    assert_eq!(current.update(&other), UpdateFlags::accessibility_modified);
    assert_eq!(current.labelled_by(), [b.id(), a.id()]);
}

#[test]
fn labels_are_kept_in_order_without_duplicates() {
    let (a, b) = (DynWidgetRef::new(), WidgetRef::<Block>::new());
    let mut accessibility = Accessibility::default();
    accessibility.add_labelled_by(a);
    accessibility.add_labelled_by(b.into());
    accessibility.add_labelled_by(a);
    assert_eq!(accessibility.labelled_by(), [a.id(), b.id()]);
}

#[test]
fn action_request_handlers_are_replaced_without_modification() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut new = Accessibility::default();
    new.action_request
        .add_before_handler(&ctx, |_: &mut Block, _: Event<'_, ActionRequest>| Ok(false));
    new.action_request
        .add_after_handler(&ctx, |_: &mut Block, _: Event<'_, ActionRequest>| Ok(()));
    assert_eq!(new.action_request.handler_counts(), (1, 1));

    let mut current = Accessibility::default();
    assert_eq!(current.update(&new), UpdateFlags::empty());
    assert_eq!(current.action_request.handler_counts(), (1, 1));
    assert_eq!(
        current.update(&Accessibility::default()),
        UpdateFlags::empty()
    );
    assert_eq!(current.action_request.handler_counts(), (0, 0));
}

#[test]
fn update_reports_radio_group_changes_as_accessibility_modified() {
    let (first, second) = (DynWidgetRef::new(), DynWidgetRef::new());
    let mut current = Accessibility::default();
    assert_eq!(current.radio_group(), None);

    let mut grouped = Accessibility::default();
    grouped.set_radio_group(first);
    assert_eq!(
        current.update(&grouped),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.radio_group(), Some(first.id()));
    assert_eq!(current.update(&grouped), UpdateFlags::empty());

    grouped.set_radio_group(second);
    assert_eq!(
        current.update(&grouped),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.radio_group(), Some(second.id()));
    assert_eq!(
        current.update(&Accessibility::default()),
        UpdateFlags::accessibility_modified
    );
    assert_eq!(current.radio_group(), None);
}
