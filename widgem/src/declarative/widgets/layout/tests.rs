use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, KeyCode, KeyboardInput, MouseButton, MouseInput},
        render_context::RenderContext,
        test_widgets::render_standalone,
        tree::WidgetId,
        widgets::{Image, Text},
    },
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn new_uses_defaults() {
    let layout = Layout::new();
    assert_eq!(layout.direction(), Direction::Column);
    assert!(!layout.direction.is_specified());
    assert_eq!(layout.padding(), 0);
    assert!(!layout.padding.is_specified());
    assert!(layout.children().unwrap().is_empty());
}

#[test]
fn builders() {
    let layout = Layout::new()
        .with_direction(Direction::Row)
        .with_padding(10)
        .with_child("b", Text::new("text").arc())
        .unwrap()
        .with_child("a", Image::new("icon.png").arc())
        .unwrap();
    assert_eq!(layout.direction(), Direction::Row);
    assert!(layout.direction.is_specified());
    assert_eq!(layout.padding(), 10);
    assert!(layout.padding.is_specified());
    // Ordered by key, not by insertion.
    assert_eq!(keys(&layout.children().unwrap()), ["a", "b"]);
}

#[test]
fn nested_children_are_plain_values() {
    let layout = Layout::new()
        .with_child(
            "outer",
            Layout::new()
                .with_child("inner", Text::new("text").arc())
                .unwrap()
                .arc(),
        )
        .unwrap();
    let children = layout.children().unwrap();
    let outer = children.get(&Key::new("outer")).unwrap();
    let outer = outer.downcast_ref::<Layout>().unwrap();
    assert_eq!(keys(&outer.children().unwrap()), ["inner"]);
}

#[test]
fn is_atomic() {
    let layout = Layout::new();
    assert!(layout.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&layout).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Layout is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_reconciles_properties() {
    let mut layout = Layout::new().with_padding(10);
    assert!(layout.direction.set_if_unspecified(Direction::Row));

    layout.update(&Layout::new()).unwrap();
    // Previously specified: reset to default.
    assert_eq!(layout.padding(), 0);
    assert!(!layout.padding.is_specified());
    // Unspecified: retained.
    assert_eq!(layout.direction(), Direction::Row);

    layout
        .update(
            &Layout::new()
                .with_direction(Direction::Column)
                .with_padding(5),
        )
        .unwrap();
    assert_eq!(layout.direction(), Direction::Column);
    assert!(layout.direction.is_specified());
    assert_eq!(layout.padding(), 5);
    assert!(layout.padding.is_specified());
}

#[test]
fn update_replaces_children() {
    let mut layout = Layout::new()
        .with_child("a", Text::new("old a").arc())
        .unwrap()
        .with_child("b", Text::new("old b").arc())
        .unwrap();
    layout
        .update(
            &Layout::new()
                .with_child("c", Text::new("new c").arc())
                .unwrap()
                .with_child("a", Image::new("new a.png").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(keys(&layout.children().unwrap()), ["a", "c"]);
    let children = layout.children().unwrap();
    assert!(children.get(&Key::new("a")).unwrap().is::<Image>());

    layout.update(&Layout::new()).unwrap();
    assert!(layout.children().unwrap().is_empty());
}

#[test]
fn update_rejects_other_type() {
    let mut layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").arc())
        .unwrap();
    assert_eq!(layout.update(&Text::new("other")), Err(TypeMismatch));
    assert_eq!(layout.padding(), 10);
    assert_eq!(keys(&layout.children().unwrap()), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Layout::new().with_child("a", Text::new("a").arc()).unwrap();
    let first = widget.children().unwrap();
    let second = widget.children().unwrap();
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&widget.children().unwrap()), ["a"]);

    assert!(Layout::new().children().unwrap().is_empty());
}

#[test]
fn clone_box_copies_children() {
    let layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").arc())
        .unwrap();
    let copy = layout.clone_box();
    let copy = copy.downcast_ref::<Layout>().unwrap();
    assert_eq!(copy.padding(), 10);
    assert_eq!(keys(&copy.children().unwrap()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Layout::new()
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Layout, _: Event<'_, MouseInput>| Ok(());
    assert_eq!(
        Layout::new()
            .mouse_events()
            .unwrap()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Layout::new();
    assert!(
        !persistent
            .update(&Layout::new().on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.mouse_events().unwrap();
    assert_ne!(events.mouse_input.receiver_count(), 0);
    // Emitting schedules a call of the handler on the widget of the context.
    events
        .mouse_input
        .emit(MouseInput::new(MouseButton::Left, Action::Down));
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update(&Layout::new().on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Layout::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .mouse_events()
            .unwrap()
            .mouse_input
            .receiver_count(),
        0
    );
}

#[test]
fn key_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Layout, _: Event<'_, KeyboardInput>| Ok(());
    assert_eq!(
        Layout::new()
            .key_events()
            .unwrap()
            .keyboard_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Layout::new();
    assert!(
        !persistent
            .update(&Layout::new().on_keyboard_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.key_events().unwrap();
    assert_ne!(events.keyboard_input.receiver_count(), 0);
    // Emitting schedules a call of the handler on the widget of the context.
    events
        .keyboard_input
        .emit(KeyboardInput::new(KeyCode::Space, Action::Down));
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update(&Layout::new().on_keyboard_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Layout::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .key_events()
            .unwrap()
            .keyboard_input
            .receiver_count(),
        0
    );
}

#[test]
fn update_reports_modification() {
    let mut layout = Layout::new();
    assert!(
        !layout
            .update(&Layout::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        layout
            .update(&Layout::new().with_padding(5))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update(&Layout::new().with_padding(5))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let row = Layout::new().with_padding(5).with_direction(Direction::Row);
    assert!(
        layout
            .update(&row)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update(&row)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn update_reports_new_children_as_modification() {
    let with_child = || Layout::new().with_child("a", Text::new("a").arc()).unwrap();
    let mut layout = Layout::new();
    let new = with_child();
    assert!(
        layout
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    // The same children.
    assert!(
        !layout
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update(&new.clone())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    // Equal children that are created separately are not compared.
    assert!(
        layout
            .update(&with_child())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        layout
            .update(&Layout::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !layout
            .update(&Layout::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn style_builders_and_update() {
    let plain = Layout::new();
    let properties = plain.style_properties().unwrap();
    assert!(!properties.has_class("dark"));
    assert_eq!(properties.inline(), "");

    let mut widget = Layout::new()
        .with_class("dark")
        .with_style("color: #ffffff");
    let properties = widget.style_properties().unwrap();
    assert!(properties.has_class("dark"));
    assert_eq!(properties.inline(), "color: #ffffff");

    // A change of style doesn't require rendering the widget again.
    let new = Layout::new().with_class("light");
    assert_eq!(widget.update(&new), Ok(UpdateFlags::style_modified));
    assert_eq!(widget.update(&new), Ok(UpdateFlags::empty()));
    let properties = widget.style_properties().unwrap();
    assert!(!properties.has_class("dark"));
    assert!(properties.has_class("light"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn tag() {
    assert_eq!(Layout::new().tag(), "Layout");
}

#[test]
fn enabled_state_change_is_style_modification() {
    let mut widget = Layout::new();
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update(&Layout::new().with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update(&Layout::new()),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    // Nothing changes.
    assert_eq!(widget.update(&Layout::new()), Ok(UpdateFlags::empty()));
}
