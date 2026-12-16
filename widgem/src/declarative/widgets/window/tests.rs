use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, KeyCode, KeyboardInput, MouseButton, MouseInput},
        render_context::RenderContext,
        test_widgets::render_standalone,
        tree::WidgetId,
        widgets::{Layout, Text},
    },
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn builders() {
    let window = Window::new("title");
    assert_eq!(window.title(), "title");
    assert!(window.children().unwrap().is_empty());

    let window = window
        .with_child("content", Layout::new().arc())
        .unwrap()
        .with_child("status", Text::new("ready").arc())
        .unwrap();
    assert_eq!(keys(&window.children().unwrap()), ["content", "status"]);
}

#[test]
fn is_atomic() {
    let window = Window::new("title");
    assert!(window.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&window).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Window is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_title_and_children() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    window
        .update(
            &Window::new("new")
                .with_child("b", Text::new("b").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(window.title(), "new");
    assert_eq!(keys(&window.children().unwrap()), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert_eq!(window.update(&Layout::new()), Err(TypeMismatch));
    assert_eq!(window.title(), "old");
    assert_eq!(keys(&window.children().unwrap()), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    let first = widget.children().unwrap();
    let second = widget.children().unwrap();
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&widget.children().unwrap()), ["a"]);

    assert!(Window::new("title").children().unwrap().is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<Window>().unwrap();
    assert_eq!(copy.title(), "title");
    assert_eq!(keys(&copy.children().unwrap()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Window::new("title")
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
    let handler = |_: &mut Window, _: Event<'_, MouseInput>| Ok(());
    assert_eq!(
        Window::new("a")
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Window::new("a");
    assert!(
        !persistent
            .update(&Window::new("a").on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent
        .as_widget_with_mouse_events()
        .unwrap()
        .mouse_events();
    assert_ne!(events.mouse_input.receiver_count(), 0);
    // Emitting schedules a call of the handler on the widget of the context.
    events
        .mouse_input
        .emit(MouseInput::new(MouseButton::Left, Action::Down));
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update(&Window::new("a").on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Window::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
}

#[test]
fn key_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Window, _: Event<'_, KeyboardInput>| Ok(());
    assert_eq!(
        Window::new("a")
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Window::new("a");
    assert!(
        !persistent
            .update(&Window::new("a").on_keyboard_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.as_widget_with_key_events().unwrap().key_events();
    assert_ne!(events.keyboard_input.receiver_count(), 0);
    // Emitting schedules a call of the handler on the widget of the context.
    events
        .keyboard_input
        .emit(KeyboardInput::new(KeyCode::Space, Action::Down));
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update(&Window::new("a").on_keyboard_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Window::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        0
    );
}

#[test]
fn update_reports_modification() {
    let mut window = Window::new("a");
    assert!(
        !window
            .update(&Window::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        window
            .update(&Window::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let new = Window::new("b")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert!(
        window
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !window
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        window
            .update(&Window::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn style_builders_and_update() {
    let plain = Window::new("title");
    let properties = plain.as_widget_with_style().unwrap().style();
    assert!(!properties.has_class("dark"));
    assert_eq!(properties.inline(), "");

    let mut widget = Window::new("title")
        .with_class("dark")
        .with_style("color: #ffffff");
    let properties = widget.as_widget_with_style().unwrap().style();
    assert!(properties.has_class("dark"));
    assert_eq!(properties.inline(), "color: #ffffff");

    // A change of style doesn't require rendering the widget again.
    let new = Window::new("title").with_class("light");
    assert_eq!(widget.update(&new), Ok(UpdateFlags::style_modified));
    assert_eq!(widget.update(&new), Ok(UpdateFlags::empty()));
    let properties = widget.as_widget_with_style().unwrap().style();
    assert!(!properties.has_class("dark"));
    assert!(properties.has_class("light"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn tag() {
    assert_eq!(Window::new("title").tag(), "Window");
}

#[test]
fn enabled_state_change_is_style_modification() {
    let mut widget = Window::new("title");
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update(&Window::new("title").with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update(&Window::new("title")),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    // Nothing changes.
    assert_eq!(
        widget.update(&Window::new("title")),
        Ok(UpdateFlags::empty())
    );
}
