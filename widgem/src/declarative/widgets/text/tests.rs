use {
    super::*,
    crate::{
        declarative::{
            app::App,
            bind::bind,
            build_context::BuildContext,
            draw::Painter,
            event::{Event, event_queue},
            input::{MouseInputEvent, WidgetWithMouseEvents},
            key::KeyPath,
            layout::{WidgetWithScrollRequests, container::content_rect},
            style::{Theme, WidgetStyle},
            system::System,
            test_widgets::{
                KeyCode, Proxy, UpdateForTests, advance_time, built_children, key_input,
                measure_text, mouse_input_event, new_tree, shortcut_press, test_app_builder,
                test_app_with_font, test_font_path, test_pixmap,
            },
            tree::WidgetId,
            widget::{TypeMismatch, UpdateFlags},
            widgets::{Image, Window},
        },
        shortcut::KeyCombinations,
        types::PpxSuffix,
    },
    derive_more::Debug,
    std::{
        mem,
        sync::{Arc, Mutex},
    },
    tracing_test::traced_test,
    winit::event::{DeviceId, ElementState, MouseButton},
};

/// Creates an application with a font and a stylesheet whose root widget (a `Proxy`)
/// builds a `Text`. The `Text` is at `.0`.
fn app(text: &str, css: &str) -> App {
    test_app_builder(Proxy::new(Text::new().with_text(text).arc()))
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn text_id(app: &App) -> WidgetId {
    app.ui().find(&".0".parse().unwrap()).unwrap()
}

/// Size of the text of the application when it's wrapped at `width`.
fn size(app: &mut App, width: Option<i32>) -> (i32, i32) {
    let id = text_id(app);
    let (tree, system) = app.ui_and_system_mut();
    let size = measure_text(tree, system, id, width.map(|width| width.ppx())).unwrap();
    (size.x().to_i32(), size.y().to_i32())
}

/// Makes the root widget of the application build a `Text` with another text.
fn set_text(app: &mut App, text: &str) {
    let (tree, system) = app.ui_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = Text::new().with_text(text).arc();
    tree.expand(system, root).unwrap();
    tree.update_styles(system);
}

fn add_css(app: &mut App, css: &str) {
    app.system_mut().add_css(css).unwrap();
    app.update_styles();
}

#[test]
fn new() {
    assert_eq!(Text::new().with_text("hello").text(), "hello");
    assert_eq!(Text::new().with_text(String::from("hello")).text(), "hello");
}

#[test]
fn builds_nothing() {
    let text = Text::new().with_text("hello");
    assert!(built_children(&text).is_empty());
}

#[test]
fn update_overwrites_text() {
    let mut text = Text::new().with_text("old");
    text.update_for_tests(&Text::new().with_text("new"))
        .unwrap();
    assert_eq!(text.text(), "new");
}

#[test]
fn update_rejects_other_type() {
    let mut text = Text::new().with_text("old");
    assert_eq!(
        text.update_for_tests(&Image::new(test_pixmap())),
        Err(TypeMismatch)
    );
    assert_eq!(text.text(), "old");
}

#[test]
fn clone_box() {
    let copy = Text::new().with_text("hello").clone_box();
    assert_eq!(copy.downcast_ref::<Text>().unwrap().text(), "hello");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Text, _: Event<'_, MouseInputEvent>| Ok(());
    assert_eq!(
        Text::new()
            .with_text("a")
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Text::new().with_text("a");
    assert!(
        !persistent
            .update_for_tests(&Text::new().with_text("a").after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(events.mouse_input.handler_counts(), (0, 1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update_for_tests(&Text::new().with_text("a").after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update_for_tests(&Text::new().with_text("a"))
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
fn supports_focus_but_is_not_focusable_by_default() {
    let text = Text::new().with_text("a");
    let with_key_events = text.as_widget_with_key_events().unwrap();
    assert!(!with_key_events.is_focusable());
    assert!(!with_key_events.accepts_input_method());
    assert!(with_key_events.key_event_delegate().is_none());
    assert!(
        Text::new()
            .with_text("a")
            .with_focusable(true)
            .is_focusable()
    );
    // An editable text is not focusable either: it's a delegate of another widget.
    let text = Text::new().with_text("a").with_editable(true);
    assert!(!text.is_focusable());
    assert!(text.accepts_input_method());
}

#[test]
fn editing_properties() {
    let text = Text::new().with_text("a");
    assert!(!text.is_editable());
    assert!(text.is_multiline());
    assert_eq!(text.selected_text(), None);
    let text = text.with_editable(true).with_multiline(false);
    assert!(text.is_editable());
    assert!(!text.is_multiline());
}

#[test]
fn update_overwrites_editing_properties() {
    let mut text = Text::new().with_text("a");
    let new = Text::new()
        .with_text("a")
        .with_editable(true)
        .with_multiline(false);
    let flags = text.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert!(text.is_editable());
    assert!(!text.is_multiline());
    assert!(text.update_for_tests(&new).unwrap().is_empty());
}

#[test]
fn debug_shows_editing_properties() {
    let text = Text::new()
        .with_text("a")
        .with_editable(true)
        .with_multiline(false);
    let debug = format!("{text:?}");
    assert_eq!(
        debug,
        "Text { text: Specified(\"a\"), editable: Specified(true), multiline: Specified(false), wrap: Unspecified(WordOrGlyph), .. }"
    );
}

#[test]
fn update_reports_modification() {
    let mut text = Text::new().with_text("a");
    assert!(
        !text
            .update_for_tests(&Text::new().with_text("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        text.update_for_tests(&Text::new().with_text("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !text
            .update_for_tests(&Text::new().with_text("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn debug_omits_editor() {
    let mut tree = new_tree(Text::new().with_text("a").boxed());
    let root = tree.root();
    let persistent = format!("{:?}", tree.widget(root).unwrap());
    assert_eq!(persistent, format!("{:?}", Text::new().with_text("a")));
    assert!(persistent.starts_with("Text { text: Specified(\"a\"), editable: "));
    tree.update_styles();
    assert_eq!(format!("{:?}", tree.widget(root).unwrap()), persistent);
}

#[test]
fn built_value_cannot_be_measured() {
    let mut system = System::new();
    let error = Text::new()
        .with_text("a")
        .unrestricted_text_size(system.font_system_mut(), &InheritedStyle::default(), None)
        .unwrap_err();
    assert_eq!(error.to_string(), "Text is not added to a tree");
}

#[test]
fn size_of_single_line() {
    let mut app = app("Hello", "");
    let (width, height) = size(&mut app, None);
    assert!(width > 0);
    // Default font size is 13px, and the line height is 1.2 of it.
    assert_eq!(height, 16);
    // Measuring doesn't change the result.
    assert_eq!(size(&mut app, None), (width, height));
}

#[test]
fn size_of_empty_text() {
    let mut app = app("", "");
    assert_eq!(size(&mut app, None), (0, 16));
}

#[test]
fn size_of_multiple_lines() {
    let mut app = app("Hello\nHello world\nHello", "");
    let (width, height) = size(&mut app, None);
    assert_eq!(height, 16 * 3);
    set_text(&mut app, "Hello world");
    assert_eq!(size(&mut app, None), (width, 16));
}

#[test]
fn size_follows_text() {
    let mut app = app("Hello", "");
    let (short, _) = size(&mut app, None);
    set_text(&mut app, "Hello world");
    let (long, height) = size(&mut app, None);
    assert!(long > short, "{long} > {short}");
    assert_eq!(height, 16);
    set_text(&mut app, "Hello");
    assert_eq!(size(&mut app, None), (short, 16));
}

#[test]
fn size_is_measured_before_styles_are_calculated() {
    let mut tree = new_tree(Text::new().with_text("").boxed());
    let root = tree.root();
    let fonts = tree.system_mut().font_system_mut().db_mut();
    fonts.load_font_file(test_font_path()).unwrap();
    // Default style is used.
    let size = tree.unrestricted_text_size(root, None).unwrap();
    assert_eq!((size.x().to_i32(), size.y().to_i32()), (0, 16));
}

#[test]
fn width_restriction_wraps_text() {
    let mut app = app("Hello world hello world", "");
    let (full_width, _) = size(&mut app, None);
    let (width, height) = size(&mut app, Some(full_width / 2));
    assert!(width <= full_width / 2, "{width} <= {full_width} / 2");
    assert!(height >= 16 * 2, "{height}");
    // The restriction applies only to that measurement.
    assert_eq!(size(&mut app, None), (full_width, 16));
    // A larger width doesn't change the size.
    assert_eq!(size(&mut app, Some(full_width * 2)), (full_width, 16));
}

#[test]
fn size_follows_font_size() {
    let mut default = app("Hello", "");
    let (default_width, _) = size(&mut default, None);
    let mut large = app("Hello", "Text { font-size: 20px }");
    let (large_width, large_height) = size(&mut large, None);
    assert!(
        large_width > default_width,
        "{large_width} > {default_width}"
    );
    assert_eq!(large_height, 24);
}

#[test]
fn font_size_is_inherited() {
    let mut app = app("Hello", "Proxy { font-size: 20px }");
    assert_eq!(size(&mut app, None).1, 24);
}

#[test]
fn size_follows_line_height() {
    let mut default = app("Hello", "");
    let (default_width, _) = size(&mut default, None);
    let mut app = app("Hello", "Text { line-height: 30px }");
    assert_eq!(size(&mut app, None), (default_width, 30));
}

#[test]
fn size_follows_zoom() {
    let mut default = app("Hello", "");
    let (default_width, _) = size(&mut default, None);
    let mut app = app("Hello", "Text { zoom: 2 }");
    let (width, height) = size(&mut app, None);
    assert!(width > default_width, "{width} > {default_width}");
    // The font size is 26px, the line height is 31.2px.
    assert_eq!(height, 31);
}

#[test]
fn size_follows_style_change() {
    let mut app = app("Hello", "");
    let (default_width, _) = size(&mut app, None);
    add_css(&mut app, "Text { font-size: 20px }");
    let (width, height) = size(&mut app, None);
    assert!(width > default_width, "{width} > {default_width}");
    assert_eq!(height, 24);
}

#[test]
fn tiny_font_size_is_supported() {
    let mut app = app("Hello", "Text { font-size: 0px }");
    assert_eq!(size(&mut app, None).1, 1);
}

/// Result of `Widget::size_hint` of the text of the application.
fn size_hint(app: &mut App, width: Option<i32>) -> (i32, i32) {
    let id = text_id(app);
    let (tree, system) = app.ui_and_system_mut();
    let style = tree.inherited_style(id).unwrap().clone();
    let size = tree
        .widget(id)
        .unwrap()
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(&mut SizeHintRequest::new(
            system,
            WidgetStyle::for_tests(&style),
            width.map(|width| width.ppx()),
        ))
        .unwrap();
    assert_eq!(size.min, size.preferred);
    let size = size.preferred;
    (size.x().to_i32(), size.y().to_i32())
}

#[test]
fn size_hint_is_the_size_of_the_text() {
    let mut app = app("Hello world hello world", "Text { zoom: 2 }");
    let (full_width, height) = size(&mut app, None);
    assert_eq!(size_hint(&mut app, None), (full_width, height));
    assert_eq!(size_hint(&mut app, Some(full_width)), (full_width, height));
    assert_eq!(
        size_hint(&mut app, Some(full_width * 2)),
        (full_width, height)
    );
}

#[test]
fn size_hint_for_smaller_width_is_the_size_of_wrapped_text() {
    let mut app = app("Hello world hello world", "");
    let (full_width, _) = size(&mut app, None);
    let (width, height) = size_hint(&mut app, Some(full_width / 2));
    assert_eq!((width, height), size(&mut app, Some(full_width / 2)));
    assert!(width <= full_width / 2, "{width} <= {full_width} / 2");
    assert!(height >= 16 * 2, "{height}");
    // A word is not broken, so the text can be wider than requested.
    let narrowest = size_hint(&mut app, Some(0));
    assert!(narrowest.0 > 0, "{narrowest:?}");
    assert_eq!(size_hint(&mut app, Some(-10)), narrowest);
}

#[test]
fn size_hint_fails_without_fonts() {
    let mut system = System::new();
    let mut tree = new_tree(Text::new().with_text("Hello").boxed());
    let root = tree.root();
    tree.update_styles();
    let style = tree.inherited_style(root).unwrap().clone();
    let error = tree
        .widget(root)
        .unwrap()
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(&mut SizeHintRequest::new(
            &mut system,
            WidgetStyle::for_tests(&style),
            None,
        ))
        .unwrap_err();
    assert_eq!(error.to_string(), "no fonts are loaded");
}

#[test]
fn text_cannot_be_measured_without_fonts() {
    let mut tree = new_tree(Text::new().with_text("Hello").boxed());
    let root = tree.root();
    tree.update_styles();
    let error = tree.unrestricted_text_size(root, None).unwrap_err();
    assert_eq!(error.to_string(), "no fonts are loaded");
}

#[test]
fn clone_of_persistent_widget_keeps_text() {
    let mut app = app("Hello", "");
    let expected = size(&mut app, None);
    let id = text_id(&app);
    let copy = app.ui().widget(id).unwrap().clone();
    let copy = copy.downcast_ref::<Text>().unwrap();
    let style = app.ui().inherited_style(id).unwrap().clone();
    let font_system = app.system_mut().font_system_mut();
    let size = copy
        .unrestricted_text_size(font_system, &style, None)
        .unwrap();
    assert_eq!((size.x().to_i32(), size.y().to_i32()), expected);
}

// Drawing.

const TAMPERED: [u8; 4] = [0, 0, 255, 255];

/// Creates an application with a font and a stylesheet whose root widget is a `Window`
/// that contains a `Text` at `.text`.
fn window_app(text: &str, css: &str) -> App {
    let window = Window::new("window")
        .with_child("text", Text::new().with_text(text).arc())
        .unwrap();
    test_app_builder(window)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn drawn_text_id(app: &App) -> WidgetId {
    app.ui().find(&".text".parse().unwrap()).unwrap()
}

/// The persistent `Text` of an application created by `window_app`.
fn drawn_text(app: &mut App) -> &mut Text {
    let id = drawn_text_id(app);
    let widget = app.ui_mut().widget_mut(id).unwrap();
    widget.downcast_mut::<Text>().unwrap()
}

/// Draws the window of an application created by `window_app`.
fn draw_window(app: &mut App) -> Pixmap {
    let root = app.ui().root();
    let mut pixmap = Pixmap::new(200, 100).unwrap();
    app.draw_window(root, &mut pixmap).unwrap();
    pixmap
}

fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let color = pixmap.pixel(x, y).unwrap();
    [color.red(), color.green(), color.blue(), color.alpha()]
}

/// Replaces the stored image of the text with a color that the text is not drawn with,
/// so it's visible whether the image is drawn again.
fn tamper(app: &mut App) {
    let image = drawn_text(app).image.get_mut().as_mut().unwrap();
    image.pixmap.fill(Color::from_rgba8(0, 0, 255, 255));
}

/// Size of the stored image of the text.
fn image_size(app: &mut App) -> (u32, u32) {
    let image = drawn_text(app).image.get_mut().as_ref().unwrap();
    (image.pixmap.width(), image.pixmap.height())
}

#[test]
fn widget_that_is_not_in_tree_is_not_drawn() {
    let mut pixmap = Pixmap::new(10, 10).unwrap();
    let mut system = System::new();
    let style = InheritedStyle::default();
    let mut ctx = DrawContext::new(
        Painter::new(&mut pixmap, Point::default(), None),
        &mut system,
        WidgetStyle::for_tests(&style),
        Size::new(10.ppx(), 10.ppx()),
    );
    let error = Text::new().with_text("Hello").draw(&mut ctx).unwrap_err();
    assert_eq!(error.to_string(), "Text is not added to a tree");
}

#[test]
fn image_has_size_of_widget() {
    let mut app = window_app("Hello", "");
    assert!(drawn_text(&mut app).image.get_mut().is_none());
    draw_window(&mut app);
    let id = drawn_text_id(&app);
    let size = app.ui().geometry(id).unwrap().unwrap().size;
    assert_eq!(
        image_size(&mut app),
        (size.x().to_i32() as u32, size.y().to_i32() as u32)
    );
}

#[test]
fn padding_and_border_are_around_text() {
    let mut plain_app = window_app("Hello", "");
    let plain = draw_window(&mut plain_app);
    let id = drawn_text_id(&plain_app);
    let plain_size = plain_app.ui().geometry(id).unwrap().unwrap().size;
    let (width, height) = image_size(&mut plain_app);

    let css = "Text { padding: 3px 7px; border: 1px solid #0000ff; background: #ffff00 }";
    let mut app = window_app("Hello", css);
    let pixmap = draw_window(&mut app);
    let id = drawn_text_id(&app);
    let size = app.ui().geometry(id).unwrap().unwrap().size;
    assert_eq!(
        size,
        Size::new(plain_size.x() + 16.ppx(), plain_size.y() + 8.ppx())
    );
    // The text has the same size and is moved by the left and the top paddings
    // and the border.
    assert_eq!(image_size(&mut app), (width, height));
    assert_eq!(pixel(&pixmap, 10, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&pixmap, 1, 1), [255, 255, 0, 255]);
    let yellow = [255, 255, 0, 255];
    let mut has_text = false;
    for y in 0..height {
        for x in 0..width {
            let is_text = pixel(&plain, x, y) != pixel(&plain, 199, 99);
            has_text |= is_text;
            let is_text_in_padded = pixel(&pixmap, x + 8, y + 4) != yellow;
            assert_eq!(is_text_in_padded, is_text, "{x},{y}");
        }
    }
    assert!(has_text);
}

#[test]
fn text_is_wrapped_at_width_inside_padding() {
    let mut app = window_app("Hello world hello world", "Text:min { width: 0px }");
    let id = drawn_text_id(&app);
    let (ui, system) = app.ui_and_system_mut();
    let plain = ui.size_hint(system, id, Some(80.ppx())).unwrap().preferred;

    add_css(&mut app, "Text { padding: 0px 10px }");
    app.update_layout();
    let (ui, system) = app.ui_and_system_mut();
    let padded = ui.size_hint(system, id, Some(100.ppx())).unwrap().preferred;
    assert_eq!(padded.y(), plain.y());
    let narrow = ui.size_hint(system, id, Some(80.ppx())).unwrap().preferred;
    assert!(narrow.y() > plain.y(), "{narrow:?}");
}

#[test]
fn image_is_stored_while_nothing_changes() {
    let mut app = window_app("Hello", "");
    let first = draw_window(&mut app);
    assert_ne!(pixel(&first, 0, 0), TAMPERED);
    tamper(&mut app);
    let pixmap = draw_window(&mut app);
    assert_eq!(pixel(&pixmap, 0, 0), TAMPERED);
    assert_eq!(pixel(&draw_window(&mut app), 0, 0), TAMPERED);
}

#[test]
fn image_is_drawn_again_when_text_changes() {
    let mut app = window_app("Hello", "");
    let first = draw_window(&mut app);
    tamper(&mut app);
    drawn_text(&mut app)
        .update_for_tests(&Text::new().with_text("Hello"))
        .unwrap();
    assert_eq!(pixel(&draw_window(&mut app), 0, 0), TAMPERED);

    drawn_text(&mut app)
        .update_for_tests(&Text::new().with_text("World"))
        .unwrap();
    let pixmap = draw_window(&mut app);
    assert_ne!(pixel(&pixmap, 0, 0), TAMPERED);
    assert_ne!(pixmap.data(), first.data());
}

#[test]
fn image_is_drawn_again_when_color_changes() {
    let mut app = window_app("Hello", "Text { color: #ff0000 }");
    let first = draw_window(&mut app);
    assert!(first.pixels().iter().all(|color| color.red() == 255));
    tamper(&mut app);
    app.system_mut().add_css("Text { color: #00ff00 }").unwrap();
    app.update_styles();
    app.update_layout();
    let pixmap = draw_window(&mut app);
    assert!(pixmap.pixels().iter().all(|color| color.green() == 255));
    assert!(pixmap.pixels().iter().any(|color| color.red() < 128));
}

#[test]
fn image_is_drawn_again_when_font_size_changes() {
    let mut app = window_app("Hello", "");
    draw_window(&mut app);
    let old_size = image_size(&mut app);
    tamper(&mut app);
    app.system_mut()
        .add_css("Text { font-size: 30px }")
        .unwrap();
    app.update_styles();
    app.update_layout();
    let pixmap = draw_window(&mut app);
    assert_ne!(pixel(&pixmap, 0, 0), TAMPERED);
    let new_size = image_size(&mut app);
    assert!(
        new_size.0 > old_size.0 && new_size.1 > old_size.1,
        "{new_size:?}"
    );
}

#[test]
fn text_is_wrapped_at_width_of_widget() {
    let mut app = window_app("Hello world hello world", "");
    let wide = draw_window(&mut app);
    let (width, height) = image_size(&mut app);
    assert!(width > 120, "{width}");
    tamper(&mut app);

    app.system_mut().add_css("Text { width: 60px }").unwrap();
    app.update_styles();
    app.update_layout();
    let pixmap = draw_window(&mut app);
    assert_ne!(pixel(&pixmap, 0, 0), TAMPERED);
    let (new_width, new_height) = image_size(&mut app);
    assert_eq!(new_width, 60);
    assert!(new_height >= height * 2, "{new_height}");
    // The next lines are drawn, and nothing is drawn outside of the widget.
    let is_drawn = |x, y| pixel(&pixmap, x, y) != [255; 4];
    assert!((height..new_height).any(|y| (0..new_width).any(|x| is_drawn(x, y))));
    assert!(!(0..100).any(|y| (new_width..200).any(|x| is_drawn(x, y))));
    assert_ne!(pixmap.data(), wide.data());
}

// Editing.

/// The root widget of the editing tests. It builds a window with:
///
/// ```text
/// .0.text  the edited `Text`, focusable, with `value`
/// .0.z     another focusable `Text`
/// ```
///
/// It handles `text_change_requested` of the edited text: it adds the new text to `edits`
/// and stores it in `value` unless `rejects_edits`.
#[derive(Debug, Clone)]
struct Host {
    value: String,
    is_editable: bool,
    is_multiline: bool,
    rejects_edits: bool,
    edits: Arc<Mutex<Vec<String>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn new(value: &str) -> Self {
        Self {
            value: value.into(),
            is_editable: true,
            is_multiline: true,
            rejects_edits: false,
            edits: Arc::default(),
            common: WidgetCommon::default(),
        }
    }

    fn single_line(mut self) -> Self {
        self.is_multiline = false;
        self
    }

    fn text_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.edits.lock().unwrap().push(event.data().clone());
        if !self.rejects_edits {
            self.value = event.into_data();
        }
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_text(&self.value)
            .with_editable(self.is_editable)
            .with_multiline(self.is_multiline)
            .with_focusable(true)
            .on_text_change_requested(ctx, Self::text_change_requested);
        let other = Text::new().with_text("other").with_focusable(true);
        Ok(Window::new("window")
            .with_child("text", text.arc())?
            .with_child("z", other.arc())?
            .arc()
            .into())
    }
}

impl Widget for Host {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let new = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        *self = new.clone();
        Ok(UpdateFlags::data_modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

const EDITED: &str = ".0.text";

fn key_path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn char_key(char: char) -> KeyboardInput {
    key_input(KeyCode::Char(char), ElementState::Pressed)
}

fn ime(ime: Ime) -> InputMethodEvent {
    InputMethodEvent::new(ime)
}

/// An application of a `Host`.
struct Editing {
    app: App,
    edits: Arc<Mutex<Vec<String>>>,
    window: WidgetId,
}

impl Editing {
    fn new(host: Host) -> Self {
        Self::with_fonts(host, true)
    }

    fn with_fonts(host: Host, has_fonts: bool) -> Self {
        let edits = Arc::clone(&host.edits);
        let mut builder = test_app_builder(host).with_theme(Theme::empty());
        if has_fonts {
            builder = builder.with_font(test_font_path());
        }
        let app = builder.build().unwrap();
        let window = app.ui().find(&key_path(".0")).unwrap();
        let mut editing = Self { app, edits, window };
        if *editing.widget().editable.get() {
            editing.move_cursor_to_end();
        }
        editing
    }

    /// Puts the cursor at the end of the text. A new text has it at the start,
    /// and most tests of editing are easier to follow when the typed text
    /// is added to the end.
    fn move_cursor_to_end(&mut self) {
        let id = self.app.ui().find(&key_path(EDITED)).unwrap();
        let widget = self.app.ui_mut().widget_mut(id).unwrap();
        let widget = widget.downcast_mut::<Text>().unwrap();
        let mut editor = widget.editor.as_ref().unwrap().lock();
        let end = editor.with_buffer(|buffer| {
            let line = buffer.lines.len().saturating_sub(1);
            let index = buffer.lines.last().map_or(0, |line| line.text().len());
            Cursor::new(line, index)
        });
        editor.set_cursor(end);
    }

    fn widget(&self) -> &Text {
        let id = self.app.ui().find(&key_path(EDITED)).unwrap();
        let widget = self.app.ui().widget(id).unwrap();
        widget.downcast_ref::<Text>().unwrap()
    }

    /// The text that the widget shows, without the text that is being composed.
    fn text(&self) -> String {
        let editor = self.widget().editor.as_ref().unwrap().lock();
        editor.with_buffer(text_without_preedit)
    }

    /// The text that the widget is built with.
    fn specified_text(&self) -> String {
        self.widget().text().into()
    }

    /// The text of the first line of the editor, with the text that is being composed.
    fn first_line(&self) -> String {
        let editor = self.widget().editor.as_ref().unwrap().lock();
        editor.with_buffer(|buffer| buffer.lines[0].text().to_string())
    }

    /// Line and index of the cursor.
    fn cursor(&self) -> (usize, usize) {
        let cursor = self.widget().editor.as_ref().unwrap().lock().cursor();
        (cursor.line, cursor.index)
    }

    fn selected(&self) -> Option<String> {
        self.widget().selected_text()
    }

    /// The value of the host.
    fn value(&self) -> String {
        let root = self.app.ui().root();
        let host = self.app.ui().widget(root).unwrap();
        host.downcast_ref::<Host>().unwrap().value.clone()
    }

    /// The texts that `text_change_requested` was emitted with since the previous call.
    fn edits(&self) -> Vec<String> {
        mem::take(&mut *self.edits.lock().unwrap())
    }

    /// Sends a key to the edited text. Returns whether it's consumed.
    fn press(&mut self, input: KeyboardInput) -> bool {
        self.app.keyboard_input(&key_path(EDITED), input).unwrap()
    }

    /// Presses a standard shortcut, which must be consumed.
    fn shortcut(&mut self, keys: &KeyCombinations) {
        assert!(self.press(shortcut_press(keys)), "{keys:?}");
    }

    fn type_text(&mut self, text: &str) {
        for char in text.chars() {
            assert!(self.press(char_key(char)));
        }
    }

    /// Sends an input method event to the focused widget of the window.
    fn ime(&mut self, event: Ime) {
        self.app
            .window_input_method_event(self.window, ime(event))
            .unwrap();
    }

    /// Sends a press of Tab to the focused widget of the window.
    fn tab(&mut self) {
        let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
        self.app.window_keyboard_input(self.window, tab).unwrap();
    }

    fn focused(&self) -> String {
        let focused = self.app.ui().focused_widget(self.window).unwrap();
        self.app.ui().path_of(focused).unwrap().to_string()
    }

    /// Changes the host and builds it.
    fn change_host(&mut self, change: impl FnOnce(&mut Host)) {
        let root = self.app.ui().root();
        let widget = self.app.ui_mut().widget_mut(root).unwrap();
        change(widget.downcast_mut().unwrap());
        let (tree, system) = self.app.ui_and_system_mut();
        tree.expand(system, root).unwrap();
        self.app.process_events().unwrap();
    }

    /// Moves the clock forward and lets the timers tick.
    fn advance(&mut self, duration: Duration) {
        advance_time(&mut self.app, duration);
    }

    fn draw(&mut self) -> Pixmap {
        let mut pixmap = Pixmap::new(200, 100).unwrap();
        self.app.draw_window(self.window, &mut pixmap).unwrap();
        pixmap
    }

    /// Moves the mouse pointer to the place in the edited text where a press
    /// puts the cursor at `index` of the line that is shown as the line `line`.
    fn move_mouse_to(&mut self, line: usize, index: usize) {
        // The text is laid out for the size of the widget when it's drawn.
        self.draw();
        let editor = self.widget().editor.as_ref().unwrap().lock();
        let (x, y) = editor.with_buffer(|buffer| {
            let run = buffer.layout_runs().nth(line).unwrap();
            let x = match run.glyphs.get(index) {
                Some(glyph) => glyph.x + 1.0,
                None => run
                    .glyphs
                    .last()
                    .map_or(0.0, |glyph| glyph.x + glyph.w - 1.0),
            };
            (x as i32, (run.line_top + run.line_height / 2.0) as i32)
        });
        drop(editor);
        let id = self.app.ui().find(&key_path(EDITED)).unwrap();
        let rect = self.app.ui().rect_in_window(id).unwrap().unwrap();
        // The text is inside the paddings and the border of the widget.
        let container = self.app.ui().common_style(id).unwrap();
        let origin = content_rect(container, rect.size()).top_left();
        let pos = rect.top_left() + origin + Point::new(x.ppx(), y.ppx());
        self.app
            .cursor_moved(self.window, DeviceId::dummy(), pos)
            .unwrap();
    }

    fn mouse_button(&mut self, state: ElementState, button: MouseButton) {
        self.app
            .mouse_input(self.window, DeviceId::dummy(), state, button)
            .unwrap();
    }

    /// Presses the left mouse button.
    fn mouse_press(&mut self) {
        self.mouse_button(ElementState::Pressed, MouseButton::Left);
    }

    /// Releases the left mouse button.
    fn mouse_release(&mut self) {
        self.mouse_button(ElementState::Released, MouseButton::Left);
    }

    /// Presses and releases the left mouse button. It's a single click
    /// even if the button has just been pressed.
    fn single_click(&mut self) {
        // A press of another button starts the count of the clicks again.
        self.mouse_button(ElementState::Pressed, MouseButton::Right);
        self.mouse_button(ElementState::Released, MouseButton::Right);
        self.mouse_press();
        self.mouse_release();
    }

    /// Presses and releases the middle mouse button.
    fn middle_click(&mut self) {
        self.mouse_button(ElementState::Pressed, MouseButton::Middle);
        self.mouse_button(ElementState::Released, MouseButton::Middle);
    }

    /// The text that is the primary selection, if there is one.
    fn primary_selection(&mut self) -> Option<String> {
        self.app.system_mut().primary_selection_text().ok()
    }

    fn set_primary_selection(&mut self, text: &str) {
        let system = self.app.system_mut();
        system.set_primary_selection_text(text).unwrap();
    }

    fn mouse_grabber(&self) -> Option<String> {
        let grabber = self.app.ui().mouse_grabber(self.window)?;
        Some(self.app.ui().path_of(grabber).unwrap().to_string())
    }
}

fn shortcuts() -> &'static crate::shortcut::StandardShortcuts {
    standard_shortcuts()
}

#[test]
fn text_that_is_not_editable_ignores_input() {
    let mut host = Host::new("abc");
    host.is_editable = false;
    let mut editing = Editing::new(host);
    assert!(!editing.press(char_key('x')));
    assert!(!editing.press(shortcut_press(&shortcuts().backspace)));
    assert!(!editing.press(shortcut_press(&shortcuts().select_all)));
    let release = key_input(KeyCode::Char('x'), ElementState::Released);
    assert!(!editing.press(release));
    editing.ime(Ime::Commit("x".into()));
    assert_eq!(editing.text(), "abc");
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.edits(), [""; 0]);
    assert!(!editing.app.ui().is_ime_allowed(editing.window));
}

#[test]
fn cursor_is_at_start_of_text_that_widget_is_created_with() {
    let mut editing = Editing::new(Host::new("ab"));
    // The cursor of the tests is moved to the end.
    assert_eq!(editing.cursor(), (0, 2));
    // A widget that replaces this one is created with its text.
    editing.change_host(|host| host.is_multiline = false);
    editing.change_host(|host| host.value = "abc".into());
    assert_eq!(editing.cursor(), (0, 3));

    let mut app = window_app("ab", "");
    let id = drawn_text_id(&app);
    let widget = app.ui_mut().widget_mut(id).unwrap();
    let widget = widget.downcast_mut::<Text>().unwrap();
    let cursor = widget.editor.as_ref().unwrap().lock().cursor();
    assert_eq!((cursor.line, cursor.index), (0, 0));
}

#[test]
fn typed_text_is_inserted_at_end_and_reported() {
    let mut editing = Editing::new(Host::new("ab"));
    assert_eq!(editing.cursor(), (0, 2));
    editing.type_text("cd");
    assert_eq!(editing.text(), "abcd");
    assert_eq!(editing.value(), "abcd");
    // The widget has the text that the host has built it with.
    assert_eq!(editing.specified_text(), "abcd");
    assert_eq!(editing.edits(), ["abc", "abcd"]);
    assert_eq!(editing.cursor(), (0, 4));
    assert!(editing.press(key_input(KeyCode::Space, ElementState::Pressed)));
    assert_eq!(editing.text(), "abcd ");

    // Releases are consumed and change nothing.
    let release = key_input(KeyCode::Char('x'), ElementState::Released);
    assert!(editing.press(release));
    assert_eq!(editing.text(), "abcd ");
    assert_eq!(editing.edits(), ["abcd "]);
}

#[traced_test]
#[test]
fn text_cannot_be_edited_without_fonts() {
    let mut editing = Editing::with_fonts(Host::new("ab"), false);
    assert!(!editing.press(char_key('c')));
    assert!(logs_contain(
        "`keyboard_input` handler failed: no fonts are loaded"
    ));
    assert!(!editing.press(shortcut_press(&shortcuts().backspace)));
    editing.ime(Ime::Commit("c".into()));
    assert!(logs_contain(
        "`input_method_event` handler failed: no fonts are loaded"
    ));
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.edits(), [""; 0]);
    // A release is consumed as usual.
    let release = key_input(KeyCode::Char('x'), ElementState::Released);
    assert!(editing.press(release));
}

#[test]
fn cursor_stays_in_place_when_host_specifies_edited_text() {
    let mut editing = Editing::new(Host::new("ad"));
    editing.shortcut(&shortcuts().move_to_previous_char);
    assert_eq!(editing.cursor(), (0, 1));
    // The host builds the text with the new value after each key.
    editing.type_text("bc");
    assert_eq!(editing.text(), "abcd");
    assert_eq!(editing.value(), "abcd");
    assert_eq!(editing.cursor(), (0, 3));
    editing.shortcut(&shortcuts().move_to_next_char);
    assert_eq!(editing.cursor(), (0, 4));
    // Moving the cursor is not an edit.
    assert_eq!(editing.edits(), ["abd", "abcd"]);
}

#[test]
fn other_text_specified_by_host_replaces_text_and_moves_cursor_to_end() {
    let mut editing = Editing::new(Host::new("abc"));
    editing.shortcut(&shortcuts().select_previous_char);
    assert_eq!(editing.selected().as_deref(), Some("c"));
    editing.change_host(|host| host.value = "hello".into());
    assert_eq!(editing.text(), "hello");
    assert_eq!(editing.cursor(), (0, 5));
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.edits(), [""; 0]);

    // The same text keeps the cursor.
    editing.shortcut(&shortcuts().move_to_previous_char);
    editing.change_host(|host| host.value = "hello".into());
    assert_eq!(editing.cursor(), (0, 4));
}

#[test]
fn edit_rejected_by_host_is_reverted() {
    let mut host = Host::new("abc");
    host.rejects_edits = true;
    let mut editing = Editing::new(host);
    editing.shortcut(&shortcuts().move_to_previous_char);
    editing.type_text("x");
    assert_eq!(editing.edits(), ["abxc"]);
    assert_eq!(editing.value(), "abc");
    assert_eq!(editing.specified_text(), "abc");
    assert_eq!(editing.text(), "abc");
    assert_eq!(editing.first_line(), "abc");
    assert_eq!(editing.cursor(), (0, 3));
}

#[test]
fn backspace_and_delete() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.shortcut(&shortcuts().backspace);
    assert_eq!(editing.text(), "abc");
    // Nothing to delete after the cursor: the key is consumed anyway.
    editing.shortcut(&shortcuts().delete);
    assert_eq!(editing.text(), "abc");
    editing.shortcut(&shortcuts().move_to_start_of_line);
    assert_eq!(editing.cursor(), (0, 0));
    editing.shortcut(&shortcuts().backspace);
    assert_eq!(editing.text(), "abc");
    editing.shortcut(&shortcuts().delete);
    assert_eq!(editing.text(), "bc");
    assert_eq!(editing.edits(), ["abc", "bc"]);
    editing.shortcut(&shortcuts().move_to_end_of_line);
    assert_eq!(editing.cursor(), (0, 2));
}

#[test]
fn selection() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.shortcut(&shortcuts().select_previous_char);
    editing.shortcut(&shortcuts().select_previous_char);
    assert_eq!(editing.selected().as_deref(), Some("cd"));
    editing.shortcut(&shortcuts().select_next_char);
    assert_eq!(editing.selected().as_deref(), Some("d"));
    // The typed text replaces the selection.
    editing.type_text("x");
    assert_eq!(editing.text(), "abcx");
    assert_eq!(editing.selected(), None);

    editing.shortcut(&shortcuts().select_start_of_line);
    assert_eq!(editing.selected().as_deref(), Some("abcx"));
    // Moving the cursor removes the selection.
    editing.shortcut(&shortcuts().move_to_next_char);
    assert_eq!(editing.selected(), None);
    editing.shortcut(&shortcuts().move_to_start_of_line);
    editing.shortcut(&shortcuts().select_end_of_line);
    assert_eq!(editing.selected().as_deref(), Some("abcx"));

    editing.shortcut(&shortcuts().deselect);
    assert_eq!(editing.selected(), None);
    // There is nothing to deselect now, so the key is not consumed.
    assert!(!editing.press(shortcut_press(&shortcuts().deselect)));

    editing.shortcut(&shortcuts().select_all);
    assert_eq!(editing.selected().as_deref(), Some("abcx"));
    editing.shortcut(&shortcuts().backspace);
    assert_eq!(editing.text(), "");
    assert_eq!(editing.edits(), ["abcx", ""]);
}

#[test]
fn words() {
    let mut editing = Editing::new(Host::new("one two three"));
    editing.shortcut(&shortcuts().move_to_previous_word);
    assert_eq!(editing.cursor(), (0, 8));
    editing.shortcut(&shortcuts().select_previous_word);
    assert_eq!(editing.selected().as_deref(), Some("two "));
    editing.shortcut(&shortcuts().move_to_previous_word);
    editing.shortcut(&shortcuts().move_to_next_word);
    editing.shortcut(&shortcuts().select_next_word);
    let selected = editing.selected().unwrap();
    assert_eq!(selected.trim(), "two");
    editing.shortcut(&shortcuts().deselect);

    editing.shortcut(&shortcuts().move_to_end_of_line);
    editing.shortcut(&shortcuts().delete_start_of_word);
    assert_eq!(editing.text(), "one two ");
    editing.shortcut(&shortcuts().move_to_start_of_line);
    editing.shortcut(&shortcuts().delete_end_of_word);
    assert_eq!(editing.text().trim(), "two");
}

#[test]
fn lines_of_multiline_text() {
    let mut editing = Editing::new(Host::new("ab"));
    editing.shortcut(&shortcuts().insert_paragraph_separator);
    editing.type_text("cd");
    assert_eq!(editing.text(), "ab\ncd");
    assert_eq!(editing.edits(), ["ab\n", "ab\nc", "ab\ncd"]);
    assert_eq!(editing.cursor(), (1, 2));

    editing.shortcut(&shortcuts().move_to_previous_line);
    assert_eq!(editing.cursor(), (0, 2));
    editing.shortcut(&shortcuts().move_to_next_line);
    assert_eq!(editing.cursor(), (1, 2));
    editing.shortcut(&shortcuts().move_to_start_of_document);
    assert_eq!(editing.cursor(), (0, 0));
    editing.shortcut(&shortcuts().select_end_of_document);
    assert_eq!(editing.selected().as_deref(), Some("ab\ncd"));
    editing.shortcut(&shortcuts().move_to_end_of_document);
    assert_eq!(editing.cursor(), (1, 2));
    editing.shortcut(&shortcuts().select_previous_line);
    assert_eq!(editing.selected().as_deref(), Some("\ncd"));
    editing.shortcut(&shortcuts().move_to_start_of_document);
    editing.shortcut(&shortcuts().select_next_line);
    assert_eq!(editing.selected().as_deref(), Some("ab\n"));
    assert_eq!(editing.text(), "ab\ncd");
}

#[test]
fn single_line_text_does_not_handle_keys_of_lines() {
    let mut editing = Editing::new(Host::new("ab").single_line());
    for keys in [
        &shortcuts().insert_paragraph_separator,
        &shortcuts().move_to_next_line,
        &shortcuts().move_to_previous_line,
        &shortcuts().select_next_line,
        &shortcuts().select_previous_line,
        &shortcuts().move_to_next_page,
        &shortcuts().move_to_previous_page,
    ] {
        assert!(!editing.press(shortcut_press(keys)), "{keys:?}");
    }
    let enter = key_input(KeyCode::Enter, ElementState::Pressed);
    assert!(!editing.press(enter));
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.cursor(), (0, 2));
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.edits(), [""; 0]);
}

#[test]
fn line_breaks_of_single_line_text_are_replaced_with_spaces() {
    let mut editing = Editing::new(Host::new("a\nb").single_line());
    // The specified text is not changed.
    assert_eq!(editing.specified_text(), "a\nb");
    assert_eq!(editing.text(), "a b");
    assert_eq!(editing.first_line(), "a b");
    // The value of the host is not an edit.
    assert_eq!(editing.edits(), [""; 0]);

    editing.app.system_mut().set_clipboard_text("c\nd").unwrap();
    editing.shortcut(&shortcuts().paste);
    assert_eq!(editing.text(), "a bc d");
    editing.ime(Ime::Commit("e\nf".into()));
    assert_eq!(editing.text(), "a bc de f");

    // The text gets its line breaks back only with a new value.
    editing.change_host(|host| host.is_multiline = true);
    assert_eq!(editing.text(), "a bc de f");
    editing.change_host(|host| host.value = "x\ny".into());
    assert_eq!(editing.text(), "x\ny");
    editing.change_host(|host| host.is_multiline = false);
    assert_eq!(editing.text(), "x y");
    assert_eq!(editing.first_line(), "x y");
}

#[test]
fn keys_that_are_not_for_text_are_not_consumed() {
    let mut editing = Editing::new(Host::new("ab"));
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    assert!(!editing.press(tab.clone()));
    assert!(!editing.press(tab.with_modifiers(ModifiersState::SHIFT)));
    let escape = KeyboardInput::named(NamedKey::Escape, ElementState::Pressed);
    assert!(!editing.press(escape));
    let f5 = KeyboardInput::named(NamedKey::F5, ElementState::Pressed);
    assert!(!editing.press(f5));
    // A character with the modifiers of a command.
    let command = ModifiersState::CONTROL | ModifiersState::SUPER;
    assert!(!editing.press(char_key('q').with_modifiers(command)));
    // A control character.
    assert!(!editing.press(f5_with_text("\u{8}")));
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.edits(), [""; 0]);

    // Ctrl with Alt is AltGr, and Shift is a part of typing.
    let alt_gr = ModifiersState::CONTROL | ModifiersState::ALT;
    assert!(editing.press(f5_with_text("@").with_modifiers(alt_gr)));
    assert!(editing.press(char_key('Q').with_modifiers(ModifiersState::SHIFT)));
    assert_eq!(editing.text(), "ab@Q");
}

/// A key that is not a part of any shortcut, with the text it produces.
fn f5_with_text(text: &str) -> KeyboardInput {
    KeyboardInput::named(NamedKey::F5, ElementState::Pressed).with_text(text)
}

#[test]
fn undo_and_redo_are_consumed_and_do_nothing() {
    let mut editing = Editing::new(Host::new("ab"));
    editing.type_text("c");
    editing.shortcut(&shortcuts().undo);
    editing.shortcut(&shortcuts().redo);
    assert_eq!(editing.text(), "abc");
    assert_eq!(editing.edits(), ["abc"]);
}

#[traced_test]
#[test]
fn clipboard() {
    let mut editing = Editing::new(Host::new("abcd"));
    // Nothing is selected, so nothing is copied or cut.
    editing.shortcut(&shortcuts().copy);
    editing.shortcut(&shortcuts().cut);
    assert!(editing.app.system_mut().clipboard_text().is_err());
    assert_eq!(editing.text(), "abcd");
    // Nothing to paste.
    editing.shortcut(&shortcuts().paste);
    assert!(logs_contain("failed to paste: the clipboard is empty"));
    assert_eq!(editing.text(), "abcd");

    editing.shortcut(&shortcuts().select_previous_char);
    editing.shortcut(&shortcuts().select_previous_char);
    editing.shortcut(&shortcuts().copy);
    assert_eq!(editing.app.system_mut().clipboard_text().unwrap(), "cd");
    assert_eq!(editing.text(), "abcd");
    assert_eq!(editing.selected().as_deref(), Some("cd"));

    editing.shortcut(&shortcuts().move_to_start_of_line);
    editing.shortcut(&shortcuts().paste);
    assert_eq!(editing.text(), "cdabcd");
    assert_eq!(editing.cursor(), (0, 2));

    editing.shortcut(&shortcuts().select_next_char);
    editing.shortcut(&shortcuts().cut);
    assert_eq!(editing.app.system_mut().clipboard_text().unwrap(), "a");
    assert_eq!(editing.text(), "cdbcd");
    // The pasted text replaces the selection.
    editing.shortcut(&shortcuts().select_all);
    editing.shortcut(&shortcuts().paste);
    assert_eq!(editing.text(), "a");
    assert_eq!(editing.edits(), ["cdabcd", "cdbcd", "a"]);

    // A text of many lines is pasted as it is.
    editing.app.system_mut().set_clipboard_text("x\ny").unwrap();
    editing.shortcut(&shortcuts().paste);
    assert_eq!(editing.text(), "ax\ny");
}

// Input method.

#[test]
fn composed_text_is_shown_but_is_not_a_part_of_text_until_committed() {
    let mut editing = Editing::new(Host::new("ab"));
    assert!(editing.app.ui().is_ime_allowed(editing.window));
    editing.ime(Ime::Enabled);
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    assert_eq!(editing.first_line(), "abka");
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.value(), "ab");
    editing.ime(Ime::Preedit("kan".into(), None));
    assert_eq!(editing.first_line(), "abkan");
    assert_eq!(editing.edits(), [""; 0]);

    editing.ime(Ime::Preedit(String::new(), None));
    editing.ime(Ime::Commit("かん".into()));
    assert_eq!(editing.first_line(), "abかん");
    assert_eq!(editing.text(), "abかん");
    assert_eq!(editing.value(), "abかん");
    assert_eq!(editing.edits(), ["abかん"]);
    editing.ime(Ime::Disabled);
    assert_eq!(editing.text(), "abかん");
    // The widget has not asked to reset the input method.
    assert!(!editing.app.ui_mut().take_ime_reset_request(editing.window));
}

#[test]
fn input_method_event_is_consumed_by_editable_text() {
    let mut editing = Editing::new(Host::new("ab"));
    let id = editing.app.ui().find(&key_path(EDITED)).unwrap();
    let (tree, system) = editing.app.ui_and_system_mut();
    let event = ime(Ime::Commit("c".into()));
    let (is_consumed, touched) = tree.input_method_event(system, id, event).unwrap();
    assert!(is_consumed);
    assert_eq!(touched, [id]);
}

#[test]
fn composed_text_is_committed_when_focus_is_lost() {
    let mut editing = Editing::new(Host::new("ab"));
    assert_eq!(editing.focused(), EDITED);
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    editing.tab();
    assert_eq!(editing.focused(), ".0.z");
    assert_eq!(editing.first_line(), "abka");
    assert_eq!(editing.text(), "abka");
    assert_eq!(editing.value(), "abka");
    assert_eq!(editing.edits(), ["abka"]);
    // The input method of the window must discard its text.
    assert!(editing.app.ui_mut().take_ime_reset_request(editing.window));
    assert!(!editing.app.ui_mut().take_ime_reset_request(editing.window));
    // The other text is not editable.
    assert!(!editing.app.ui().is_ime_allowed(editing.window));
}

#[test]
fn composed_text_is_committed_when_window_loses_focus() {
    let mut editing = Editing::new(Host::new("ab"));
    let window = editing.window;
    editing.app.window_focus_changed(window, true).unwrap();
    editing.ime(Ime::Preedit("ka".into(), None));
    assert_eq!(editing.edits(), [""; 0]);
    editing.app.window_focus_changed(window, false).unwrap();
    assert_eq!(editing.text(), "abka");
    assert_eq!(editing.edits(), ["abka"]);
    assert!(editing.app.ui_mut().take_ime_reset_request(window));
    // The widget keeps the focus.
    assert_eq!(editing.focused(), EDITED);
    assert!(editing.widget().is_focused);
}

// Focus.

#[test]
fn text_is_selected_when_focused_with_tab_and_deselected_when_focus_is_lost() {
    let mut editing = Editing::new(Host::new("abc"));
    // The focus is received automatically at start.
    assert!(editing.widget().is_focused);
    assert_eq!(editing.selected(), None);
    editing.shortcut(&shortcuts().select_previous_char);

    editing.tab();
    assert!(!editing.widget().is_focused);
    assert_eq!(editing.selected(), None);
    editing.tab();
    assert_eq!(editing.focused(), EDITED);
    assert!(editing.widget().is_focused);
    assert_eq!(editing.selected().as_deref(), Some("abc"));
    assert_eq!(editing.edits(), [""; 0]);
}

#[test]
fn cursor_is_drawn_while_editable_text_has_focus() {
    // There is nothing but the cursor to draw.
    let mut host = Host::new("");
    host.is_multiline = false;
    let mut editing = Editing::new(host);
    let focused_at_start = editing.draw();
    // The other text has the focus.
    editing.tab();
    let other = editing.draw();
    assert_ne!(focused_at_start.data(), other.data());
    // An empty text has no selection to hide the cursor.
    editing.tab();
    assert_eq!(editing.draw().data(), focused_at_start.data());

    editing.change_host(|host| host.is_editable = false);
    assert_eq!(editing.draw().data(), other.data());
    editing.change_host(|host| host.is_editable = true);
    assert_ne!(editing.draw().data(), other.data());
}

#[test]
fn input_method_area_is_below_cursor_of_focused_editable_text() {
    let mut editing = Editing::new(Host::new("ab").single_line());
    let window = editing.window;
    // The window is not drawn yet.
    assert_eq!(editing.app.ui().ime_cursor_area(window), None);
    editing.draw();
    let area = editing.app.ui().ime_cursor_area(window).unwrap();
    let id = editing.app.ui().find(&key_path(EDITED)).unwrap();
    let rect = editing.app.ui().rect_in_window(id).unwrap().unwrap();
    // It's under the only line, where the text ends.
    let line_height = area.top_left().y() - rect.top_left().y();
    assert!((line_height - rect.size().y()).to_i32().abs() <= 1);
    let text_width = area.top_left().x() - rect.top_left().x();
    // The widget is wider by the width of the cursor and by the rounding.
    assert!((text_width - rect.size().x()).to_i32().abs() <= 2);
    assert_eq!(area.size(), rect.size());

    editing.shortcut(&shortcuts().move_to_start_of_line);
    editing.draw();
    let area = editing.app.ui().ime_cursor_area(window).unwrap();
    assert_eq!(area.top_left().x(), rect.top_left().x());

    // The other text is not editable.
    editing.tab();
    editing.draw();
    assert_eq!(editing.app.ui().ime_cursor_area(window), None);
}

// Cursor blinking.

/// Returns an empty text that has the focus, and the images of its window
/// with the cursor and without it.
fn blinking_text() -> (Editing, Pixmap, Pixmap) {
    // There is nothing but the cursor to draw.
    let mut editing = Editing::new(Host::new("").single_line());
    let with_cursor = editing.draw();
    editing.tab();
    let without_cursor = editing.draw();
    editing.tab();
    assert_ne!(with_cursor.data(), without_cursor.data());
    assert_eq!(editing.draw().data(), with_cursor.data());
    (editing, with_cursor, without_cursor)
}

const TICK: Duration = Duration::from_millis(1);

#[test]
fn cursor_blinks_while_editable_text_has_focus() {
    let (mut editing, with_cursor, without_cursor) = blinking_text();
    editing.advance(CURSOR_BLINK_INTERVAL - TICK);
    assert_eq!(editing.draw().data(), with_cursor.data());
    editing.advance(TICK);
    assert_eq!(editing.draw().data(), without_cursor.data());
    editing.advance(CURSOR_BLINK_INTERVAL - TICK);
    assert_eq!(editing.draw().data(), without_cursor.data());
    editing.advance(TICK);
    assert_eq!(editing.draw().data(), with_cursor.data());
    editing.advance(CURSOR_BLINK_INTERVAL);
    assert_eq!(editing.draw().data(), without_cursor.data());
    // Nothing else is changed by the blinking.
    assert_eq!(editing.edits(), [""; 0]);
    assert_eq!(editing.focused(), EDITED);
}

#[test]
fn input_shows_cursor_and_restarts_blinking() {
    type Input = fn(&mut Editing);
    let actions: [(&str, Input); 4] = [
        ("key", |editing| {
            editing.shortcut(&shortcuts().move_to_start_of_line)
        }),
        ("typing", |editing| editing.type_text("a")),
        ("input method", |editing| {
            editing.ime(Ime::Commit("b".into()))
        }),
        ("mouse", |editing| {
            editing.move_mouse_to(0, 0);
            editing.mouse_press();
            editing.mouse_release();
        }),
    ];
    for (name, action) in actions {
        let (mut editing, _, _) = blinking_text();
        editing.advance(CURSOR_BLINK_INTERVAL);
        assert!(editing.widget().is_cursor_blinked_out, "{name}");
        editing.advance(CURSOR_BLINK_INTERVAL / 2);
        action(&mut editing);
        assert!(!editing.widget().is_cursor_blinked_out, "{name}");
        // The interval is counted from the input.
        editing.advance(CURSOR_BLINK_INTERVAL - TICK);
        assert!(!editing.widget().is_cursor_blinked_out, "{name}");
        editing.advance(TICK);
        assert!(editing.widget().is_cursor_blinked_out, "{name}");
    }
}

#[test]
fn key_release_does_not_restart_blinking() {
    let (mut editing, _, _) = blinking_text();
    editing.advance(CURSOR_BLINK_INTERVAL);
    let release = key_input(KeyCode::Char('a'), ElementState::Released);
    assert!(editing.press(release));
    assert!(editing.widget().is_cursor_blinked_out);
}

#[test]
fn cursor_does_not_blink_without_focus() {
    let (mut editing, with_cursor, without_cursor) = blinking_text();
    editing.advance(CURSOR_BLINK_INTERVAL);
    // The other text has the focus.
    editing.tab();
    assert_eq!(editing.app.next_timer_deadline(), None);
    for _ in 0..3 {
        editing.advance(CURSOR_BLINK_INTERVAL);
        assert_eq!(editing.draw().data(), without_cursor.data());
    }

    // The cursor is shown as soon as the focus returns.
    editing.tab();
    assert_eq!(editing.draw().data(), with_cursor.data());
    editing.advance(CURSOR_BLINK_INTERVAL - TICK);
    assert_eq!(editing.draw().data(), with_cursor.data());
    editing.advance(TICK);
    assert_eq!(editing.draw().data(), without_cursor.data());
}

#[test]
fn cursor_blinks_only_while_text_is_editable() {
    let (mut editing, with_cursor, without_cursor) = blinking_text();
    editing.change_host(|host| host.is_editable = false);
    assert!(editing.widget().is_focused);
    assert_eq!(editing.app.next_timer_deadline(), None);
    for _ in 0..3 {
        editing.advance(CURSOR_BLINK_INTERVAL);
        assert_eq!(editing.draw().data(), without_cursor.data());
    }

    editing.change_host(|host| host.is_editable = true);
    assert_eq!(editing.draw().data(), with_cursor.data());
    editing.advance(CURSOR_BLINK_INTERVAL);
    assert_eq!(editing.draw().data(), without_cursor.data());
    // The cursor is shown again if the text becomes editable in the hidden phase.
    editing.change_host(|host| host.is_editable = false);
    editing.change_host(|host| host.is_editable = true);
    assert_eq!(editing.draw().data(), with_cursor.data());
}

#[test]
fn text_that_is_not_editable_has_no_timer() {
    let mut host = Host::new("abc");
    host.is_editable = false;
    let mut editing = Editing::new(host);
    assert!(editing.widget().is_focused);
    assert_eq!(editing.app.next_timer_deadline(), None);
    editing.tab();
    editing.tab();
    assert_eq!(editing.app.next_timer_deadline(), None);
}

// Mouse.

#[test]
fn press_puts_cursor_at_pointer() {
    let mut editing = Editing::new(Host::new("abcd\nef"));
    assert_eq!(editing.cursor(), (1, 2));
    editing.move_mouse_to(0, 1);
    // Moving the pointer does nothing while the button is not held.
    assert_eq!(editing.cursor(), (1, 2));
    editing.mouse_press();
    assert_eq!(editing.cursor(), (0, 1));
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.mouse_grabber().as_deref(), Some(EDITED));
    editing.mouse_release();
    assert_eq!(editing.mouse_grabber(), None);
    assert_eq!(editing.cursor(), (0, 1));

    editing.move_mouse_to(1, 2);
    editing.single_click();
    assert_eq!(editing.cursor(), (1, 2));
    editing.move_mouse_to(0, 4);
    editing.single_click();
    assert_eq!(editing.cursor(), (0, 4));
    assert_eq!(editing.selected(), None);

    // The text is typed at the cursor.
    editing.type_text("x");
    assert_eq!(editing.text(), "abcdx\nef");
    assert_eq!(editing.edits(), ["abcdx\nef"]);
}

#[test]
fn moving_pointer_with_held_button_selects_text() {
    let mut editing = Editing::new(Host::new("abcd\nef"));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.move_mouse_to(0, 3);
    assert_eq!(editing.selected().as_deref(), Some("bc"));
    assert_eq!(editing.cursor(), (0, 3));
    editing.move_mouse_to(1, 1);
    assert_eq!(editing.selected().as_deref(), Some("bcd\ne"));
    // The selection can end before the place where it has started.
    editing.move_mouse_to(0, 0);
    assert_eq!(editing.selected().as_deref(), Some("a"));
    editing.move_mouse_to(0, 2);
    editing.mouse_release();
    assert_eq!(editing.selected().as_deref(), Some("b"));

    // The selection stays when the button is released.
    editing.move_mouse_to(0, 4);
    assert_eq!(editing.selected().as_deref(), Some("b"));
    assert_eq!(editing.edits(), [""; 0]);
    editing.type_text("x");
    assert_eq!(editing.text(), "axcd\nef");

    // A press removes the selection.
    editing.shortcut(&shortcuts().select_all);
    editing.single_click();
    assert_eq!(editing.selected(), None);
}

#[test]
fn other_mouse_buttons_are_consumed_and_do_nothing() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.mouse_button(ElementState::Pressed, MouseButton::Right);
    assert_eq!(editing.mouse_grabber().as_deref(), Some(EDITED));
    editing.move_mouse_to(0, 3);
    editing.mouse_button(ElementState::Released, MouseButton::Right);
    assert_eq!(editing.cursor(), (0, 4));
    assert_eq!(editing.selected(), None);

    // Releasing another button doesn't stop the selection with the left button.
    editing.mouse_press();
    editing.mouse_button(ElementState::Pressed, MouseButton::Right);
    editing.mouse_button(ElementState::Released, MouseButton::Right);
    editing.move_mouse_to(0, 1);
    assert_eq!(editing.selected().as_deref(), Some("bc"));
    editing.mouse_release();
}

#[test]
fn press_with_shift_selects_from_cursor_to_pointer() {
    let mut editing = Editing::new(Host::new("abcd"));
    let window = editing.window;
    let set_modifiers = |editing: &mut Editing, modifiers| {
        editing.app.modifiers_changed(window, modifiers).unwrap();
    };
    set_modifiers(&mut editing, ModifiersState::SHIFT);
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.mouse_release();
    assert_eq!(editing.selected().as_deref(), Some("bcd"));
    // The selection keeps its start.
    editing.move_mouse_to(0, 3);
    editing.single_click();
    assert_eq!(editing.selected().as_deref(), Some("d"));

    set_modifiers(&mut editing, ModifiersState::empty());
    editing.single_click();
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.cursor(), (0, 3));
}

#[test]
fn press_puts_cursor_at_pointer_in_text_with_padding_and_border() {
    let mut editing = Editing::new(Host::new("one two\nthree"));
    let css = "Text { padding: 9px 23px; border: 2px solid #000000 }";
    editing.app.system_mut().add_css(css).unwrap();
    editing.app.process_events().unwrap();
    for (line, index) in [(0, 2), (1, 4), (0, 6)] {
        editing.move_mouse_to(line, index);
        editing.mouse_press();
        editing.mouse_release();
        assert_eq!(editing.cursor(), (line, index));
    }
    // The pointer selects up to the place where it is.
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.move_mouse_to(0, 5);
    editing.mouse_release();
    assert_eq!(editing.selected().as_deref(), Some("ne t"));
}

#[test]
fn double_click_selects_word_and_triple_click_selects_line() {
    let mut editing = Editing::new(Host::new("ab cd ef\ngh"));
    editing.move_mouse_to(0, 4);
    editing.mouse_press();
    editing.mouse_release();
    assert_eq!(editing.selected(), None);
    editing.mouse_press();
    assert_eq!(editing.selected().as_deref(), Some("cd"));
    // Whole words are selected while the button is held.
    editing.move_mouse_to(0, 7);
    assert_eq!(editing.selected().as_deref(), Some("cd ef"));
    editing.move_mouse_to(0, 4);
    editing.mouse_release();
    assert_eq!(editing.selected().as_deref(), Some("cd"));

    editing.mouse_press();
    editing.mouse_release();
    assert_eq!(editing.selected().as_deref(), Some("ab cd ef"));
    // The fourth press is a single click again.
    editing.mouse_press();
    editing.mouse_release();
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.cursor(), (0, 4));
    assert_eq!(editing.edits(), [""; 0]);
}

#[test]
fn press_gives_focus_without_selecting_text() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.tab();
    assert_eq!(editing.focused(), ".0.z");
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    assert_eq!(editing.focused(), EDITED);
    assert!(editing.widget().is_focused);
    assert_eq!(editing.selected(), None);
    // The text is selected with the same press.
    editing.move_mouse_to(0, 2);
    assert_eq!(editing.selected().as_deref(), Some("b"));
    editing.mouse_release();
}

#[test]
fn text_that_is_not_editable_ignores_mouse() {
    let mut host = Host::new("abcd");
    host.is_editable = false;
    let mut editing = Editing::new(host);
    assert_eq!(editing.cursor(), (0, 0));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    // The press is not consumed.
    assert_eq!(editing.mouse_grabber(), None);
    editing.move_mouse_to(0, 3);
    editing.mouse_release();
    assert_eq!(editing.cursor(), (0, 0));
    assert_eq!(editing.selected(), None);
}

#[test]
fn text_that_stops_being_editable_is_not_selected_with_held_button() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.change_host(|host| host.is_editable = false);
    editing.move_mouse_to(0, 3);
    assert_eq!(editing.selected(), None);
    editing.mouse_release();
}

#[test]
fn selecting_with_mouse_stops_when_window_loses_focus() {
    let mut editing = Editing::new(Host::new("abcd"));
    let window = editing.window;
    editing.app.window_focus_changed(window, true).unwrap();
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    // The release of the button is not reported to the window.
    editing.app.window_focus_changed(window, false).unwrap();
    assert_eq!(editing.mouse_grabber(), None);
    editing.move_mouse_to(0, 3);
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.cursor(), (0, 1));
}

#[test]
fn selecting_with_mouse_stops_when_focus_is_lost() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.tab();
    assert_eq!(editing.focused(), ".0.z");
    editing.move_mouse_to(0, 3);
    assert_eq!(editing.selected(), None);
    editing.mouse_release();
}

#[test]
fn composed_text_is_underlined() {
    let mut editing = Editing::new(Host::new("ab\ncd"));
    let underlines = |editing: &mut Editing| {
        editing.draw();
        let editor = editing.widget().editor.as_ref().unwrap().lock();
        editor.with_buffer(|buffer| preedit_underlines(buffer, cosmic_text::Color::rgb(0, 0, 0)))
    };
    assert_eq!(underlines(&mut editing), []);

    // The cursor is at the end of the second line.
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    let found = underlines(&mut editing);
    let [underline] = found[..] else {
        panic!("unexpected underlines: {found:?}");
    };
    let editor = editing.widget().editor.as_ref().unwrap().lock();
    let (baseline, bottom, start, end) = editor.with_buffer(|buffer| {
        let run = buffer.layout_runs().nth(1).unwrap();
        (
            run.line_y,
            run.line_top + run.line_height,
            run.glyphs[2].x,
            run.glyphs[3].x + run.glyphs[3].w,
        )
    });
    drop(editor);
    // One line under both glyphs of the composed text, between the baseline
    // and the bottom of the second line.
    assert_eq!(underline.x, start.floor() as i32);
    assert_eq!(underline.x + underline.width as i32, end.ceil() as i32);
    assert!(underline.y as f32 >= baseline, "{underline:?} {baseline}");
    assert!(
        (underline.y + underline.height as i32) as f32 <= bottom,
        "{underline:?} {bottom}"
    );
    assert_eq!(underline.height, 1);

    // It's drawn with the color of the composed text.
    let pixmap = editing.draw();
    let id = editing.app.ui().find(&key_path(EDITED)).unwrap();
    let rect = editing.app.ui().rect_in_window(id).unwrap().unwrap();
    let container = editing.app.ui().common_style(id).unwrap();
    let origin = rect.top_left() + content_rect(container, rect.size()).top_left();
    let x = (origin.x().to_i32() + underline.x) as u32;
    let y = (origin.y().to_i32() + underline.y) as u32;
    let color = underline.color;
    assert_eq!(
        pixel(&pixmap, x + 1, y),
        [color.r(), color.g(), color.b(), color.a()]
    );

    editing.ime(Ime::Preedit(String::new(), None));
    assert_eq!(underlines(&mut editing), []);
}

#[test]
fn press_outside_of_composed_text_commits_it() {
    let mut editing = Editing::new(Host::new("ab"));
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    assert_eq!(editing.first_line(), "abka");
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    assert_eq!(editing.text(), "abka");
    assert_eq!(editing.value(), "abka");
    assert_eq!(editing.edits(), ["abka"]);
    assert_eq!(editing.cursor(), (0, 1));
    // The input method of the window must discard its text.
    assert!(editing.app.ui_mut().take_ime_reset_request(editing.window));
    editing.move_mouse_to(0, 3);
    assert_eq!(editing.selected().as_deref(), Some("bk"));
    editing.mouse_release();
}

#[test]
fn press_on_composed_text_does_nothing() {
    let mut editing = Editing::new(Host::new("ab"));
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    let cursor = editing.cursor();
    editing.move_mouse_to(0, 3);
    editing.mouse_press();
    // The press is still consumed.
    assert_eq!(editing.mouse_grabber().as_deref(), Some(EDITED));
    editing.move_mouse_to(0, 0);
    editing.mouse_release();
    assert_eq!(editing.first_line(), "abka");
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.cursor(), cursor);
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.edits(), [""; 0]);
    assert!(!editing.app.ui_mut().take_ime_reset_request(editing.window));
}

#[traced_test]
#[test]
fn pointer_has_text_shape_over_editable_text_only() {
    let mut editing = Editing::new(Host::new("ab"));
    assert_eq!(editing.widget().cursor_icon(), Some(CursorIcon::Text));
    editing.move_mouse_to(0, 1);
    assert_eq!(
        editing.app.ui().cursor_icon(editing.window),
        CursorIcon::Text
    );

    let mut host = Host::new("ab");
    host.is_editable = false;
    let mut editing = Editing::new(host);
    assert_eq!(editing.widget().cursor_icon(), None);
    editing.move_mouse_to(0, 1);
    assert_eq!(
        editing.app.ui().cursor_icon(editing.window),
        CursorIcon::Default
    );
}

#[test]
fn mouse_cannot_be_used_without_fonts() {
    let mut editing = Editing::with_fonts(Host::new("ab"), false);
    let id = editing.app.ui().find(&key_path(EDITED)).unwrap();
    let (tree, system) = editing.app.ui_and_system_mut();
    let text = tree.widget_mut(id).unwrap().downcast_mut::<Text>().unwrap();
    let press = mouse_input_event(ElementState::Pressed);
    let error = text
        .mouse_input(Event::new(press, system, WidgetId::for_tests(0)))
        .unwrap_err();
    assert_eq!(error.to_string(), "no fonts are loaded");
    assert!(!text.is_selecting_with_mouse);
    // A release is consumed as usual.
    let release = mouse_input_event(ElementState::Released);
    assert!(
        text.mouse_input(Event::new(release, system, WidgetId::for_tests(0)))
            .unwrap()
    );
}

// Primary selection.

#[test]
fn text_selected_with_mouse_becomes_primary_selection() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    assert_eq!(editing.primary_selection(), None);
    editing.move_mouse_to(0, 3);
    // It's updated when the button is released.
    assert_eq!(editing.primary_selection(), None);
    editing.mouse_release();
    assert_eq!(editing.primary_selection().as_deref(), Some("bc"));

    // Removing the selection keeps it.
    editing.single_click();
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.primary_selection().as_deref(), Some("bc"));

    // A word selected with a double click.
    editing.move_mouse_to(0, 1);
    editing.single_click();
    editing.mouse_press();
    assert_eq!(editing.primary_selection().as_deref(), Some("abcd"));
    editing.mouse_release();
    // The clipboard is not used.
    assert!(editing.app.system_mut().clipboard_text().is_err());
}

#[test]
fn text_selected_with_shift_and_press_becomes_primary_selection() {
    let mut editing = Editing::new(Host::new("abcd"));
    let window = editing.window;
    let shift = ModifiersState::SHIFT;
    editing.app.modifiers_changed(window, shift).unwrap();
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    assert_eq!(editing.primary_selection().as_deref(), Some("bcd"));
    editing.mouse_release();
}

#[test]
fn text_selected_with_keys_becomes_primary_selection() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.shortcut(&shortcuts().select_previous_char);
    assert_eq!(editing.primary_selection().as_deref(), Some("d"));
    editing.shortcut(&shortcuts().select_previous_char);
    assert_eq!(editing.primary_selection().as_deref(), Some("cd"));
    editing.shortcut(&shortcuts().move_to_start_of_line);
    assert_eq!(editing.primary_selection().as_deref(), Some("cd"));
    // The same text that is selected again replaces what another
    // application has selected in the meantime.
    editing.set_primary_selection("other");
    editing.shortcut(&shortcuts().move_to_end_of_line);
    editing.shortcut(&shortcuts().select_previous_word);
    assert_eq!(editing.selected().as_deref(), Some("abcd"));
    editing.shortcut(&shortcuts().deselect);
    editing.shortcut(&shortcuts().select_all);
    assert_eq!(editing.primary_selection().as_deref(), Some("abcd"));
}

#[test]
fn middle_press_pastes_primary_selection_at_pointer() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.set_primary_selection("XY");
    editing.move_mouse_to(0, 1);
    editing.mouse_button(ElementState::Pressed, MouseButton::Middle);
    assert_eq!(editing.text(), "aXYbcd");
    assert_eq!(editing.value(), "aXYbcd");
    assert_eq!(editing.edits(), ["aXYbcd"]);
    assert_eq!(editing.cursor(), (0, 3));
    assert_eq!(editing.mouse_grabber().as_deref(), Some(EDITED));
    // The text is not selected with the middle button.
    editing.move_mouse_to(0, 5);
    editing.mouse_button(ElementState::Released, MouseButton::Middle);
    assert_eq!(editing.selected(), None);
    assert_eq!(editing.primary_selection().as_deref(), Some("XY"));

    // The second press of two is not a double click: no word is selected.
    editing.middle_click();
    editing.move_mouse_to(0, 5);
    editing.middle_click();
    assert_eq!(editing.text(), "aXYbcXYXYd");
    assert_eq!(editing.edits(), ["aXYbcXYd", "aXYbcXYXYd"]);
}

#[test]
fn middle_press_pastes_text_selected_in_same_widget() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.mouse_press();
    editing.move_mouse_to(0, 3);
    editing.mouse_release();
    editing.move_mouse_to(0, 4);
    editing.middle_click();
    assert_eq!(editing.text(), "abcdbc");
    assert_eq!(editing.selected(), None);
}

#[test]
fn middle_press_with_shift_does_not_select() {
    let mut editing = Editing::new(Host::new("abcd"));
    let window = editing.window;
    editing.set_primary_selection("X");
    let shift = ModifiersState::SHIFT;
    editing.app.modifiers_changed(window, shift).unwrap();
    editing.move_mouse_to(0, 1);
    editing.middle_click();
    assert_eq!(editing.text(), "aXbcd");
}

#[test]
fn line_breaks_of_primary_selection_are_replaced_in_single_line_text() {
    let mut editing = Editing::new(Host::new("ab").single_line());
    editing.set_primary_selection("x\ny");
    editing.move_mouse_to(0, 1);
    editing.middle_click();
    assert_eq!(editing.text(), "ax yb");
}

#[traced_test]
#[test]
fn middle_press_without_primary_selection_moves_cursor() {
    let mut editing = Editing::new(Host::new("abcd"));
    editing.move_mouse_to(0, 1);
    editing.middle_click();
    assert!(logs_contain(
        "failed to paste the primary selection: the primary selection is empty"
    ));
    assert_eq!(editing.text(), "abcd");
    assert_eq!(editing.cursor(), (0, 1));
    assert_eq!(editing.edits(), [""; 0]);
}

#[test]
fn middle_press_on_composed_text_does_nothing() {
    let mut editing = Editing::new(Host::new("ab"));
    editing.set_primary_selection("X");
    editing.ime(Ime::Preedit("ka".into(), Some((2, 2))));
    editing.move_mouse_to(0, 3);
    editing.middle_click();
    assert_eq!(editing.first_line(), "abka");
    assert_eq!(editing.text(), "ab");
    assert_eq!(editing.edits(), [""; 0]);

    // A press outside of it commits it and pastes.
    editing.move_mouse_to(0, 0);
    editing.middle_click();
    assert_eq!(editing.text(), "Xabka");
    assert_eq!(editing.edits(), ["abka", "Xabka"]);
}

#[test]
fn text_that_is_not_editable_ignores_middle_press() {
    let mut host = Host::new("abcd");
    host.is_editable = false;
    let mut editing = Editing::new(host);
    editing.set_primary_selection("X");
    editing.move_mouse_to(0, 1);
    editing.middle_click();
    assert_eq!(editing.text(), "abcd");
    assert_eq!(editing.mouse_grabber(), None);
}

// Owner of the text.

/// Builds an editable text that keeps its content itself and another one
/// bound to `bound`.
#[derive(Debug, Clone, Default, Widget)]
struct Owner {
    bound: String,
    changes: Vec<String>,
    requests: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Owner {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let own = Text::new()
            .with_editable(true)
            .with_focusable(true)
            .on_text_changed(ctx, |this: &mut Self, event| {
                this.changes.push(event.into_data());
                Ok(())
            })
            .on_text_change_requested(ctx, |this: &mut Self, event| {
                this.requests.push(event.into_data());
                Ok(())
            });
        let bound = Text::new()
            .bind_text(ctx, bind!(self.bound))
            .with_editable(true)
            .with_focusable(true);
        Ok(Window::new("window")
            .with_child("bound", bound.arc())?
            .with_child("own", own.arc())?
            .arc()
            .into())
    }
}

fn press_in(app: &mut App, path: &str, char: char) {
    app.keyboard_input(&key_path(path), char_key(char)).unwrap();
}

/// Returns `text` of a widget. Checks that it's also the text it shows.
fn shown_text(app: &App, path: &str) -> String {
    let text = app.ui().widget_at::<Text>(&key_path(path)).unwrap();
    let editor = text.editor.as_ref().unwrap().lock();
    assert_eq!(editor.with_buffer(text_without_preedit), text.text());
    text.text().into()
}

fn width(app: &mut App, path: &str) -> i32 {
    let id = app.ui().find(&key_path(path)).unwrap();
    let (ui, system) = app.ui_and_system_mut();
    let size = measure_text(ui, system, id, None).unwrap();
    size.x().to_i32()
}

fn owner(app: &App) -> &Owner {
    app.ui().widget_at::<Owner>(&key_path("root")).unwrap()
}

#[test]
fn unspecified_text_is_changed_by_user() {
    let mut app = test_app_with_font(Owner::new());
    let path = ".0.own";
    assert_eq!(shown_text(&app, path), "");
    press_in(&mut app, path, 'a');
    let old_width = width(&mut app, path);
    press_in(&mut app, path, 'b');
    assert_eq!(shown_text(&app, path), "ab");
    assert!(width(&mut app, path) > old_width);
    assert_eq!(owner(&app).changes, ["a", "ab"]);
    assert!(owner(&app).requests.is_empty());
}

#[test]
fn text_is_bound() {
    let mut app = test_app_with_font(Owner {
        bound: "a".into(),
        ..Owner::default()
    });
    let path = ".0.bound";
    assert_eq!(shown_text(&app, path), "a");
    // The cursor is at the start of the text that the widget was created with.
    press_in(&mut app, path, 'b');
    press_in(&mut app, path, 'c');
    assert_eq!(owner(&app).bound, "bca");
    assert_eq!(shown_text(&app, path), "bca");
}

// Showing the cursor.

/// Contains an editable `Text` (`text`), whose text is not specified, and records
/// the rects it's asked to show. They are in its coordinates, which are
/// the coordinates of the text.
#[derive(Debug, Clone, Default, Widget)]
#[provide_extensions(WidgetWithScrollRequests)]
struct Viewer {
    /// Makes the text not editable.
    read_only: Property<bool>,
    requests: Arc<Mutex<Vec<Rect>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Viewer {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_editable(!self.read_only())
            .with_focusable(true);
        BuildOutput::new().with_child("text", text.arc())
    }
}

impl WidgetWithScrollRequests for Viewer {
    fn scroll_to_rect(&mut self, event: Event<'_, Rect>) -> anyhow::Result<()> {
        self.requests.lock().unwrap().push(*event.data());
        Ok(())
    }
}

const VIEWED: &str = ".v.text";

/// Creates an application with a font and a stylesheet whose root widget is a `Window`
/// that contains a `Viewer` at `.v` and another focusable `Text` after it.
/// The text of the `Viewer` has the focus.
fn viewer_app(viewer: Viewer, css: &str) -> App {
    let other = Text::new().with_text("other").with_focusable(true);
    let window = Window::new("window")
        .with_child("v", viewer.arc())
        .unwrap()
        .with_child("z", other.arc())
        .unwrap();
    test_app_builder(window)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

/// The rects that the `Viewer` has been asked to show since the previous call.
fn take_requests(app: &App) -> Vec<Rect> {
    let viewer = app.ui().widget_at::<Viewer>(&key_path(".v")).unwrap();
    mem::take(&mut *viewer.requests.lock().unwrap())
}

fn viewed(app: &App) -> &Text {
    app.ui().widget_at::<Text>(&key_path(VIEWED)).unwrap()
}

/// The area of the cursor of the text of the `Viewer`, as the text is laid out now.
fn cursor_rect(app: &App) -> Rect {
    let editor = viewed(app).editor.as_ref().unwrap().lock();
    let (x, y) = editor.cursor_position().unwrap();
    let line_height = editor.with_buffer(|buffer| buffer.metrics().line_height);
    Rect::from_xywh(x.ppx(), y.ppx(), 1.ppx(), (line_height as i32).ppx())
}

/// Sends a key to the text of the `Viewer`, which must consume it.
fn press_viewed(app: &mut App, input: KeyboardInput) {
    assert!(app.keyboard_input(&key_path(VIEWED), input).unwrap());
}

fn type_viewed(app: &mut App, text: &str) {
    for char in text.chars() {
        let key = if char == ' ' {
            KeyCode::Space
        } else {
            KeyCode::Char(char)
        };
        press_viewed(app, key_input(key, ElementState::Pressed));
    }
}

#[test]
fn focused_editable_text_asks_to_show_its_cursor() {
    let mut app = viewer_app(Viewer::new(), "");
    // The text has received the focus. Its cursor is at the start.
    let start = cursor_rect(&app);
    assert_eq!(start.top_left(), Point::default());
    assert!(start.size_y() > 0.ppx());
    assert_eq!(take_requests(&app), [start]);

    type_viewed(&mut app, "ab");
    let requests = take_requests(&app);
    assert_eq!(requests.len(), 2);
    assert!(requests[0].left() > 0.ppx(), "{requests:?}");
    assert!(requests[1].left() > requests[0].left(), "{requests:?}");
    assert_eq!(requests[1], cursor_rect(&app));
    assert_eq!(requests[1].size(), start.size());
}

#[test]
fn cursor_that_stays_is_not_shown_again() {
    let mut app = viewer_app(Viewer::new(), "");
    type_viewed(&mut app, "ab");
    take_requests(&app);
    // The text is arranged again when its cursor blinks and when another part of it
    // is shown.
    advance_time(&mut app, CURSOR_BLINK_INTERVAL);
    assert!(viewed(&app).is_cursor_blinked_out);
    let root = app.ui().root();
    let size = Size::new(5.ppx(), 5.ppx());
    app.resized(root, Some(size)).unwrap();
    app.process_events().unwrap();
    let text = app.ui().find(&key_path(VIEWED)).unwrap();
    let geometry = app.ui().geometry(text).unwrap().unwrap();
    assert_ne!(geometry.clip, geometry.rect());
    assert_eq!(take_requests(&app), []);
}

#[test]
fn cursor_is_shown_again_when_user_does_something_with_text() {
    let mut app = viewer_app(Viewer::new(), "");
    type_viewed(&mut app, "ab");
    take_requests(&app);
    // The cursor is already at the end of the line.
    press_viewed(&mut app, shortcut_press(&shortcuts().move_to_end_of_line));
    assert_eq!(take_requests(&app), [cursor_rect(&app)]);
}

#[test]
fn text_without_focus_does_not_ask_to_show_its_cursor() {
    let mut app = viewer_app(Viewer::new(), "");
    type_viewed(&mut app, "ab");
    take_requests(&app);
    let root = app.ui().root();
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    app.window_keyboard_input(root, tab).unwrap();
    assert!(!viewed(&app).is_focused);
    assert_eq!(take_requests(&app), []);
}

#[test]
fn text_that_is_not_editable_does_not_ask_to_show_its_cursor() {
    let app = viewer_app(Viewer::new().with_read_only(true), "");
    assert!(viewed(&app).is_focused);
    assert_eq!(take_requests(&app), []);
}

#[test]
fn cursor_is_shown_again_when_text_is_wrapped_differently() {
    let mut app = viewer_app(Viewer::new(), "");
    type_viewed(&mut app, "hello world hello world");
    let wide = take_requests(&app).pop().unwrap();
    assert_eq!(wide.top(), 0.ppx());

    // Nothing is done with the text, but its cursor is on another line now.
    app.system_mut().add_css("Text { width: 60px }").unwrap();
    app.process_events().unwrap();
    let requests = take_requests(&app);
    assert_eq!(requests, [cursor_rect(&app)]);
    assert!(requests[0].top() > 0.ppx(), "{requests:?}");
    assert!(requests[0].left() < wide.left(), "{requests:?}");
}

#[test]
fn text_is_not_scrolled_inside_widget() {
    // The widget is lower than two lines.
    let mut app = viewer_app(Viewer::new(), "Text { height: 20px }");
    for line in ["a", "b", "c"] {
        type_viewed(&mut app, line);
        press_viewed(
            &mut app,
            shortcut_press(&shortcuts().insert_paragraph_separator),
        );
    }
    let state = |app: &App| {
        let editor = viewed(app).editor.as_ref().unwrap().lock();
        let first_line = editor.with_buffer(|buffer| {
            let run = buffer.layout_runs().next().unwrap();
            (run.line_i, run.line_top)
        });
        (
            editor.cursor().line,
            editor.with_buffer(|buffer| buffer.scroll()),
            first_line,
        )
    };
    // The cursor is below the widget, and the first line is still at its top.
    let expected = (3, Scroll::default(), (0, 0.0));
    assert_eq!(state(&app), expected);
    let root = app.ui().root();
    let mut pixmap = Pixmap::new(200, 100).unwrap();
    app.draw_window(root, &mut pixmap).unwrap();
    assert_eq!(state(&app), expected);
}

#[test]
fn end_of_selection_that_follows_pointer_is_shown() {
    let mut app = viewer_app(Viewer::new(), "");
    type_viewed(&mut app, "hello world");
    take_requests(&app);
    let root = app.ui().root();
    let text = app.ui().find(&key_path(VIEWED)).unwrap();
    let rect = app.ui().rect_in_window(text).unwrap().unwrap();
    let middle = rect.top() + rect.size_y() / 2;
    let move_to = |app: &mut App, x: PhysicalPixels| {
        let pos = Point::new(x, middle);
        app.cursor_moved(root, DeviceId::dummy(), pos).unwrap();
    };

    // The pointer is at the end of the text, where the cursor is.
    move_to(&mut app, rect.right() - 1.ppx());
    app.mouse_input(
        root,
        DeviceId::dummy(),
        ElementState::Pressed,
        MouseButton::Left,
    )
    .unwrap();
    let end = cursor_rect(&app);
    assert_eq!(take_requests(&app), [end]);

    move_to(&mut app, rect.left());
    assert_eq!(viewed(&app).selected_text().as_deref(), Some("hello world"));
    let start = cursor_rect(&app);
    assert_eq!(start.left(), 0.ppx());
    assert_eq!(take_requests(&app), [start]);

    // The pointer is moved along the line of the text: the cursor stays at the start.
    move_to(&mut app, rect.left() - 20.ppx());
    assert_eq!(take_requests(&app), [start]);
}

#[test]
fn wrap_is_a_property_that_only_matters_for_many_lines() {
    assert_eq!(Text::new().wrap(), Wrap::WordOrGlyph);
    assert_eq!(Text::new().effective_wrap(), Wrap::WordOrGlyph);
    let single = Text::new().with_multiline(false);
    assert_eq!(single.effective_wrap(), Wrap::None);
    assert_eq!(single.with_wrap(Wrap::Word).effective_wrap(), Wrap::None);

    let mut text = Text::new();
    let new = Text::new().with_wrap(Wrap::None);
    let flags = text.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!(text.wrap(), Wrap::None);
    assert_eq!(text.effective_wrap(), Wrap::None);
}

#[test]
fn selection_has_default_colors_without_selection_rule() {
    let mut style = InheritedStyle::default();
    let custom = Color::from_rgba8(1, 2, 3, 255);
    let colors = TextColors::new(&style);
    assert_eq!(colors.text, style.color);
    assert_eq!(colors.selected_text, Color::WHITE);
    assert_eq!(
        colors.selection_background,
        Color::from_rgba8(100, 100, 150, 255)
    );

    // A rule that only has a background keeps the color of the text.
    style.selection_background = Some(custom);
    let colors = TextColors::new(&style);
    assert_eq!(colors.selected_text, style.color);
    assert_eq!(colors.selection_background, custom);

    style.selection_background = None;
    style.selection_color = Some(custom);
    let colors = TextColors::new(&style);
    assert_eq!(colors.selected_text, custom);
    assert_eq!(colors.selection_background, Color::TRANSPARENT);
}
