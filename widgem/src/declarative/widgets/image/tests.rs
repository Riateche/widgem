use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
        render_context::RenderContext,
        test_widgets::{render_standalone, test_pixmap},
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetFlags},
        widgets::Text,
    },
};

#[test]
fn new() {
    let pixmap = test_pixmap();
    assert_eq!(Image::new(pixmap.clone()).pixmap(), &pixmap);
}

#[test]
fn is_atomic() {
    let image = Image::new(test_pixmap());
    assert!(image.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&image).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Image is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_pixmap() {
    let new = test_pixmap();
    let mut image = Image::new(test_pixmap());
    image.update(&Image::new(new.clone())).unwrap();
    assert_eq!(image.pixmap(), &new);
}

#[test]
fn update_rejects_other_type() {
    let old = test_pixmap();
    let mut image = Image::new(old.clone());
    assert_eq!(image.update(&Text::new("text")), Err(TypeMismatch));
    assert_eq!(image.pixmap(), &old);
}

#[test]
fn clone_box() {
    let pixmap = test_pixmap();
    let copy = Image::new(pixmap.clone()).clone_box();
    assert_eq!(copy.downcast_ref::<Image>().unwrap().pixmap(), &pixmap);
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Image, _: Event<'_, MouseInput>| Ok(());
    let pixmap = test_pixmap();
    assert_eq!(
        Image::new(pixmap.clone())
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Image::new(pixmap.clone());
    assert!(
        !persistent
            .update(&Image::new(pixmap.clone()).on_mouse_input(&ctx, handler))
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
            .update(&Image::new(pixmap.clone()).on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Image::new(pixmap.clone()))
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
    assert!(
        Image::new(test_pixmap())
            .as_widget_with_key_events()
            .is_none()
    );
}

#[test]
fn update_reports_modification() {
    let a = test_pixmap();
    let b = test_pixmap();
    let mut image = Image::new(a.clone());
    assert!(
        !image
            .update(&Image::new(a))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        image
            .update(&Image::new(b.clone()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !image
            .update(&Image::new(b))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn pixmaps_with_same_content_are_different() {
    let mut image = Image::new(test_pixmap());
    assert!(
        image
            .update(&Image::new(test_pixmap()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}
