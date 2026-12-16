use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
        render_context::RenderContext,
        test_widgets::render_standalone,
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetFlags},
        widgets::Text,
    },
};

#[test]
fn new() {
    assert_eq!(Image::new("icon.png").source(), "icon.png");
}

#[test]
fn is_atomic() {
    let image = Image::new("icon.png");
    assert!(image.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&image).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Image is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_source() {
    let mut image = Image::new("old.png");
    image.update(&Image::new("new.png")).unwrap();
    assert_eq!(image.source(), "new.png");
}

#[test]
fn update_rejects_other_type() {
    let mut image = Image::new("old.png");
    assert_eq!(image.update(&Text::new("text")), Err(TypeMismatch));
    assert_eq!(image.source(), "old.png");
}

#[test]
fn clone_box() {
    let copy = Image::new("icon.png").clone_box();
    assert_eq!(copy.downcast_ref::<Image>().unwrap().source(), "icon.png");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Image, _: Event<'_, MouseInput>| Ok(());
    assert_eq!(
        Image::new("a.png")
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Image::new("a.png");
    assert!(
        !persistent
            .update(&Image::new("a.png").on_mouse_input(&ctx, handler))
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
            .update(&Image::new("a.png").on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Image::new("a.png"))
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
    assert!(Image::new("a.png").as_widget_with_key_events().is_none());
}

#[test]
fn update_reports_modification() {
    let mut image = Image::new("a.png");
    assert!(
        !image
            .update(&Image::new("a.png"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        image
            .update(&Image::new("b.png"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !image
            .update(&Image::new("b.png"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}
