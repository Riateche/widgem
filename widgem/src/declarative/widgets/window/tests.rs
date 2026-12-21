use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, KeyCode, KeyboardInput, MouseInputEvent},
        render_context::RenderContext,
        test_widgets::{mouse_input_event, rendered_children},
        tree::WidgetId,
        widgets::{Layout, Text},
    },
    crate::types::PpxSuffix,
    winit::event::ElementState,
};

fn keys(children: &Children) -> Vec<String> {
    children.keys().map(Key::to_string).collect()
}

#[test]
fn builders() {
    let window = Window::new("title");
    assert_eq!(window.title(), "title");
    assert!(rendered_children(&window).is_empty());

    let window = window
        .with_child("content", Layout::new().arc())
        .unwrap()
        .with_child("status", Text::new("ready").arc())
        .unwrap();
    assert_eq!(keys(&rendered_children(&window)), ["content", "status"]);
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
    assert_eq!(keys(&rendered_children(&window)), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert_eq!(window.update(&Layout::new()), Err(TypeMismatch));
    assert_eq!(window.title(), "old");
    assert_eq!(keys(&rendered_children(&window)), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    let first = rendered_children(&widget);
    let second = rendered_children(&widget);
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&rendered_children(&widget)), ["a"]);

    assert!(rendered_children(&Window::new("title")).is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<Window>().unwrap();
    assert_eq!(copy.title(), "title");
    assert_eq!(keys(&rendered_children(copy)), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Window::new("title")
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Window, _: Event<'_, MouseInputEvent>| Ok(());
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
        .emit(mouse_input_event(ElementState::Pressed));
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

#[test]
fn update_keeps_scale() {
    let mut window = Window::new("title");
    assert_eq!(window.scale(), 1.0);
    window.set_scale(2.0);
    assert_eq!(
        window.update(&Window::new("title")),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(window.scale(), 2.0);
}

#[test]
fn clone_has_no_native_window() {
    let window = Window::new("title");
    assert!(window.needs_native());
    assert_eq!(window.winit_id(), None);
    let clone = window.clone();
    assert!(clone.needs_native());
    assert_eq!(clone.winit_id(), None);
}

#[test]
fn native_window_is_not_created_without_event_loop() {
    let mut system = System::new();
    let mut window = Window::new("title");
    let size = Size::new(100.ppx(), 50.ppx());
    assert!(!window.init_native(&mut system, size).unwrap());
    assert_eq!(window.winit_id(), None);
    // It can be created later.
    assert!(window.needs_native());
    // Nothing happens.
    window.request_native_size(size);
}
