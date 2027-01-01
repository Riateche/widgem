use {
    super::*,
    crate::{
        build_context::BuildContext,
        event::{Event, event_queue},
        input::MouseInputEvent,
        style::{
            declaration::{Property, Value},
            values::GridAutoFlow,
        },
        test_widgets::{UpdateForTests, built_children, test_pixmap},
        tree::WidgetId,
        widgets::{Image, Text},
    },
};

fn keys(children: &Children) -> Vec<String> {
    children.keys().map(Key::to_string).collect()
}

#[test]
fn new_uses_defaults() {
    let layout = Block::new();
    assert!(built_children(&layout).is_empty());
    assert!(layout.style.declarations().is_empty());
}

#[test]
fn horizontal_and_vertical_add_classes() {
    let classes =
        |block: &Block| ["horizontal", "vertical"].map(|class| block.style.has_class(class));
    assert_eq!(classes(&Block::new()), [false, false]);
    assert_eq!(classes(&Block::horizontal()), [true, false]);
    assert_eq!(classes(&Block::vertical()), [false, true]);
    // The direction is set by the theme.
    assert!(Block::horizontal().style.declarations().is_empty());
    assert!(Block::vertical().style.declarations().is_empty());
}

#[test]
fn builders() {
    let layout = Block::new()
        .with_children([
            Text::new().with_text("text").with_key("b").arc(),
            Image::new(test_pixmap()).with_key("a").arc(),
        ])
        .unwrap();
    // In the order in which they were added, whatever the keys are.
    assert_eq!(keys(&built_children(&layout)), ["b", "a"]);
}

#[test]
fn nested_children_are_plain_values() {
    let layout = Block::new()
        .with_child(
            Block::new()
                .with_child(Text::new().with_text("text").with_key("inner").arc())
                .unwrap()
                .with_key("outer")
                .arc(),
        )
        .unwrap();
    let children = built_children(&layout);
    let outer = children.get(&Key::from("outer")).unwrap();
    let outer = outer.downcast_ref::<Block>().unwrap();
    assert_eq!(keys(&built_children(outer)), ["inner"]);
}

#[test]
fn update_replaces_children() {
    let mut layout = Block::new()
        .with_children([
            Text::new().with_text("old a").with_key("a").arc(),
            Text::new().with_text("old b").with_key("b").arc(),
        ])
        .unwrap();
    layout
        .update_for_tests(
            &Block::new()
                .with_children([
                    Text::new().with_text("new c").with_key("c").arc(),
                    Image::new(test_pixmap()).with_key("a").arc(),
                ])
                .unwrap(),
        )
        .unwrap();
    assert_eq!(keys(&built_children(&layout)), ["c", "a"]);
    let children = built_children(&layout);
    assert!(children.get(&Key::from("a")).unwrap().is::<Image>());

    layout.update_for_tests(&Block::new()).unwrap();
    assert!(built_children(&layout).is_empty());
}

#[test]
fn update_rejects_other_type() {
    let mut layout = Block::new()
        .with_child(Text::new().with_text("text").with_key("a").arc())
        .unwrap();
    assert_eq!(
        layout.update_for_tests(&Text::new().with_text("other")),
        Err(TypeMismatch)
    );
    assert_eq!(keys(&built_children(&layout)), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Block::new()
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    let first = built_children(&widget);
    let second = built_children(&widget);
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&built_children(&widget)), ["a"]);

    assert!(built_children(&Block::new()).is_empty());
}

#[test]
fn clone_box_copies_children() {
    let layout = Block::horizontal()
        .with_child(Text::new().with_text("text").with_key("a").arc())
        .unwrap();
    let copy = layout.clone_box();
    let copy = copy.downcast_ref::<Block>().unwrap();
    assert!(copy.style.has_class("horizontal"));
    assert_eq!(keys(&built_children(copy)), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Block::new()
        .with_children([
            Text::new().with_text("first").with_key("a").arc(),
            Text::new().with_text("second").with_key("a").arc(),
        ])
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Block, _: Event<'_, MouseInputEvent>| Ok(());
    assert_eq!(
        Block::new()
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Block::new();
    assert!(
        !persistent
            .update_for_tests(&Block::new().after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(events.mouse_input.handler_counts(), (0, 1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update_for_tests(&Block::new().after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update_for_tests(&Block::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );
}

#[test]
fn has_no_key_events() {
    // It doesn't handle the keyboard, so it cannot be focused.
    let mut widget = Block::new();
    assert!(widget.as_widget_with_key_events().is_none());
    assert!(widget.as_widget_with_key_events_mut().is_none());
}

#[test]
fn update_reports_new_children_as_modification() {
    let with_child = || {
        Block::new()
            .with_child(Text::new().with_text("a").with_key("a").arc())
            .unwrap()
    };
    let mut layout = Block::new();
    let new = with_child();
    assert!(
        layout
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    // The same children.
    assert!(
        !layout
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update_for_tests(&new.clone())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    // Equal children that are created separately are not compared.
    assert!(
        layout
            .update_for_tests(&with_child())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        layout
            .update_for_tests(&Block::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update_for_tests(&Block::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn style_builders_and_update() {
    let plain = Block::new();
    let properties = plain.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("dark"));
    assert_eq!(properties.inline(), "");

    let mut widget = Block::new().with_class("dark").with_style("color: #ffffff");
    let properties = widget.as_widget_with_style().unwrap().as_ref();
    assert!(properties.has_class("dark"));
    assert_eq!(properties.inline(), "color: #ffffff");

    // A change of style doesn't require building the widget again.
    let new = Block::new().with_class("light");
    assert_eq!(
        widget.update_for_tests(&new),
        Ok(UpdateFlags::style_modified)
    );
    assert_eq!(widget.update_for_tests(&new), Ok(UpdateFlags::empty()));
    let properties = widget.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("dark"));
    assert!(properties.has_class("light"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn direction_is_a_style_property() {
    let row = Block::new().with_grid_auto_flow(GridAutoFlow::Column);
    let declarations = row.style.declarations();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].property, Property::GridAutoFlow);
    assert_eq!(
        declarations[0].value,
        Value::GridAutoFlow(GridAutoFlow::Column)
    );

    // A change of the direction doesn't require building the widget again.
    let mut widget = Block::new();
    assert_eq!(
        widget.update_for_tests(&row),
        Ok(UpdateFlags::style_modified)
    );
    assert_eq!(widget.update_for_tests(&row), Ok(UpdateFlags::empty()));
    assert_eq!(
        widget.update_for_tests(&Block::new()),
        Ok(UpdateFlags::style_modified)
    );
}

#[test]
fn tag() {
    assert_eq!(Block::new().tag(), "Block");
}

#[test]
fn enabled_state_change_is_style_modification() {
    let mut widget = Block::new();
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Block::new().with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Block::new()),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    // Nothing changes.
    assert_eq!(
        widget.update_for_tests(&Block::new()),
        Ok(UpdateFlags::empty())
    );
}

#[test]
fn with_children_adds_children_in_order() {
    let text = |text: &str| Text::new().with_text(text);
    let layout = Block::new()
        .with_child(text("first").arc())
        .unwrap()
        .with_children([
            text("second").arc(),
            text("keyed").with_key("k").arc(),
            text("third").arc(),
        ])
        .unwrap()
        .with_children(Vec::new())
        .unwrap();
    let children = built_children(&layout);
    // The auto keys continue from the children that the block already has.
    assert_eq!(keys(&children), ["#0", "#1", "k", "#2"]);
    let texts: Vec<_> = children
        .iter()
        .map(|(_, widget)| widget.downcast_ref::<Text>().unwrap().text().to_owned())
        .collect();
    assert_eq!(texts, ["first", "second", "keyed", "third"]);
}

#[test]
fn with_children_rejects_duplicate_key() {
    let text = |key: &str| Text::new().with_key(key).arc();
    let error = Block::new()
        .with_children([text("a"), text("b"), text("a")])
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
    let error = Block::new()
        .with_child(text("a"))
        .unwrap()
        .with_children([text("a")])
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
}
