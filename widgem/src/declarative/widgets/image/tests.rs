use {
    super::*,
    crate::{
        declarative::{
            app::App,
            build_context::BuildContext,
            draw::Painter,
            event::event_queue,
            input::MouseInputEvent,
            style::{InheritedStyle, ResourceOrigin, StyleSheet, Theme},
            test_widgets::{UpdateForTests, built_children, test_app_builder, test_pixmap},
            tree::WidgetId,
            widgets::{Text, Window},
        },
        types::{PhysicalPixels, Point},
    },
    std::sync::Arc,
    tracing_test::traced_test,
};

#[test]
fn new() {
    let pixmap = test_pixmap();
    assert_eq!(Image::new(pixmap.clone()).pixmap(), Some(&pixmap));
}

#[test]
fn builds_nothing() {
    let image = Image::new(test_pixmap());
    assert!(built_children(&image).is_empty());
}

#[test]
fn update_overwrites_pixmap() {
    let new = test_pixmap();
    let mut image = Image::new(test_pixmap());
    image.update_for_tests(&Image::new(new.clone())).unwrap();
    assert_eq!(image.pixmap(), Some(&new));
}

#[test]
fn update_rejects_other_type() {
    let old = test_pixmap();
    let mut image = Image::new(old.clone());
    assert_eq!(
        image.update_for_tests(&Text::new().with_text("text")),
        Err(TypeMismatch)
    );
    assert_eq!(image.pixmap(), Some(&old));
}

#[test]
fn clone_box() {
    let pixmap = test_pixmap();
    let copy = Image::new(pixmap.clone()).clone_box();
    assert_eq!(
        copy.downcast_ref::<Image>().unwrap().pixmap(),
        Some(&pixmap)
    );
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Image, _: Event<'_, MouseInputEvent>| Ok(());
    let pixmap = test_pixmap();
    assert_eq!(
        Image::new(pixmap.clone())
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Image::new(pixmap.clone());
    assert!(
        !persistent
            .update_for_tests(&Image::new(pixmap.clone()).after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(events.mouse_input.handler_counts(), (0, 1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update_for_tests(&Image::new(pixmap.clone()).after_mouse_input(&ctx, handler))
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
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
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
    size_hint_of(&Image::new(pixmap.into()), zoom, width)
}

/// Returns the size hint of the image.
fn size_hint_of(image: &Image, zoom: f32, width: Option<i32>) -> (i32, i32) {
    let style = InheritedStyle {
        zoom,
        ..InheritedStyle::default()
    };
    let size = image
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(&mut SizeHintRequest::new(
            &mut System::new(),
            WidgetStyle::for_tests(&style),
            width.map(PhysicalPixels::from_i32),
        ))
        .unwrap();
    assert_eq!(size.min, size.preferred);
    let size = size.preferred;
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
    draw_image(&red_image(), zoom)
}

/// An image with a 2x2 red pixmap.
fn red_image() -> Image {
    let mut source = tiny_skia::Pixmap::new(2, 2).unwrap();
    source.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    Image::new(source.into())
}

/// Draws the image at 1,1 in a white pixmap of 8x8.
/// Returns whether each pixel of the result is red.
fn draw_image(image: &Image, zoom: f32) -> Vec<bool> {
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
        WidgetStyle::for_tests(&style),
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

#[test]
fn prescaled_pixmap_is_not_scaled() {
    assert!(!red_image().is_prescaled());
    let image = red_image().with_prescaled(true);
    assert!(image.is_prescaled());
    assert_eq!(size_hint_of(&image, 3.0, None), (2, 2));
    assert_eq!(draw_image(&image, 3.0), square(2));

    let mut image = red_image();
    let new = Image::new(image.pixmap().unwrap().clone()).with_prescaled(true);
    let flags = image.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert!(image.is_prescaled());
}

// Images specified by a stylesheet.

/// A red image of 4x2 pixels.
const RED: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2">
    <rect width="4" height="2" fill="#ff0000"/>
</svg>"##;
/// A blue image of 3x5 pixels.
const BLUE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="5">
    <rect width="3" height="5" fill="#0000ff"/>
</svg>"##;

fn sheet(css: &str) -> Arc<StyleSheet> {
    let origin = ResourceOrigin::bundle([
        ("red.svg", RED),
        ("blue.svg", BLUE),
        ("broken.svg", b"broken"),
        ("a.png", b""),
    ]);
    Arc::new(StyleSheet::parse(css).unwrap().with_origin(origin))
}

/// Creates an application with `image` in a window and the specified stylesheet.
fn styled_app(image: Image, css: &str) -> App {
    let window = Window::new("window").with_child("image", image.arc());
    test_app_builder(window.unwrap())
        .with_theme(Theme::empty())
        .with_style_sheet(sheet(css))
        .build()
        .unwrap()
}

fn add_css(app: &mut App, css: &str) {
    app.system_mut().add_style_sheet(sheet(css));
    app.process_events().unwrap();
}

fn size(app: &App) -> (i32, i32) {
    let id = app.ui().find(&".image".parse().unwrap()).unwrap();
    let size = app.ui().geometry(id).unwrap().unwrap().size;
    (size.x().to_i32(), size.y().to_i32())
}

/// The image specified by the stylesheet as the widget gets it:
/// rendered with the scale of the widget.
fn content(app: &mut App) -> Option<Pixmap> {
    let id = app.ui().find(&".image".parse().unwrap()).unwrap();
    let url = app.ui().style::<ImageStyle>(id).unwrap().content.clone()?;
    let scale = app.ui().inherited_style(id).unwrap().total_scale();
    app.system_mut().style_image(&url, scale)
}

/// Draws the window. Returns the number of red, blue and white pixels.
fn count_pixels(app: &mut App) -> (usize, usize, usize) {
    let mut pixmap = tiny_skia::Pixmap::new(20, 20).unwrap();
    let root = app.ui().root();
    app.draw_window(root, &mut pixmap).unwrap();
    let count = |expected| {
        let pixels = pixmap.pixels().iter();
        pixels
            .filter(|color| (color.red(), color.green(), color.blue()) == expected)
            .count()
    };
    (
        count((255, 0, 0)),
        count((0, 0, 255)),
        count((255, 255, 255)),
    )
}

#[test]
fn padding_and_border_are_around_image() {
    let mut source = tiny_skia::Pixmap::new(2, 2).unwrap();
    source.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    let css = "Image { padding: 3px 5px; border: 1px solid #0000ff }";
    let mut app = styled_app(Image::new(source.into()), css);
    assert_eq!(size(&app), (14, 10));
    let mut pixmap = tiny_skia::Pixmap::new(20, 20).unwrap();
    let root = app.ui().root();
    app.draw_window(root, &mut pixmap).unwrap();
    let color = |x, y| {
        let color = pixmap.pixel(x, y).unwrap();
        (color.red(), color.green(), color.blue())
    };
    let (red, blue) = ((255, 0, 0), (0, 0, 255));
    assert_eq!(color(7, 0), blue);
    assert_eq!(color(7, 9), blue);
    for (x, y) in [(6, 4), (7, 4), (6, 5), (7, 5)] {
        assert_eq!(color(x, y), red, "{x},{y}");
    }
    for (x, y) in [(5, 4), (8, 4), (6, 3), (6, 6)] {
        assert_ne!(color(x, y), red, "{x},{y}");
    }
}

#[test]
fn image_from_style_without_content_is_empty() {
    let mut app = styled_app(Image::from_style(), "");
    assert_eq!(size(&app), (0, 0));
    assert_eq!(count_pixels(&mut app), (0, 0, 400));
}

#[test]
fn content_is_displayed() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    assert_eq!(size(&app), (4, 2));
    assert_eq!(count_pixels(&mut app), (8, 0, 392));
}

#[test]
fn content_takes_priority_over_pixmap() {
    let image = Image::new(test_pixmap());
    let mut app = styled_app(image, "Image { content: url('red.svg') }");
    assert_eq!(size(&app), (4, 2));
    add_css(&mut app, "Image { content: unset }");
    assert_eq!(size(&app), (1, 1));
}

#[test]
fn content_is_rendered_with_scale() {
    let mut app = styled_app(
        Image::from_style(),
        "Image { content: url('red.svg'); zoom: 1.5 }",
    );
    assert_eq!(size(&app), (6, 3));
    assert_eq!(count_pixels(&mut app), (18, 0, 382));

    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    assert_eq!(content(&mut app).unwrap().size_x().to_i32(), 12);
    assert_eq!(size(&app), (12, 6));
    assert_eq!(count_pixels(&mut app), (72, 0, 328));
}

#[test]
fn change_of_content_updates_layout() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    add_css(&mut app, "Image { content: url('blue.svg') }");
    assert_eq!(size(&app), (3, 5));
    assert_eq!(count_pixels(&mut app), (0, 15, 385));
}

#[test]
fn content_is_loaded_again_only_when_needed() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    let old = content(&mut app).unwrap();
    // Pixmaps are only equal if one is a clone of the other.
    let id = app.ui().find(&".image".parse().unwrap()).unwrap();
    let image = app.ui_mut().widget_mut(id).unwrap();
    let image = image.downcast_mut::<Image>().unwrap();
    AsMut::<Style>::as_mut(image).add_style("color: #ff0000");
    app.process_events().unwrap();
    assert_eq!(content(&mut app).unwrap(), old);
}

#[test]
fn update_keeps_content() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    let id = app.ui().find(&".image".parse().unwrap()).unwrap();
    let image = app.ui_mut().widget_mut(id).unwrap();
    let image = image.downcast_mut::<Image>().unwrap();
    image.update_for_tests(&Image::new(test_pixmap())).unwrap();
    app.process_events().unwrap();
    assert_eq!(size(&app), (4, 2));
}

#[traced_test]
#[test]
fn pixmap_is_displayed_if_content_cannot_be_loaded() {
    let image = Image::new(test_pixmap());
    let mut app = styled_app(image, "Image { content: url('none.svg') }");
    assert_eq!(size(&app), (1, 1));
    assert!(logs_contain(
        "failed to load image \"none.svg\": no such file"
    ));

    add_css(&mut app, "Image { content: url('broken.svg') }");
    assert_eq!(size(&app), (1, 1));
    assert!(logs_contain("failed to load image \"broken.svg\""));

    add_css(&mut app, "Image { content: url('a.png') }");
    assert_eq!(size(&app), (1, 1));
    assert!(logs_contain("only SVG images are supported"));
}

#[traced_test]
#[test]
fn content_is_loaded_once_for_all_images() {
    let window = Window::new("window")
        .with_child("image", Image::from_style().arc())
        .unwrap()
        .with_child("other", Image::from_style().arc())
        .unwrap();
    let mut app = test_app_builder(window)
        .with_theme(Theme::empty())
        .with_style_sheet(sheet("Image { content: url('none.svg') }"))
        .build()
        .unwrap();
    // The image is requested by each widget each time it's measured or drawn.
    count_pixels(&mut app);
    count_pixels(&mut app);
    logs_assert(|lines: &[&str]| {
        let is_failure = |line: &&&str| line.contains("failed to load image \"none.svg\"");
        match lines.iter().filter(is_failure).count() {
            1 => Ok(()),
            count => Err(format!("{count} attempts to load the image")),
        }
    });
}

#[test]
fn images_with_the_same_content_share_it() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    let first = content(&mut app).unwrap();
    assert_eq!(content(&mut app).unwrap(), first);
    // Another scale is another image.
    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    assert_ne!(content(&mut app).unwrap(), first);
}

#[test]
fn adding_stylesheet_forgets_loaded_images() {
    let mut app = styled_app(Image::from_style(), "Image { content: url('red.svg') }");
    let old = content(&mut app).unwrap();
    add_css(&mut app, "Image { color: #ff0000 }");
    // Pixmaps are only equal if one is a clone of the other.
    assert_ne!(content(&mut app).unwrap(), old);
    assert_eq!(size(&app), (4, 2));
}
