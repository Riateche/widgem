use {
    super::*,
    crate::{
        declarative::{
            app::App,
            event::{Event, event_queue},
            input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
            render_context::RenderContext,
            style::Theme,
            system::System,
            test_widgets::{
                Proxy, new_tree, render_standalone, test_app_builder, test_font_path, test_pixmap,
            },
            tree::WidgetId,
            widget::{TypeMismatch, UpdateFlags, WidgetFlags},
            widgets::Image,
        },
        types::PpxSuffix,
    },
};

/// Creates an application with a font and a stylesheet whose root widget (a `Proxy`)
/// renders a `Text`. The `Text` is at `.0`.
fn app(text: &str, css: &str) -> App {
    test_app_builder(Proxy::new(Text::new(text).arc()))
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn text_id(app: &App) -> WidgetId {
    app.tree().find(&".0".parse().unwrap()).unwrap()
}

/// Size of the text of the application when it's wrapped at `width`.
fn size(app: &mut App, width: Option<i32>) -> (i32, i32) {
    let id = text_id(app);
    let (tree, system) = app.tree_and_system_mut();
    let size = tree
        .unrestricted_text_size(system, id, width.map(|width| width.ppx()))
        .unwrap();
    (size.x().to_i32(), size.y().to_i32())
}

/// Makes the root widget of the application render a `Text` with another text.
fn set_text(app: &mut App, text: &str) {
    let (tree, system) = app.tree_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = Text::new(text).arc();
    tree.expand(system, root).unwrap();
    tree.update_styles(system);
}

fn add_css(app: &mut App, css: &str) {
    app.system_mut().add_css(css).unwrap();
    app.update_styles();
}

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
    assert_eq!(text.update(&Image::new(test_pixmap())), Err(TypeMismatch));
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

#[test]
fn debug_omits_editor() {
    let mut tree = new_tree(Text::new("a").boxed());
    let root = tree.root();
    let persistent = format!("{:?}", tree.widget(root).unwrap());
    assert_eq!(persistent, format!("{:?}", Text::new("a")));
    assert!(persistent.starts_with("Text { text: \"a\", mouse_events: "));
    tree.update_styles();
    assert_eq!(format!("{:?}", tree.widget(root).unwrap()), persistent);
}

#[test]
fn rendered_value_cannot_be_measured() {
    let mut system = System::new();
    let error = Text::new("a")
        .unrestricted_text_size(system.font_system_mut(), None)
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
    let mut tree = new_tree(Text::new("").boxed());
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
    let (tree, system) = app.tree_and_system_mut();
    let style = tree.inherited_style(id).unwrap().clone();
    let size = tree
        .widget_mut(id)
        .unwrap()
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(system, &style, width.map(|width| width.ppx()))
        .unwrap();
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
    let mut tree = new_tree(Text::new("Hello").boxed());
    let root = tree.root();
    tree.update_styles();
    let style = tree.inherited_style(root).unwrap().clone();
    let error = tree
        .widget_mut(root)
        .unwrap()
        .as_widget_with_size_hint()
        .unwrap()
        .size_hint(&mut system, &style, None)
        .unwrap_err();
    assert_eq!(error.to_string(), "no fonts are loaded");
}

#[test]
fn text_cannot_be_measured_without_fonts() {
    let mut tree = new_tree(Text::new("Hello").boxed());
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
    let mut copy = app.tree().widget(id).unwrap().clone();
    let copy = copy.downcast_mut::<Text>().unwrap();
    let font_system = app.system_mut().font_system_mut();
    let size = copy.unrestricted_text_size(font_system, None).unwrap();
    assert_eq!((size.x().to_i32(), size.y().to_i32()), expected);
}
