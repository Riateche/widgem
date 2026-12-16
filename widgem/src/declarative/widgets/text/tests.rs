use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
        render_context::RenderContext,
        test_widgets::render_standalone,
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetFlags},
        widgets::Image,
    },
};

#[test]
fn new() {
    assert_eq!(Text::new("hello").text(), "hello");
    assert_eq!(Text::new(String::from("hello")).text(), "hello");
}

#[test]
fn is_atomic() {
    let text = Text::new("hello");
    assert!(text.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&text).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Text is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_text() {
    let mut text = Text::new("old");
    text.update(&Text::new("new")).unwrap();
    assert_eq!(text.text(), "new");
}

#[test]
fn update_rejects_other_type() {
    let mut text = Text::new("old");
    assert_eq!(text.update(&Image::new("icon.png")), Err(TypeMismatch));
    assert_eq!(text.text(), "old");
}

#[test]
fn clone_box() {
    let copy = Text::new("hello").clone_box();
    assert_eq!(copy.downcast_ref::<Text>().unwrap().text(), "hello");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Text, _: Event<'_, MouseInput>| Ok(());
    assert_eq!(
        Text::new("a")
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Text::new("a");
    assert!(
        !persistent
            .update(&Text::new("a").on_mouse_input(&ctx, handler))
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
            .update(&Text::new("a").on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Text::new("a"))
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
fn has_no_key_events() {
    assert!(Text::new("a").as_widget_with_key_events().is_none());
}

#[test]
fn update_reports_modification() {
    let mut text = Text::new("a");
    assert!(
        !text
            .update(&Text::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        text.update(&Text::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !text
            .update(&Text::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}
