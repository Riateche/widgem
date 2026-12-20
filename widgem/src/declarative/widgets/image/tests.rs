use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
        render_context::RenderContext,
        style::InheritedStyle,
        system::System,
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

/// Returns the size hint of an image with a pixmap of the specified size.
fn size_hint(pixmap_size: (u32, u32), zoom: f32, width: Option<i32>) -> (i32, i32) {
    let pixmap = tiny_skia::Pixmap::new(pixmap_size.0, pixmap_size.1).unwrap();
    let mut image = Image::new(pixmap.into());
    let style = InheritedStyle {
        zoom,
        ..InheritedStyle::default()
    };
    let size = image
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(
            &mut System::new(),
            &style,
            width.map(PhysicalPixels::from_i32),
        )
        .unwrap();
    (size.x().to_i32(), size.y().to_i32())
}

#[test]
fn size_hint_is_the_size_of_the_pixmap() {
    assert_eq!(size_hint((30, 20), 1.0, None), (30, 20));
    assert_eq!(size_hint((1, 1), 1.0, None), (1, 1));
}

#[test]
fn size_hint_is_scaled_by_zoom() {
    assert_eq!(size_hint((30, 20), 2.0, None), (60, 40));
    assert_eq!(size_hint((30, 20), 0.5, None), (15, 10));
    // The size is rounded up.
    assert_eq!(size_hint((3, 5), 1.5, None), (5, 8));
    assert_eq!(size_hint((1, 1), 0.25, None), (1, 1));
}

#[test]
fn size_hint_does_not_depend_on_width() {
    assert_eq!(size_hint((30, 20), 1.0, Some(10)), (30, 20));
    assert_eq!(size_hint((30, 20), 2.0, Some(100)), (60, 40));
}
