use {
    super::*,
    crate::declarative::{
        draw::Painter,
        event::{Event, event_queue},
        input::{MouseInputEvent, WidgetWithMouseEvents},
        render_context::RenderContext,
        style::InheritedStyle,
        system::System,
        test_widgets::{UpdateForTests, mouse_input_event, rendered_children, test_pixmap},
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags},
        widgets::Text,
    },
    winit::event::ElementState,
};

#[test]
fn new() {
    let pixmap = test_pixmap();
    assert_eq!(Image::new(pixmap.clone()).pixmap(), &pixmap);
}

#[test]
fn renders_nothing() {
    let image = Image::new(test_pixmap());
    assert!(rendered_children(&image).is_empty());
}

#[test]
fn update_overwrites_pixmap() {
    let new = test_pixmap();
    let mut image = Image::new(test_pixmap());
    image.update_for_tests(&Image::new(new.clone())).unwrap();
    assert_eq!(image.pixmap(), &new);
}

#[test]
fn update_rejects_other_type() {
    let old = test_pixmap();
    let mut image = Image::new(old.clone());
    assert_eq!(
        image.update_for_tests(&Text::new("text")),
        Err(TypeMismatch)
    );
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
    let handler = |_: &mut Image, _: Event<'_, MouseInputEvent>| Ok(());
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
            .update_for_tests(&Image::new(pixmap.clone()).on_mouse_input(&ctx, handler))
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
            .update_for_tests(&Image::new(pixmap.clone()).on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update_for_tests(&Image::new(pixmap.clone()))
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
            .update_for_tests(&Image::new(a))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        image
            .update_for_tests(&Image::new(b.clone()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !image
            .update_for_tests(&Image::new(b))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn pixmaps_with_same_content_are_different() {
    let mut image = Image::new(test_pixmap());
    assert!(
        image
            .update_for_tests(&Image::new(test_pixmap()))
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

/// Draws an image with a 2x2 red pixmap at 1,1 in a white pixmap of 8x8.
/// Returns whether each pixel of the result is red.
fn draw(zoom: f32) -> Vec<bool> {
    let mut source = tiny_skia::Pixmap::new(2, 2).unwrap();
    source.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    let mut image = Image::new(source.into());
    let mut pixmap = tiny_skia::Pixmap::new(8, 8).unwrap();
    pixmap.fill(tiny_skia::Color::WHITE);
    let style = InheritedStyle {
        zoom,
        ..InheritedStyle::default()
    };
    let mut system = System::new();
    let mut ctx = DrawContext::new(
        Painter::new(
            &mut pixmap,
            Point::new(PhysicalPixels::from_i32(1), PhysicalPixels::from_i32(1)),
            None,
        ),
        &mut system,
        &style,
        Size::default(),
    );
    image.as_widget_with_draw().unwrap().draw(&mut ctx).unwrap();
    pixmap
        .pixels()
        .iter()
        .map(|color| (color.red(), color.green(), color.blue()) == (255, 0, 0))
        .collect()
}

/// Whether each pixel of a 8x8 pixmap is in the square of the specified size at 1,1.
fn square(size: usize) -> Vec<bool> {
    (0..64)
        .map(|index| (1..1 + size).contains(&(index % 8)) && (1..1 + size).contains(&(index / 8)))
        .collect()
}

#[test]
fn pixmap_is_drawn_at_position_of_widget() {
    assert_eq!(draw(1.0), square(2));
}

#[test]
fn drawn_pixmap_is_scaled_by_zoom() {
    assert_eq!(draw(2.0), square(4));
    assert_eq!(draw(3.0), square(6));
}
