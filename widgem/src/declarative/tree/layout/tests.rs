use {
    super::*,
    crate::{
        declarative::{
            app::App,
            style::{Theme, WidgetWithStyle},
            test_widgets::{Nest, Proxy, new_tree, test_app_builder, test_font_path},
            widget::{Widget, WidgetArc},
            widgets::{Image, Layout, Text, WidgetVec, Window},
        },
        types::PpxSuffix,
    },
    tracing_test::traced_test,
};

/// Sizes of the widgets created by `sized`.
const SIZES: &str = "
    .a { width: 30px; height: 10px }
    .b { width: 50px; height: 20px }
";

/// Creates an application with a font, without a theme, with `SIZES`
/// and the specified stylesheet.
fn app(root: impl Widget, css: &str) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(SIZES)
        .unwrap()
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

/// A widget whose size is specified by the rule for `class` in `SIZES`.
fn sized(class: &'static str) -> WidgetArc {
    Layout::new().with_class(class).arc()
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Layout {
    let mut layout = Layout::new();
    for (key, child) in children {
        layout = layout.with_child(key, child).unwrap();
    }
    layout
}

fn window(children: Vec<(&'static str, WidgetArc)>) -> Window {
    let mut window = Window::new("window");
    for (key, child) in children {
        window = window.with_child(key, child).unwrap();
    }
    window
}

fn id(app: &App, path: &str) -> WidgetId {
    app.tree().find(&path.parse().unwrap()).unwrap()
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx())
}

fn size(width: i32, height: i32) -> Size {
    Size::new(width.ppx(), height.ppx())
}

/// Sets the size of the window at `path` and updates the layout.
fn resize(app: &mut App, path: &str, width: i32, height: i32) {
    let id = id(app, path);
    app.set_window_size(id, Some(size(width, height))).unwrap();
}

fn hints(app: &mut App, path: &str, width: Option<i32>) -> SizeHints {
    let id = id(app, path);
    let (tree, system) = app.tree_and_system_mut();
    tree.size_hint(system, id, width.map(|width| width.ppx()))
        .unwrap()
}

/// Hints of a widget whose minimal size is its preferred size and that is not expanding.
fn fixed_hints(width: i32, height: i32) -> SizeHints {
    SizeHints {
        min: size(width, height),
        preferred: size(width, height),
        expanding_x: false,
        expanding_y: false,
    }
}

/// Adds a stylesheet to the application and updates the styles and the layout.
fn add_css(app: &mut App, css: &str) {
    app.system_mut().add_css(css).unwrap();
    app.update_styles();
    app.update_layout();
}

// Windows.

#[test]
fn window_has_preferred_size_until_its_size_is_set() {
    let mut app = app(window(vec![("a", sized("a")), ("b", sized("b"))]), "");
    let preferred = "\
        / 0,0 50x30\n\
        /.a 0,0 30x10\n\
        /.b 0,10 50x20\n";
    assert_eq!(app.tree().layout_dump(), preferred);

    // The content keeps its size.
    resize(&mut app, "/", 100, 80);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 100x80\n\
        /.a 0,0 30x10\n\
        /.b 0,10 50x20\n"
    );

    let root = app.tree().root();
    app.set_window_size(root, None).unwrap();
    assert_eq!(app.tree().layout_dump(), preferred);
}

#[test]
fn size_of_window_is_stored_until_layout_is_updated() {
    let mut app = app(window(vec![("a", sized("a"))]), "");
    let root = app.tree().root();
    app.tree_mut()
        .set_window_size(root, Some(size(70, 60)))
        .unwrap();
    assert_eq!(
        app.tree().geometry(root).unwrap().unwrap().size,
        size(30, 10)
    );
    app.update_layout();
    assert_eq!(
        app.tree().geometry(root).unwrap().unwrap().size,
        size(70, 60)
    );
}

#[test]
fn only_window_can_be_resized() {
    let mut app = app(window(vec![("a", sized("a"))]), "");
    let a = id(&app, "/.a");
    let error = app.set_window_size(a, Some(size(1, 1))).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} is not a Window"));
}

#[test]
fn nested_window_has_its_own_layout() {
    let nested = window(vec![("b", sized("b"))]).arc();
    let mut app = app(window(vec![("a", sized("a")), ("n", nested)]), "");
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 30x10\n\
        /.a 0,0 30x10\n\
        /.n 0,0 50x20\n\
        /.n.b 0,0 50x20\n"
    );
    let (root, a, n, b) = (
        id(&app, "/"),
        id(&app, "/.a"),
        id(&app, "/.n"),
        id(&app, "/.n.b"),
    );
    assert_eq!(app.tree().windows().collect::<Vec<_>>(), [root, n]);
    assert_eq!(app.tree().window_of(root).unwrap(), Some(root));
    assert_eq!(app.tree().window_of(a).unwrap(), Some(root));
    assert_eq!(app.tree().window_of(n).unwrap(), Some(n));
    assert_eq!(app.tree().window_of(b).unwrap(), Some(n));
    // The position is relative to the closest window.
    assert_eq!(
        app.tree().rect_in_window(b).unwrap(),
        Some(rect(0, 0, 50, 20))
    );
    // The outer window doesn't include the nested one.
    assert_eq!(hints(&mut app, "/", None), fixed_hints(30, 10));

    resize(&mut app, "/.n", 10, 15);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 30x10\n\
        /.a 0,0 30x10\n\
        /.n 0,0 10x15\n\
        /.n.b 0,0 50x20 (shown: 0,0 10x15)\n"
    );
}

#[test]
fn widgets_outside_windows_are_not_arranged() {
    let inner = window(vec![("b", sized("b"))]).arc();
    let mut app = app(layout(vec![("a", sized("a")), ("w", inner)]), "");
    assert_eq!(
        app.tree().layout_dump(),
        "\
        /.w 0,0 50x20\n\
        /.w.b 0,0 50x20\n"
    );
    let (root, a) = (id(&app, "/"), id(&app, "/.a"));
    assert_eq!(app.tree().window_of(root).unwrap(), None);
    assert_eq!(app.tree().window_of(a).unwrap(), None);
    assert_eq!(app.tree().geometry(root).unwrap(), None);
    assert_eq!(app.tree().geometry(a).unwrap(), None);
    assert_eq!(app.tree().rect_in_window(a).unwrap(), None);
    // They still have size hints.
    assert_eq!(hints(&mut app, "/.a", None), fixed_hints(30, 10));
    assert_eq!(hints(&mut app, "/", None), fixed_hints(30, 10));
}

#[test]
fn windows_are_tracked_when_widgets_are_added_and_removed() {
    let mut tree = new_tree(Layout::new().boxed());
    let root = tree.root();
    assert_eq!(tree.windows().count(), 0);
    let first = tree
        .add_child(root, "first", Window::new("first").boxed())
        .unwrap();
    let second = tree
        .add_child(root, "second", Window::new("second").boxed())
        .unwrap();
    let nested = tree
        .add_child(first, "nested", Window::new("nested").boxed())
        .unwrap();
    let inner = tree
        .add_child(nested, "inner", Layout::new().boxed())
        .unwrap();
    assert_eq!(tree.windows().collect::<Vec<_>>(), [first, second, nested]);
    assert_eq!(tree.window_of(inner).unwrap(), Some(nested));

    tree.remove_subtree(first).unwrap();
    assert_eq!(tree.windows().collect::<Vec<_>>(), [second]);
    tree.remove_subtree(second).unwrap();
    assert_eq!(tree.windows().count(), 0);
}

// Arrangement.

#[test]
fn expanding_widget_takes_extra_space() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".b { size-policy-x: expanding; size-policy-y: expanding }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 50x30\n\
        /.a 0,0 30x10\n\
        /.b 0,10 50x20\n"
    );
    resize(&mut app, "/", 100, 80);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 100x80\n\
        /.a 0,0 30x10\n\
        /.b 0,10 100x70\n"
    );
}

#[test]
fn column_flow_places_widgets_side_by_side() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { grid-auto-flow: column }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 80x20\n\
        /.a 0,0 30x10\n\
        /.b 30,0 50x20\n"
    );
}

#[test]
fn padding_gap_and_border_take_space() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { padding: 5px; gap: 2px; border: 1px solid black }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 62x44\n\
        /.a 6,6 30x10\n\
        /.b 6,18 50x20\n"
    );
}

#[test]
fn widgets_are_placed_in_grid_cells() {
    let app = app(
        window(vec![
            ("a", sized("a")),
            ("b", sized("b")),
            ("c", sized("a")),
            ("d", sized("b")),
        ]),
        ".b { grid-column-start: 2 }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 80x40\n\
        /.a 0,0 30x10\n\
        /.b 30,0 50x20\n\
        /.c 0,20 30x10\n\
        /.d 30,20 50x20\n"
    );
}

#[test]
fn widgets_shrink_to_their_minimal_sizes() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".b:min { width: 10px; height: 4px }",
    );
    assert_eq!(
        hints(&mut app, "/.b", None),
        SizeHints {
            min: size(10, 4),
            preferred: size(50, 20),
            expanding_x: false,
            expanding_y: false,
        }
    );
    assert_eq!(
        hints(&mut app, "/", None),
        SizeHints {
            min: size(30, 14),
            preferred: size(50, 30),
            expanding_x: false,
            expanding_y: false,
        }
    );
    resize(&mut app, "/", 40, 22);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 40x22\n\
        /.a 0,0 30x10\n\
        /.b 0,10 40x12\n"
    );
}

#[test]
fn widgets_that_do_not_fit_are_cut_off() {
    let mut app = app(window(vec![("a", sized("a")), ("b", sized("b"))]), "");
    resize(&mut app, "/", 20, 15);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 20x15\n\
        /.a 0,0 30x10 (shown: 0,0 20x10)\n\
        /.b 0,10 50x20 (shown: 0,10 20x5)\n"
    );
}

#[test]
fn clip_takes_all_ancestors_into_account() {
    let outer = layout(vec![("x", sized("a")), ("y", sized("b"))])
        .with_class("outer")
        .arc();
    let mut app = app(
        window(vec![("o", outer), ("z", sized("a"))]),
        ".outer { position: absolute; left: 10px; top: 5px }",
    );
    resize(&mut app, "/", 25, 15);
    // 15x10 of the outer widget is shown, so only the first 10 rows
    // of its content can be shown.
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 25x15\n\
        /.o 10,5 50x30 (shown: 10,5 15x10)\n\
        /.o.x 0,0 30x10 (shown: 0,0 15x10)\n\
        /.o.y 0,10 50x20 (not shown)\n\
        /.z 0,0 30x10 (shown: 0,0 25x10)\n"
    );
    let y = id(&app, "/.o.y");
    assert_eq!(
        app.tree().geometry(y).unwrap(),
        Some(&Geometry {
            size: size(50, 20),
            origin: Point::new(0.ppx(), 10.ppx()),
            clip: Rect::default(),
        })
    );
    assert_eq!(
        app.tree().rect_in_window(y).unwrap(),
        Some(rect(10, 15, 50, 20))
    );
}

#[test]
fn absolute_widget_is_not_in_the_grid() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".b { position: absolute; left: 7px; top: 3px }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 30x10\n\
        /.a 0,0 30x10\n\
        /.b 7,3 50x20 (shown: 7,3 23x7)\n"
    );
}

#[test]
fn zoom_scales_sizes() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { zoom: 2; padding: 1px }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 104x64\n\
        /.a 2,2 60x20\n\
        /.b 2,22 100x40\n"
    );
}

// Kinds of widgets.

#[test]
fn composite_contains_the_widget_it_renders() {
    let mut app = app(window(vec![("p", Proxy::new(sized("a")).arc())]), "");
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 30x10\n\
        /.p 0,0 30x10\n\
        /.p@ 0,0 30x10\n"
    );
    // Nothing is expanding.
    resize(&mut app, "/", 100, 50);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 100x50\n\
        /.p 0,0 30x10\n\
        /.p@ 0,0 30x10\n"
    );
}

#[test]
fn expanding_widget_makes_its_ancestors_expanding() {
    let inner = layout(vec![("i", sized("a"))]).arc();
    let mut app = app(
        window(vec![("p", Proxy::new(inner).arc())]),
        ".a { size-policy-x: expanding }",
    );
    for path in ["/.p@.i", "/.p@", "/.p", "/"] {
        let hints = hints(&mut app, path, None);
        assert!(hints.expanding_x, "{path}");
        assert!(!hints.expanding_y, "{path}");
    }
    resize(&mut app, "/", 100, 50);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 100x50\n\
        /.p 0,0 100x10\n\
        /.p@ 0,0 100x10\n\
        /.p@.i 0,0 100x10\n"
    );
}

#[test]
fn fixed_policy_of_container_overrides_expanding_content() {
    let mut app = app(
        window(vec![("p", Proxy::new(sized("a")).arc())]),
        "
        .a { size-policy-x: expanding }
        Proxy { size-policy-x: fixed }
        ",
    );
    assert!(hints(&mut app, "/.p@", None).expanding_x);
    assert!(!hints(&mut app, "/.p", None).expanding_x);
    assert!(!hints(&mut app, "/", None).expanding_x);
    resize(&mut app, "/", 100, 50);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 100x50\n\
        /.p 0,0 30x10\n\
        /.p@ 0,0 30x10\n"
    );
}

#[test]
fn widget_vec_is_replaced_by_its_children() {
    let nested = WidgetVec::new().with_child("c", sized("a")).unwrap().arc();
    let vec = WidgetVec::new()
        .with_child("a", sized("a"))
        .unwrap()
        .with_child("b", sized("b"))
        .unwrap()
        .with_child("n", nested)
        .unwrap()
        .arc();
    let mut app = app(
        window(vec![("v", vec), ("w", sized("b"))]),
        "Window { padding: 1px }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 52x62\n\
        /.v.a 1,1 30x10\n\
        /.v.b 1,11 50x20\n\
        /.v.n.c 1,31 30x10\n\
        /.w 1,41 50x20\n"
    );
    let (v, c) = (id(&app, "/.v"), id(&app, "/.v.n.c"));
    assert_eq!(app.tree().geometry(v).unwrap(), None);
    assert_eq!(app.tree().rect_in_window(v).unwrap(), None);
    assert_eq!(
        app.tree().rect_in_window(c).unwrap(),
        Some(rect(1, 31, 30, 10))
    );
    let (tree, system) = app.tree_and_system_mut();
    let error = tree.size_hint(system, v, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("widget {v} doesn't take part in the layout")
    );
}

#[test]
fn hidden_widget_is_not_arranged() {
    let outer = layout(vec![("x", sized("b"))]).with_class("outer").arc();
    let mut app = app(
        window(vec![("a", sized("a")), ("o", outer), ("z", sized("a"))]),
        "",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 50x40\n\
        /.a 0,0 30x10\n\
        /.o 0,10 50x20\n\
        /.o.x 0,0 50x20\n\
        /.z 0,30 30x10\n"
    );

    add_css(&mut app, ".outer { display: none }");
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 30x20\n\
        /.a 0,0 30x10\n\
        /.z 0,10 30x10\n"
    );
    let (o, x) = (id(&app, "/.o"), id(&app, "/.o.x"));
    assert_eq!(app.tree().geometry(o).unwrap(), None);
    assert_eq!(app.tree().geometry(x).unwrap(), None);
    let (tree, system) = app.tree_and_system_mut();
    for id in [o, x] {
        let error = tree.size_hint(system, id, None).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("widget {id} doesn't take part in the layout")
        );
    }
}

#[test]
fn hidden_window_is_not_arranged() {
    let app = app(window(vec![("a", sized("a"))]), "Window { display: none }");
    assert_eq!(app.tree().layout_dump(), "");
}

#[test]
fn image_has_the_size_of_its_pixmap() {
    let pixmap = tiny_skia::Pixmap::new(7, 9).unwrap();
    let app = app(
        window(vec![("i", Image::new(pixmap.into()).arc())]),
        "Window { zoom: 2 }",
    );
    assert_eq!(
        app.tree().layout_dump(),
        "\
        / 0,0 14x18\n\
        /.i 0,0 14x18\n"
    );
}

#[test]
fn text_has_the_size_of_its_content() {
    let text = Text::new("Hello world hello world").arc();
    let mut app = app(window(vec![("t", text)]), "");
    let hints = hints(&mut app, "/.t", None);
    assert_eq!(hints.min, hints.preferred);
    assert_eq!(hints.preferred.y(), 16.ppx());
    assert!(hints.preferred.x() > 100.ppx(), "{hints:?}");
    assert!(!hints.expanding_x && !hints.expanding_y);
    let t = id(&app, "/.t");
    assert_eq!(
        app.tree().geometry(t).unwrap().unwrap().size,
        hints.preferred
    );
    let root = app.tree().root();
    assert_eq!(
        app.tree().geometry(root).unwrap().unwrap().size,
        hints.preferred
    );
}

#[test]
fn text_is_wrapped_when_its_width_is_smaller() {
    let text = Text::new("Hello world hello world").arc();
    let mut app = app(window(vec![("t", text)]), "Text { width: 80px }");
    let hints = hints(&mut app, "/.t", None);
    assert_eq!(hints.min.x(), 80.ppx());
    assert_eq!(hints.preferred.x(), 80.ppx());
    assert!(hints.preferred.y() >= 32.ppx(), "{hints:?}");
    assert_eq!(hints.min.y(), hints.preferred.y());
    let t = id(&app, "/.t");
    assert_eq!(
        app.tree().geometry(t).unwrap().unwrap().size,
        hints.preferred
    );
}

#[test]
fn text_is_not_wrapped_when_its_width_is_larger() {
    let text = Text::new("Hello").arc();
    let mut app = app(window(vec![("t", text)]), "Text { width: 300px }");
    // The width is also used as the minimal width.
    assert_eq!(hints(&mut app, "/.t", None), fixed_hints(300, 16));
}

#[test]
fn text_is_wrapped_when_it_shrinks_to_its_minimal_width() {
    let text = Text::new("Hello world hello world").arc();
    let mut app = app(
        window(vec![("t", text)]),
        "
        Text { width: 80px }
        Text:min { width: 40px }
        ",
    );
    let text_hints = hints(&mut app, "/.t", None);
    assert_eq!(text_hints.min.x(), 40.ppx());
    assert_eq!(text_hints.preferred.x(), 80.ppx());
    let height = text_hints.preferred.y();

    resize(&mut app, "/", 40, 500);
    let t = id(&app, "/.t");
    let size = app.tree().geometry(t).unwrap().unwrap().size;
    assert_eq!(size.x(), 40.ppx());
    assert!(size.y() > height, "{size:?} {height:?}");
}

#[test]
#[traced_test]
fn text_has_no_size_without_fonts() {
    let mut tree = new_tree(window(vec![("t", Text::new("Hello").arc())]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.update_styles();
    tree.update_layout();
    assert_eq!(
        tree.layout_dump(),
        "\
        / 0,0 0x0 (not shown)\n\
        /.t 0,0 0x0 (not shown)\n"
    );
    assert!(logs_contain(
        "failed to calculate size hint: no fonts are loaded"
    ));
}

// Size hints.

#[test]
fn size_hint_for_width() {
    let text = Text::new("Hello world hello world").arc();
    let mut app = app(
        window(vec![("t", text)]),
        "
        Window { padding: 3px }
        Text { width: 80px }
        Text:min { width: 40px }
        ",
    );
    let unrestricted = hints(&mut app, "/", None);
    assert_eq!(unrestricted.min.x(), 46.ppx());
    assert_eq!(unrestricted.preferred.x(), 86.ppx());
    assert_eq!(hints(&mut app, "/", Some(86)), unrestricted);
    assert_eq!(hints(&mut app, "/", Some(200)), unrestricted);

    // The horizontal hints don't depend on the width.
    let narrow = hints(&mut app, "/", Some(46));
    assert_eq!(narrow.min.x(), 46.ppx());
    assert_eq!(narrow.preferred.x(), 86.ppx());
    assert!(
        narrow.preferred.y() > unrestricted.preferred.y(),
        "{narrow:?}"
    );
    let narrow_text = hints(&mut app, "/.t", Some(40));
    assert_eq!(narrow.preferred.y(), narrow_text.preferred.y() + 6.ppx());
}

#[test]
fn size_hint_of_missing_widget() {
    let mut tree = new_tree(window(vec![("a", sized("a"))]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    let a = tree.find(&"/.a".parse().unwrap()).unwrap();
    // The styles are not calculated yet.
    let error = tree.size_hint(a, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("widget {a} doesn't take part in the layout")
    );
    tree.update_styles();
    assert_eq!(tree.size_hint(a, None).unwrap(), SizeHints::default());

    tree.remove_subtree(a).unwrap();
    let error = tree.size_hint(a, None).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} not found"));
    assert!(tree.geometry(a).is_err());
    assert!(tree.rect_in_window(a).is_err());
    assert!(tree.window_of(a).is_err());
}

// Updates.

#[test]
fn widgets_without_styles_are_not_arranged() {
    let mut tree = new_tree(window(vec![("a", sized("a"))]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.update_layout();
    assert_eq!(tree.layout_dump(), "");
    assert_eq!(tree.geometry(root).unwrap(), None);

    tree.update_styles();
    tree.update_layout();
    assert_eq!(tree.layout_dump().lines().count(), 2);
}

#[test]
fn layout_follows_the_tree() {
    let content = window(vec![("a", sized("a"))]).arc();
    let mut app = app(Proxy::new(content), "");
    assert_eq!(
        app.tree().layout_dump(),
        "\
        /@ 0,0 30x10\n\
        /@.a 0,0 30x10\n"
    );
    let window = id(&app, "/@");
    resize(&mut app, "/@", 40, 40);

    let content = self::window(vec![("b", sized("b")), ("c", sized("a"))]).arc();
    let (tree, system) = app.tree_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content;
    tree.expand(system, root).unwrap();
    app.update_styles();
    app.update_layout();
    // The window is the same widget, so it keeps its size.
    assert_eq!(id(&app, "/@"), window);
    assert_eq!(
        app.tree().layout_dump(),
        "\
        /@ 0,0 40x40\n\
        /@.b 0,0 50x20 (shown: 0,0 40x20)\n\
        /@.c 0,20 30x10\n"
    );
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 20_000;
    // Each level is a `Nest` and the `Layout` it renders;
    // the last `Nest` renders a `Text` instead.
    let mut tree = new_tree(window(vec![("n", Nest::new(DEPTH).arc())]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.system_mut()
        .add_css("Layout { padding-left: 1px; padding-top: 2px }")
        .unwrap();
    tree.update_styles();
    tree.update_layout();

    let expected = size(DEPTH as i32, 2 * DEPTH as i32);
    assert_eq!(
        tree.size_hint(root, None).unwrap(),
        SizeHints {
            min: expected,
            preferred: expected,
            expanding_x: false,
            expanding_y: false,
        }
    );
    assert_eq!(tree.geometry(root).unwrap().unwrap().size, expected);

    // Follow the tree down to the leaf.
    let mut leaf = root;
    loop {
        let next = match tree.rendered(leaf).unwrap() {
            Some(rendered) => Some(rendered),
            None => tree.children(leaf).unwrap().values().next().copied(),
        };
        let Some(next) = next else {
            break;
        };
        leaf = next;
    }
    assert_eq!(
        tree.rect_in_window(leaf).unwrap(),
        Some(rect(DEPTH as i32, 2 * DEPTH as i32, 0, 0))
    );
}
