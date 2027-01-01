use {
    super::*,
    crate::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        key::Key,
        layout::{SizeHint, WidgetWithLayout, WidgetWithSizeHint},
        pixmap::Pixmap,
        property::Property,
        style::{Style, Theme, WidgetWithStyle},
        test_widgets::{
            Group, IdLog, Nest, Proxy, SizeHintLog, keyed, log_layouts, log_size_hints, new_tree,
            test_app_builder, test_font_path,
        },
        types::PpxSuffix,
        widget::{Build, Widget, WidgetArc, WidgetCommon},
        widgets::{Block, Image, Text, Window},
    },
    derive_more::Debug,
    std::sync::{Arc, Mutex},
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
    Block::new().with_class(class).arc()
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Block {
    Block::new()
        .with_children(children.into_iter().map(|(key, child)| keyed(key, child)))
        .unwrap()
}

fn window(children: Vec<(&'static str, WidgetArc)>) -> Window {
    let mut window = Window::new("window");
    for (key, child) in children {
        window = window.with_child(keyed(key, child)).unwrap();
    }
    window
}

fn id(app: &App, path: &str) -> WidgetId {
    app.ui().find(&path.parse().unwrap()).unwrap()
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
    app.resized(id, Some(size(width, height))).unwrap();
}

fn hints(app: &mut App, path: &str, width: Option<i32>) -> SizeHints {
    let id = id(app, path);
    let (tree, system) = app.ui_and_system_mut();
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
        root 0,0 50x30\n\
        .a 0,0 30x10\n\
        .b 0,10 50x20\n";
    assert_eq!(app.ui().layout_dump(), preferred);

    // The content keeps its size.
    resize(&mut app, "root", 100, 80);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x80\n\
        .a 0,0 30x10\n\
        .b 0,10 50x20\n"
    );

    let root = app.ui().root();
    app.resized(root, None).unwrap();
    assert_eq!(app.ui().layout_dump(), preferred);
}

#[test]
fn size_of_window_is_stored_until_layout_is_updated() {
    let mut app = app(window(vec![("a", sized("a"))]), "");
    let root = app.ui().root();
    app.ui_mut()
        .set_window_size(root, Some(size(70, 60)))
        .unwrap();
    assert_eq!(app.ui().geometry(root).unwrap().unwrap().size, size(30, 10));
    app.update_layout();
    assert_eq!(app.ui().geometry(root).unwrap().unwrap().size, size(70, 60));
}

#[test]
fn only_window_can_be_resized() {
    let mut app = app(window(vec![("a", sized("a"))]), "");
    let a = id(&app, ".a");
    let error = app.resized(a, Some(size(1, 1))).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} is not a Window"));
}

#[test]
fn nested_window_has_its_own_layout() {
    let nested = window(vec![("b", sized("b"))]).arc();
    let mut app = app(window(vec![("a", sized("a")), ("n", nested)]), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x10\n\
        .a 0,0 30x10\n\
        .n 0,0 50x20\n\
        .n.b 0,0 50x20\n"
    );
    let (root, a, n, b) = (
        id(&app, "root"),
        id(&app, ".a"),
        id(&app, ".n"),
        id(&app, ".n.b"),
    );
    assert_eq!(app.ui().windows().collect::<Vec<_>>(), [root, n]);
    assert_eq!(app.ui().window_of(root).unwrap(), Some(root));
    assert_eq!(app.ui().window_of(a).unwrap(), Some(root));
    assert_eq!(app.ui().window_of(n).unwrap(), Some(n));
    assert_eq!(app.ui().window_of(b).unwrap(), Some(n));
    // The position is relative to the closest window.
    assert_eq!(
        app.ui().rect_in_window(b).unwrap(),
        Some(rect(0, 0, 50, 20))
    );
    // The outer window doesn't include the nested one.
    assert_eq!(hints(&mut app, "root", None), fixed_hints(30, 10));

    resize(&mut app, ".n", 10, 15);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x10\n\
        .a 0,0 30x10\n\
        .n 0,0 10x15\n\
        .n.b 0,0 50x20 (shown: 0,0 10x15)\n"
    );
}

#[test]
fn widgets_outside_windows_are_not_arranged() {
    let inner = window(vec![("b", sized("b"))]).arc();
    let mut app = app(layout(vec![("a", sized("a")), ("w", inner)]), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .w 0,0 50x20\n\
        .w.b 0,0 50x20\n"
    );
    let (root, a) = (id(&app, "root"), id(&app, ".a"));
    assert_eq!(app.ui().window_of(root).unwrap(), None);
    assert_eq!(app.ui().window_of(a).unwrap(), None);
    assert_eq!(app.ui().geometry(root).unwrap(), None);
    assert_eq!(app.ui().geometry(a).unwrap(), None);
    assert_eq!(app.ui().rect_in_window(a).unwrap(), None);
    // They still have size hints.
    assert_eq!(hints(&mut app, ".a", None), fixed_hints(30, 10));
    assert_eq!(hints(&mut app, "root", None), fixed_hints(30, 10));
}

#[test]
fn windows_are_tracked_when_widgets_are_added_and_removed() {
    let mut tree = new_tree(Block::new().boxed());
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
        .add_child(nested, "inner", Block::new().boxed())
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
        app.ui().layout_dump(),
        "\
        root 0,0 50x30\n\
        .a 0,0 30x10\n\
        .b 0,10 50x20\n"
    );
    resize(&mut app, "root", 100, 80);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x80\n\
        .a 0,0 30x10\n\
        .b 0,10 100x70\n"
    );
}

#[test]
fn column_flow_places_widgets_side_by_side() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { grid-auto-flow: column }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 80x20\n\
        .a 0,0 30x10\n\
        .b 30,0 50x20\n"
    );
}

#[test]
fn align_self_places_widget_vertically_in_its_cell() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { grid-auto-flow: column }",
    );
    for (css, top) in [
        (".a { align-self: center }", 5),
        (".a { align-self: end }", 10),
        (".a { align-self: start }", 0),
        (".a { align-self: end }", 10),
        (".a { align-self: auto }", 0),
    ] {
        add_css(&mut app, css);
        assert_eq!(
            app.ui().layout_dump(),
            format!("root 0,0 80x20\n.a 0,{top} 30x10\n.b 30,0 50x20\n"),
            "{css}"
        );
    }
    // The widget that makes the row taller is not moved.
    add_css(&mut app, ".b { align-self: end }");
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 80x20\n\
        .a 0,0 30x10\n\
        .b 30,0 50x20\n"
    );
}

#[test]
fn align_self_does_not_move_widget_horizontally_or_expanding_widget() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".a { align-self: end }",
    );
    // The widgets are in a column: the first one is narrower than its cell.
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 50x30\n.a 0,0 30x10\n.b 0,10 50x20\n"
    );
    add_css(
        &mut app,
        "Window { grid-auto-flow: column } .a { size-policy-y: expanding }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 80x20\n\
        .a 0,0 30x20\n\
        .b 30,0 50x20\n"
    );
}

#[test]
fn padding_gap_and_border_take_space() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { padding: 5px; gap: 2px; border: 1px solid black }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 62x44\n\
        .a 6,6 30x10\n\
        .b 6,18 50x20\n"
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
        app.ui().layout_dump(),
        "\
        root 0,0 80x40\n\
        .a 0,0 30x10\n\
        .b 30,0 50x20\n\
        .c 0,20 30x10\n\
        .d 30,20 50x20\n"
    );
}

#[test]
fn widgets_shrink_to_their_minimal_sizes() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".b:min { width: 10px; height: 4px }",
    );
    assert_eq!(
        hints(&mut app, ".b", None),
        SizeHints {
            min: size(10, 4),
            preferred: size(50, 20),
            expanding_x: false,
            expanding_y: false,
        }
    );
    assert_eq!(
        hints(&mut app, "root", None),
        SizeHints {
            min: size(30, 14),
            preferred: size(50, 30),
            expanding_x: false,
            expanding_y: false,
        }
    );
    resize(&mut app, "root", 40, 22);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 40x22\n\
        .a 0,0 30x10\n\
        .b 0,10 40x12\n"
    );
}

#[test]
fn widgets_that_do_not_fit_are_cut_off() {
    let mut app = app(window(vec![("a", sized("a")), ("b", sized("b"))]), "");
    resize(&mut app, "root", 20, 15);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 20x15\n\
        .a 0,0 30x10 (shown: 0,0 20x10)\n\
        .b 0,10 50x20 (shown: 0,10 20x5)\n"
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
    resize(&mut app, "root", 25, 15);
    // 15x10 of the outer widget is shown, so only the first 10 rows
    // of its content can be shown.
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 25x15\n\
        .o 10,5 50x30 (shown: 10,5 15x10)\n\
        .o.x 0,0 30x10 (shown: 0,0 15x10)\n\
        .o.y 0,10 50x20 (not shown)\n\
        .z 0,0 30x10 (shown: 0,0 25x10)\n"
    );
    let y = id(&app, ".o.y");
    assert_eq!(
        app.ui().geometry(y).unwrap(),
        Some(&Geometry {
            size: size(50, 20),
            origin: Point::new(0.ppx(), 10.ppx()),
            clip: Rect::default(),
            mouse_area: None,
        })
    );
    assert_eq!(
        app.ui().rect_in_window(y).unwrap(),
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
        app.ui().layout_dump(),
        "\
        root 0,0 30x10\n\
        .a 0,0 30x10\n\
        .b 7,3 50x20 (shown: 7,3 23x7)\n"
    );
}

/// Returns a window with the widgets `a`, `b` and `c` in a row with gaps. `b` has the class `e`
/// and no content.
fn row_with_empty_widget(css: &str) -> App {
    let empty = Block::new().with_class("e").arc();
    let items = vec![("a", sized("a")), ("b", empty), ("c", sized("b"))];
    let mut app = app(window(items), "Window { grid-auto-flow: column; gap: 5px }");
    add_css(&mut app, css);
    app
}

#[test]
fn empty_widget_is_not_in_the_grid() {
    let app = row_with_empty_widget("");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 85x20\n\
        .a 0,0 30x10\n\
        .b 0,0 0x0 (not shown)\n\
        .c 35,0 50x20\n"
    );
    // It doesn't occupy a cell.
    let app = row_with_empty_widget(".e, .b { grid-column-start: 2; grid-row-start: 1 }");
    assert_eq!(geometry_size(&app, "root"), size(85, 20));
}

#[test]
fn widget_that_takes_space_along_one_axis_is_in_the_grid() {
    for css in [
        ".e { height: 1px }",
        ".e { size-policy-x: expanding }",
        ".e { size-policy-y: expanding }",
    ] {
        let app = row_with_empty_widget(css);
        assert_eq!(geometry_size(&app, "root"), size(90, 20), "{css}");
    }
    let app = row_with_empty_widget(".e { width: 1px }");
    assert_eq!(geometry_size(&app, "root"), size(91, 20));
}

#[test]
fn widget_joins_and_leaves_the_grid_when_its_content_changes() {
    let image = |pixmap: Option<Pixmap>| pixmap.map_or_else(Image::from_style, Image::new).arc();
    let items = |pixmap| {
        let icon = layout(vec![("icon", image(pixmap))]).arc();
        let items = vec![("a", sized("a")), ("b", sized("b")), ("e", icon)];
        layout(items).with_class("row").arc()
    };
    let css = ".row { grid-auto-flow: column; gap: 5px }";
    let mut app = app(Proxy::new(window(vec![("p", items(None))]).arc()), css);
    assert_eq!(geometry_size(&app, ".#0"), size(85, 20));

    let pixmap = tiny_skia::Pixmap::new(7, 8).unwrap();
    let content = window(vec![("p", items(Some(pixmap.into())))]).arc();
    build_content(&mut app, content);
    app.process_events().unwrap();
    assert_eq!(geometry_size(&app, ".#0"), size(97, 20));
    assert_same_as_full_layout(&mut app, "with a pixmap");

    build_content(&mut app, window(vec![("p", items(None))]).arc());
    app.process_events().unwrap();
    assert_eq!(geometry_size(&app, ".#0"), size(85, 20));
    assert_same_as_full_layout(&mut app, "without a pixmap");
}

#[test]
fn zoom_scales_sizes() {
    let app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        "Window { zoom: 2; padding: 1px }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 104x64\n\
        .a 2,2 60x20\n\
        .b 2,22 100x40\n"
    );
}

// Kinds of widgets.

#[test]
fn composite_contains_the_widget_it_builds() {
    let mut app = app(window(vec![("p", Proxy::new(sized("a")).arc())]), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x10\n\
        .p 0,0 30x10\n\
        .p.#0 0,0 30x10\n"
    );
    // Nothing is expanding.
    resize(&mut app, "root", 100, 50);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x50\n\
        .p 0,0 30x10\n\
        .p.#0 0,0 30x10\n"
    );
}

#[test]
fn expanding_widget_makes_its_ancestors_expanding() {
    let inner = layout(vec![("i", sized("a"))]).arc();
    let mut app = app(
        window(vec![("p", Proxy::new(inner).arc())]),
        ".a { size-policy-x: expanding }",
    );
    for path in [".p.#0.i", ".p.#0", ".p", "root"] {
        let hints = hints(&mut app, path, None);
        assert!(hints.expanding_x, "{path}");
        assert!(!hints.expanding_y, "{path}");
    }
    resize(&mut app, "root", 100, 50);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x50\n\
        .p 0,0 100x10\n\
        .p.#0 0,0 100x10\n\
        .p.#0.i 0,0 100x10\n"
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
    assert!(hints(&mut app, ".p.#0", None).expanding_x);
    assert!(!hints(&mut app, ".p", None).expanding_x);
    assert!(!hints(&mut app, "root", None).expanding_x);
    resize(&mut app, "root", 100, 50);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x50\n\
        .p 0,0 30x10\n\
        .p.#0 0,0 30x10\n"
    );
}

#[test]
fn container_arranges_all_widgets_it_builds() {
    let nested = Group::new([keyed("c", sized("a"))]).arc();
    let group = Group::new([
        keyed("a", sized("a")),
        keyed("b", sized("b")),
        keyed("n", nested),
    ])
    .arc();
    let mut app = app(
        window(vec![("v", group), ("w", sized("b"))]),
        "Window { padding: 1px }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 52x62\n\
        .v 1,1 50x40\n\
        .v.a 0,0 30x10\n\
        .v.b 0,10 50x20\n\
        .v.n 0,30 30x10\n\
        .v.n.c 0,0 30x10\n\
        .w 1,41 50x20\n"
    );
    let (v, c) = (id(&app, ".v"), id(&app, ".v.n.c"));
    assert_eq!(
        app.ui().rect_in_window(v).unwrap(),
        Some(rect(1, 1, 50, 40))
    );
    assert_eq!(
        app.ui().rect_in_window(c).unwrap(),
        Some(rect(1, 31, 30, 10))
    );
    assert_eq!(hints(&mut app, ".v", None), fixed_hints(50, 40));
}

#[test]
fn widget_that_builds_nothing_has_no_size() {
    let mut app = app(
        window(vec![("a", sized("a")), ("e", Group::empty().arc())]),
        "",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x10\n\
        .a 0,0 30x10\n\
        .e 0,0 0x0 (not shown)\n"
    );
    assert_eq!(hints(&mut app, ".e", None), fixed_hints(0, 0));
}

#[test]
fn hidden_widget_is_not_arranged() {
    let outer = layout(vec![("x", sized("b"))]).with_class("outer").arc();
    let mut app = app(
        window(vec![("a", sized("a")), ("o", outer), ("z", sized("a"))]),
        "",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 50x40\n\
        .a 0,0 30x10\n\
        .o 0,10 50x20\n\
        .o.x 0,0 50x20\n\
        .z 0,30 30x10\n"
    );

    add_css(&mut app, ".outer { display: none }");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x20\n\
        .a 0,0 30x10\n\
        .z 0,10 30x10\n"
    );
    let (o, x) = (id(&app, ".o"), id(&app, ".o.x"));
    assert_eq!(app.ui().geometry(o).unwrap(), None);
    assert_eq!(app.ui().geometry(x).unwrap(), None);
    let (tree, system) = app.ui_and_system_mut();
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
    assert_eq!(app.ui().layout_dump(), "");
}

#[test]
fn image_has_the_size_of_its_pixmap() {
    let pixmap = tiny_skia::Pixmap::new(7, 9).unwrap();
    let app = app(
        window(vec![("i", Image::new(pixmap.into()).arc())]),
        "Window { zoom: 2 }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 14x18\n\
        .i 0,0 14x18\n"
    );
}

#[test]
fn text_has_the_size_of_its_content() {
    let text = Text::new().with_text("Hello world hello world").arc();
    let mut app = app(window(vec![("t", text)]), "");
    let hints = hints(&mut app, ".t", None);
    assert_eq!(hints.min, hints.preferred);
    assert_eq!(hints.preferred.y(), 16.ppx());
    assert!(hints.preferred.x() > 100.ppx(), "{hints:?}");
    assert!(!hints.expanding_x && !hints.expanding_y);
    let t = id(&app, ".t");
    assert_eq!(app.ui().geometry(t).unwrap().unwrap().size, hints.preferred);
    let root = app.ui().root();
    assert_eq!(
        app.ui().geometry(root).unwrap().unwrap().size,
        hints.preferred
    );
}

#[test]
fn text_is_wrapped_when_its_width_is_smaller() {
    let text = Text::new().with_text("Hello world hello world").arc();
    let mut app = app(window(vec![("t", text)]), "Text { width: 80px }");
    let hints = hints(&mut app, ".t", None);
    assert_eq!(hints.min.x(), 80.ppx());
    assert_eq!(hints.preferred.x(), 80.ppx());
    assert!(hints.preferred.y() >= 32.ppx(), "{hints:?}");
    assert_eq!(hints.min.y(), hints.preferred.y());
    let t = id(&app, ".t");
    assert_eq!(app.ui().geometry(t).unwrap().unwrap().size, hints.preferred);
}

#[test]
fn text_is_not_wrapped_when_its_width_is_larger() {
    let text = Text::new().with_text("Hello").arc();
    let mut app = app(window(vec![("t", text)]), "Text { width: 300px }");
    // The width is also used as the minimal width.
    assert_eq!(hints(&mut app, ".t", None), fixed_hints(300, 16));
}

#[test]
fn text_is_wrapped_when_it_shrinks_to_its_minimal_width() {
    let text = Text::new().with_text("Hello world hello world").arc();
    let mut app = app(
        window(vec![("t", text)]),
        "
        Text { width: 80px }
        Text:min { width: 40px }
        ",
    );
    let text_hints = hints(&mut app, ".t", None);
    assert_eq!(text_hints.min.x(), 40.ppx());
    assert_eq!(text_hints.preferred.x(), 80.ppx());
    let height = text_hints.preferred.y();

    resize(&mut app, "root", 40, 500);
    let t = id(&app, ".t");
    let size = app.ui().geometry(t).unwrap().unwrap().size;
    assert_eq!(size.x(), 40.ppx());
    assert!(size.y() > height, "{size:?} {height:?}");
}

#[test]
#[traced_test]
fn text_has_no_size_without_fonts() {
    let mut tree = new_tree(window(vec![("t", Text::new().with_text("Hello").arc())]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.update_styles();
    tree.update_layout();
    assert_eq!(
        tree.layout_dump(),
        "\
        root 0,0 0x0 (not shown)\n\
        .t 0,0 0x0 (not shown)\n"
    );
    assert!(logs_contain(
        "failed to calculate size hint: no fonts are loaded"
    ));
}

// Size hints.

#[test]
fn size_hint_for_width() {
    let text = Text::new().with_text("Hello world hello world").arc();
    let mut app = app(
        window(vec![("t", text)]),
        "
        Window { padding: 3px }
        Text { width: 80px }
        Text:min { width: 40px }
        ",
    );
    let unrestricted = hints(&mut app, "root", None);
    assert_eq!(unrestricted.min.x(), 46.ppx());
    assert_eq!(unrestricted.preferred.x(), 86.ppx());
    assert_eq!(hints(&mut app, "root", Some(86)), unrestricted);
    assert_eq!(hints(&mut app, "root", Some(200)), unrestricted);

    // The horizontal hints don't depend on the width.
    let narrow = hints(&mut app, "root", Some(46));
    assert_eq!(narrow.min.x(), 46.ppx());
    assert_eq!(narrow.preferred.x(), 86.ppx());
    assert!(
        narrow.preferred.y() > unrestricted.preferred.y(),
        "{narrow:?}"
    );
    let narrow_text = hints(&mut app, ".t", Some(40));
    assert_eq!(narrow.preferred.y(), narrow_text.preferred.y() + 6.ppx());
}

#[test]
fn size_hint_of_missing_widget() {
    let mut tree = new_tree(window(vec![("a", sized("a"))]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    let a = tree.find(&".a".parse().unwrap()).unwrap();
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
        app.ui().layout_dump(),
        "\
        .#0 0,0 30x10\n\
        .#0.a 0,0 30x10\n"
    );
    let window = id(&app, ".#0");
    resize(&mut app, ".#0", 40, 40);

    let content = self::window(vec![("b", sized("b")), ("c", sized("a"))]).arc();
    let (tree, system) = app.ui_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content;
    tree.expand(system, root).unwrap();
    app.update_styles();
    app.update_layout();
    // The window is the same widget, so it keeps its size.
    assert_eq!(id(&app, ".#0"), window);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 40x40\n\
        .#0.b 0,0 50x20 (shown: 0,0 40x20)\n\
        .#0.c 0,20 30x10\n"
    );
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 20_000;
    // Each level is a `Nest` and the `Block` it builds;
    // the last `Nest` builds a `Text` instead.
    let mut tree = new_tree(window(vec![("n", Nest::new(DEPTH).arc())]).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.system_mut()
        .add_css("Block { padding-left: 1px; padding-top: 2px }")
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
    while let Some(next) = tree.children(leaf).unwrap().values().next().copied() {
        leaf = next;
    }
    assert_eq!(
        tree.rect_in_window(leaf).unwrap(),
        // The text is empty (there is no font), so the padding doesn't move it.
        Some(rect(DEPTH as i32 - 1, 2 * (DEPTH as i32 - 1), 0, 0))
    );
}

// Incremental updates.

/// Starts recording the size hints calculated by the application
/// and the widgets that arrange the widgets they contain.
fn logs(app: &mut App) -> (SizeHintLog, IdLog) {
    (log_size_hints(app.ui_mut()), log_layouts(app.ui_mut()))
}

fn path(app: &App, id: WidgetId) -> String {
    app.ui().path_of(id).unwrap().to_string()
}

/// Returns the paths of the widgets whose size hints were calculated,
/// without repetitions, in the order of the paths.
fn hint_paths(app: &App, log: &SizeHintLog) -> Vec<String> {
    let mut paths: Vec<KeyPath> = log
        .take()
        .into_iter()
        .map(|(id, _)| app.ui().path_of(id).unwrap())
        .collect();
    paths.sort();
    paths.dedup();
    paths.iter().map(KeyPath::to_string).collect()
}

/// Returns the paths of the widgets that arranged the widgets they contain, in that order.
fn layout_paths(app: &App, log: &IdLog) -> Vec<String> {
    log.take().into_iter().map(|id| path(app, id)).collect()
}

/// Makes the root widget of the application (a `Proxy`) build another widget
/// and updates the styles and the layout.
fn set_content(app: &mut App, content: WidgetArc) {
    build_content(app, content);
    app.update_layout();
}

/// Makes the root widget of the application (a `Proxy`) build another widget
/// and updates the styles.
fn build_content(app: &mut App, content: WidgetArc) {
    let (tree, system) = app.ui_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content;
    tree.expand(system, root).unwrap();
    app.update_styles();
}

/// Returns all widgets of the tree.
fn all_ids(app: &App) -> Vec<WidgetId> {
    let tree = app.ui();
    let mut ids = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(id) = stack.pop() {
        ids.push(id);
        stack.extend(tree.children(id).unwrap().values());
    }
    ids
}

/// Returns the layout and the size hints of all widgets.
fn layout_state(app: &mut App) -> (String, Vec<(WidgetId, Option<SizeHints>)>) {
    let dump = app.ui().layout_dump();
    let ids = all_ids(app);
    let (tree, system) = app.ui_and_system_mut();
    let hints = ids
        .into_iter()
        .map(|id| (id, tree.size_hint(system, id, None).ok()))
        .collect();
    (dump, hints)
}

/// Checks that the layout is the same as the layout calculated from scratch.
#[track_caller]
fn assert_same_as_full_layout(app: &mut App, context: &str) {
    let incremental = layout_state(app);
    app.ui_mut().invalidate_layout();
    app.update_layout();
    let full = layout_state(app);
    assert_eq!(incremental.0, full.0, "{context}");
    assert_eq!(incremental.1, full.1, "{context}");
}

#[test]
fn nothing_is_calculated_when_nothing_changes() {
    let mut app = app(
        window(vec![
            ("a", sized("a")),
            ("t", Text::new().with_text("Hello").arc()),
        ]),
        "",
    );
    let (hints, layouts) = logs(&mut app);
    app.update_styles();
    app.update_layout();
    app.process_events().unwrap();
    assert_eq!(hints.take(), []);
    assert_eq!(layouts.take(), []);
}

#[test]
fn style_change_that_only_affects_painting_calculates_nothing() {
    let mut app = app(
        window(vec![
            ("a", sized("a")),
            ("t", Text::new().with_text("Hello").arc()),
        ]),
        "Window { border: 1px solid black }",
    );
    let dump = app.ui().layout_dump();
    let (hints, layouts) = logs(&mut app);
    add_css(
        &mut app,
        "
        Window { border-color: red; border-radius: 3px; background: blue; color: green }
        .a { background: red }
        ",
    );
    let t = id(&app, ".t");
    assert_eq!(
        app.ui().inherited_style(t).unwrap().color,
        tiny_skia::Color::from_rgba8(0, 128, 0, 255)
    );
    assert_eq!(hints.take(), []);
    assert_eq!(layouts.take(), []);
    assert_eq!(app.ui().layout_dump(), dump);
}

#[test]
fn text_change_with_the_same_size_stops_at_the_text() {
    let content = |text: &str| {
        window(vec![
            ("a", sized("a")),
            ("t", Text::new().with_text(text).arc()),
        ])
        .arc()
    };
    let mut app = app(Proxy::new(content("Hello")), "Text { width: 50px }");
    let dump = app.ui().layout_dump();
    let (hints, layouts) = logs(&mut app);
    set_content(&mut app, content("World"));
    assert_eq!(hint_paths(&app, &hints), [".#0.t"]);
    // The text is told about its size again, nothing else is arranged.
    assert_eq!(layout_paths(&app, &layouts), [".#0.t"]);
    assert_eq!(app.ui().layout_dump(), dump);
}

#[test]
fn text_change_with_another_size_updates_only_its_ancestors() {
    let content = |text: &str| {
        window(vec![
            (
                "x",
                layout(vec![("t", Text::new().with_text(text).arc())]).arc(),
            ),
            ("y", layout(vec![("a", sized("a"))]).arc()),
        ])
        .arc()
    };
    let mut app = app(Proxy::new(content("Hello")), "");
    let old_width = hints(&mut app, ".#0", None).preferred.x();
    let (hint_log, layouts) = logs(&mut app);
    set_content(&mut app, content("Hello world hello world"));
    assert_eq!(hint_paths(&app, &hint_log), [".#0", ".#0.x", ".#0.x.t"]);
    assert_eq!(layout_paths(&app, &layouts), [".#0", ".#0.x", ".#0.x.t"]);
    assert!(hints(&mut app, ".#0", None).preferred.x() > old_width);
    assert_same_as_full_layout(&mut app, "");
}

#[test]
fn font_size_change_updates_text() {
    let mut app = app(
        window(vec![
            ("a", sized("a")),
            ("t", Text::new().with_text("Hello").arc()),
        ]),
        "",
    );
    assert_eq!(hints(&mut app, ".t", None).preferred.y(), 16.ppx());
    let (hint_log, layouts) = logs(&mut app);
    add_css(&mut app, "Window { font-size: 20px }");
    assert_eq!(hint_paths(&app, &hint_log), ["root", ".t"]);
    assert_eq!(layout_paths(&app, &layouts), ["root", ".t"]);
    assert_eq!(hints(&mut app, ".t", None).preferred.y(), 24.ppx());
    assert_same_as_full_layout(&mut app, "");
}

#[test]
fn window_resize_calculates_no_horizontal_hints() {
    let mut app = app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        ".b { size-policy-x: expanding }",
    );
    let (hint_log, layouts) = logs(&mut app);
    resize(&mut app, "root", 100, 80);
    let b = id(&app, ".b");
    // The second widget has another width now.
    assert_eq!(
        hint_log.take(),
        [(b, SizeHintKind::HeightForWidth(100.ppx()))]
    );
    assert_eq!(layout_paths(&app, &layouts), ["root", ".b"]);

    // Nothing changes inside the window.
    resize(&mut app, "root", 100, 90);
    assert_eq!(hint_log.take(), []);
    assert_eq!(layout_paths(&app, &layouts), ["root"]);

    // The same size.
    resize(&mut app, "root", 100, 90);
    assert_eq!(hint_log.take(), []);
    assert_eq!(layout_paths(&app, &layouts), ["root"]);
    assert_same_as_full_layout(&mut app, "");
}

#[test]
fn moved_widget_does_not_arrange_its_content() {
    let outer = layout(vec![("x", sized("b"))]).arc();
    let mut app = app(window(vec![("a", sized("a")), ("o", outer)]), "");
    let x = id(&app, ".o.x");
    assert_eq!(
        app.ui().rect_in_window(x).unwrap(),
        Some(rect(0, 10, 50, 20))
    );
    let (hint_log, layouts) = logs(&mut app);
    add_css(&mut app, ".a { height: 40px }");
    assert_eq!(hint_paths(&app, &hint_log), ["root", ".a"]);
    // The widget that has another size is a container without content.
    assert_eq!(layout_paths(&app, &layouts), ["root", ".a"]);
    assert_eq!(
        app.ui().rect_in_window(x).unwrap(),
        Some(rect(0, 40, 50, 20))
    );
    assert_same_as_full_layout(&mut app, "");
}

#[test]
fn widget_that_becomes_cut_off_updates_its_content() {
    let middle = layout(vec![("x", sized("b"))]).arc();
    let outer = layout(vec![("m", middle)]).arc();
    let mut app = app(window(vec![("o", outer)]), "");
    let (_, layouts) = logs(&mut app);
    let full = "\
        .o 0,0 50x20\n\
        .o.m 0,0 50x20\n\
        .o.m.x 0,0 50x20\n";

    resize(&mut app, "root", 20, 10);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 20x10\n\
        .o 0,0 50x20 (shown: 0,0 20x10)\n\
        .o.m 0,0 50x20 (shown: 0,0 20x10)\n\
        .o.m.x 0,0 50x20 (shown: 0,0 20x10)\n"
    );
    assert_eq!(
        layout_paths(&app, &layouts),
        ["root", ".o", ".o.m", ".o.m.x"]
    );

    resize(&mut app, "root", 200, 100);
    assert_eq!(app.ui().layout_dump(), format!("root 0,0 200x100\n{full}"));
    assert_eq!(
        layout_paths(&app, &layouts),
        ["root", ".o", ".o.m", ".o.m.x"]
    );

    // Everything is still shown.
    resize(&mut app, "root", 300, 100);
    assert_eq!(app.ui().layout_dump(), format!("root 0,0 300x100\n{full}"));
    assert_eq!(layout_paths(&app, &layouts), ["root"]);
}

#[test]
fn hidden_widget_is_arranged_again_when_it_is_shown() {
    let content = |class: &'static str| {
        let outer = layout(vec![("x", sized("b"))]).with_class(class).arc();
        window(vec![("a", sized("a")), ("o", outer), ("z", sized("a"))]).arc()
    };
    let mut app = app(Proxy::new(content("shown")), ".hidden { display: none }");
    let shown = "\
        .#0 0,0 50x40\n\
        .#0.a 0,0 30x10\n\
        .#0.o 0,10 50x20\n\
        .#0.o.x 0,0 50x20\n\
        .#0.z 0,30 30x10\n";
    assert_eq!(app.ui().layout_dump(), shown);

    set_content(&mut app, content("hidden"));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 30x20\n\
        .#0.a 0,0 30x10\n\
        .#0.z 0,10 30x10\n"
    );
    assert_same_as_full_layout(&mut app, "hidden");

    set_content(&mut app, content("shown"));
    assert_eq!(app.ui().layout_dump(), shown);
    assert_same_as_full_layout(&mut app, "shown");
}

#[test]
fn added_and_removed_widgets_update_the_layout() {
    let mut app = app(Proxy::new(window(vec![("a", sized("a"))]).arc()), "");
    let (_, layouts) = logs(&mut app);

    set_content(
        &mut app,
        window(vec![("a", sized("a")), ("b", sized("b"))]).arc(),
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.a 0,0 30x10\n\
        .#0.b 0,10 50x20\n"
    );
    assert_eq!(layout_paths(&app, &layouts), [".#0", ".#0.b"]);

    set_content(&mut app, window(vec![("b", sized("b"))]).arc());
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x20\n\
        .#0.b 0,0 50x20\n"
    );
    assert_eq!(layout_paths(&app, &layouts), [".#0"]);

    // A widget built by a widget that builds several widgets.
    let vec = |keys: &[&'static str]| {
        let group = Group::new(keys.iter().map(|key| keyed(*key, sized("a"))));
        window(vec![("b", sized("b")), ("v", group.arc())]).arc()
    };
    set_content(&mut app, vec(&["x", "y"]));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x40\n\
        .#0.b 0,0 50x20\n\
        .#0.v 0,20 30x20\n\
        .#0.v.x 0,0 30x10\n\
        .#0.v.y 0,10 30x10\n"
    );
    set_content(&mut app, vec(&["y"]));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.b 0,0 50x20\n\
        .#0.v 0,20 30x10\n\
        .#0.v.y 0,0 30x10\n"
    );
    assert_same_as_full_layout(&mut app, "");
}

#[test]
fn widgets_are_arranged_in_the_order_of_sorting_keys() {
    let sized = |class: &'static str, sorting_key: Option<i32>| {
        let mut block = Block::new().with_class(class);
        block
            .common_mut()
            .set_sorting_key(sorting_key.map(Key::from));
        block.arc()
    };
    let content = |a: Option<i32>, b: Option<i32>| {
        window(vec![("a", sized("a", a)), ("b", sized("b", b))]).arc()
    };
    let mut app = app(Proxy::new(content(Some(2), Some(1))), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.b 0,0 50x20\n\
        .#0.a 0,20 30x10\n"
    );
    let (a, b) = (id(&app, ".#0.a"), id(&app, ".#0.b"));
    let (_, layouts) = logs(&mut app);

    // A widget whose sorting key is changed is moved: it's the same widget.
    set_content(&mut app, content(None, Some(1)));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.a 0,0 30x10\n\
        .#0.b 0,10 50x20\n"
    );
    assert_eq!((id(&app, ".#0.a"), id(&app, ".#0.b")), (a, b));
    assert_eq!(layout_paths(&app, &layouts), [".#0"]);
    assert_same_as_full_layout(&mut app, "moved");

    // Nothing is arranged when the sorting keys stay the same.
    layouts.take();
    set_content(&mut app, content(None, Some(1)));
    assert_eq!(layout_paths(&app, &layouts), [""; 0]);

    set_content(&mut app, content(Some(3), Some(1)));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.b 0,0 50x20\n\
        .#0.a 0,20 30x10\n"
    );
    assert_same_as_full_layout(&mut app, "moved back");
}

#[test]
fn widgets_are_arranged_in_the_order_in_which_they_are_added() {
    let content = |keys: &[&'static str]| {
        let block = |key: &&'static str| (*key, Block::new().with_class(*key).arc());
        window(keys.iter().map(block).collect()).arc()
    };
    // The keys of the widgets do not matter.
    let mut app = app(Proxy::new(content(&["b", "a"])), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.b 0,0 50x20\n\
        .#0.a 0,20 30x10\n"
    );
    let (a, b) = (id(&app, ".#0.a"), id(&app, ".#0.b"));
    let (_, layouts) = logs(&mut app);

    // A widget that is added at another place is moved: it's the same widget.
    set_content(&mut app, content(&["a", "b"]));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.a 0,0 30x10\n\
        .#0.b 0,10 50x20\n"
    );
    assert_eq!((id(&app, ".#0.a"), id(&app, ".#0.b")), (a, b));
    assert_eq!(layout_paths(&app, &layouts), [".#0"]);
    assert_same_as_full_layout(&mut app, "moved");

    // Nothing is arranged when the order stays the same.
    layouts.take();
    set_content(&mut app, content(&["a", "b"]));
    assert_eq!(layout_paths(&app, &layouts), [""; 0]);

    // A new widget is placed where it is added. It has no content, so it is not in the grid.
    set_content(&mut app, content(&["a", "c", "b"]));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        .#0 0,0 50x30\n\
        .#0.a 0,0 30x10\n\
        .#0.c 0,0 0x0 (not shown)\n\
        .#0.b 0,10 50x20\n"
    );
    assert_eq!((id(&app, ".#0.a"), id(&app, ".#0.b")), (a, b));
    assert_same_as_full_layout(&mut app, "added");
}

#[test]
fn size_hint_is_up_to_date_before_layout_is_updated() {
    let content = |class: &'static str| window(vec![("x", sized(class))]).arc();
    let mut app = app(Proxy::new(content("a")), "");
    assert_eq!(hints(&mut app, ".#0", None), fixed_hints(30, 10));
    build_content(&mut app, content("b"));
    assert_eq!(hints(&mut app, ".#0", None), fixed_hints(50, 20));
    assert_eq!(hints(&mut app, ".#0.x", None), fixed_hints(50, 20));
    // The geometry is not updated yet.
    let window = id(&app, ".#0");
    assert_eq!(
        app.ui().geometry(window).unwrap().unwrap().size,
        size(30, 10)
    );
    app.update_layout();
    assert_eq!(
        app.ui().geometry(window).unwrap().unwrap().size,
        size(50, 20)
    );
}

#[test]
fn access_to_widget_updates_its_hints() {
    let mut app = app(
        window(vec![
            ("a", sized("a")),
            ("t", Text::new().with_text("Hello").arc()),
        ]),
        "",
    );
    let (hint_log, layouts) = logs(&mut app);
    let t = id(&app, ".t");
    app.ui_mut().widget_mut(t).unwrap();
    app.update_layout();
    assert_eq!(hint_paths(&app, &hint_log), [".t"]);
    // The text reacts to its size being chosen (see `WidgetWithLayout`).
    assert_eq!(layouts.take(), [t]);
}

#[test]
fn invalidated_layout_is_calculated_again() {
    let outer = layout(vec![("x", sized("b"))]).arc();
    let mut app = app(window(vec![("a", sized("a")), ("o", outer)]), "");
    resize(&mut app, "root", 70, 60);
    let dump = app.ui().layout_dump();
    let (hint_log, layouts) = logs(&mut app);
    app.ui_mut().invalidate_layout();
    app.update_layout();
    assert_eq!(hint_paths(&app, &hint_log), ["root", ".a", ".o", ".o.x"]);
    assert_eq!(layout_paths(&app, &layouts), ["root", ".a", ".o", ".o.x"]);
    assert_eq!(app.ui().layout_dump(), dump);
    // The size of the window is kept.
    let root = app.ui().root();
    assert_eq!(app.ui().geometry(root).unwrap().unwrap().size, size(70, 60));
}

#[test]
fn incremental_layout_is_the_same_as_full_layout() {
    // `texts` are the texts of two `Text` widgets; `extra` is the number
    // of additional widgets; `class` is the class of a container.
    let content = |texts: [&str; 2], extra: usize, class: &'static str| {
        let list = Group::new((0..extra).map(|index| {
            let widget = if index % 2 == 0 {
                sized("a")
            } else {
                sized("b")
            };
            keyed(format!("{index}"), widget)
        }));
        let form = layout(vec![
            ("label", Text::new().with_text(texts[0]).arc()),
            ("list", list.arc()),
            (
                "value",
                Text::new().with_text(texts[1]).with_class("value").arc(),
            ),
        ])
        .with_class(class)
        .arc();
        let side = layout(vec![
            ("box", sized("b")),
            ("inner", Proxy::new(sized("a")).arc()),
        ])
        .with_class("side")
        .arc();
        let popup = window(vec![("text", Text::new().with_text(texts[1]).arc())]).arc();
        window(vec![("form", form), ("popup", popup), ("side", side)])
            .with_class("main")
            .arc()
    };
    let mut app = app(
        Proxy::new(content(["Name", "Value"], 2, "form")),
        "
        .main { grid-auto-flow: column; padding: 4px; gap: 3px }
        .form { size-policy-x: expanding; gap: 2px }
        .value { grid-column-start: 2; width: 120px }
        .value:min { width: 20px }
        .hidden { display: none }
        ",
    );
    assert_same_as_full_layout(&mut app, "initial");

    let main = ".#0";
    let popup = ".#0.popup";
    type Step = Box<dyn Fn(&mut App)>;
    let steps: Vec<(&str, Step)> = vec![
        ("resize", Box::new(|app| resize(app, main, 300, 200))),
        ("shrink", Box::new(|app| resize(app, main, 90, 40))),
        (
            "text",
            Box::new(move |app| {
                set_content(
                    app,
                    content(["Name", "A longer value of the field"], 2, "form"),
                );
            }),
        ),
        ("resize 1", Box::new(|app| resize(app, main, 100, 200))),
        ("resize 2", Box::new(|app| resize(app, main, 120, 200))),
        ("resize 3", Box::new(|app| resize(app, main, 140, 200))),
        ("resize 4", Box::new(|app| resize(app, main, 160, 200))),
        ("resize 5", Box::new(|app| resize(app, main, 180, 200))),
        ("resize 6", Box::new(|app| resize(app, main, 200, 200))),
        (
            "text after resizes",
            Box::new(move |app| {
                set_content(app, content(["Name of the field", "Short"], 2, "form"));
            }),
        ),
        (
            "more widgets",
            Box::new(move |app| {
                set_content(app, content(["Name of the field", "Short"], 5, "form"));
            }),
        ),
        (
            "fewer widgets",
            Box::new(move |app| {
                set_content(app, content(["Name of the field", "Short"], 1, "form"));
            }),
        ),
        (
            "padding",
            Box::new(|app| add_css(app, ".side { padding: 7px; border: 2px solid black }")),
        ),
        (
            "collapse",
            Box::new(|app| add_css(app, ".main { border-collapse: collapse; gap: 0px }")),
        ),
        (
            "hide",
            Box::new(move |app| {
                set_content(app, content(["Name of the field", "Short"], 1, "hidden"));
            }),
        ),
        ("resize hidden", Box::new(|app| resize(app, main, 250, 100))),
        (
            "show",
            Box::new(move |app| {
                set_content(app, content(["Name", "Other"], 3, "form"));
            }),
        ),
        ("zoom", Box::new(|app| add_css(app, ".side { zoom: 1.5 }"))),
        (
            "font",
            Box::new(|app| add_css(app, ".main { font-size: 17px; line-height: 2 }")),
        ),
        (
            "flow",
            Box::new(|app| add_css(app, ".form { grid-auto-flow: column }")),
        ),
        (
            "position",
            Box::new(|app| add_css(app, ".side { position: absolute; left: 20px; top: 30px }")),
        ),
        (
            "alignment",
            Box::new(|app| add_css(app, ".main { text-align: right; vertical-align: bottom }")),
        ),
        ("resize popup", Box::new(|app| resize(app, popup, 15, 10))),
        (
            "hide popup",
            Box::new(|app| add_css(app, "Window Window { display: none }")),
        ),
        (
            "policy",
            Box::new(|app| add_css(app, ".a { size-policy-y: expanding }")),
        ),
        (
            "preferred size",
            Box::new(|app| {
                let window = id(app, main);
                app.resized(window, None).unwrap();
            }),
        ),
        (
            "text at the end",
            Box::new(move |app| {
                set_content(
                    app,
                    content(["N", "A longer value of the field"], 3, "form"),
                );
            }),
        ),
    ];
    let mut dumps = Vec::new();
    for (name, step) in steps {
        step(&mut app);
        assert_same_as_full_layout(&mut app, name);
        dumps.push(app.ui().layout_dump());
    }
    // The steps really change the layout.
    dumps.dedup();
    assert!(dumps.len() >= 20, "{}", dumps.len());
}

// Scale of windows.

/// Like `app`, but all windows have the specified scale.
fn scaled_app(root: impl Widget, scale: f32, css: &str) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_scale(scale)
        .with_css(SIZES)
        .unwrap()
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn geometry_size(app: &App, path: &str) -> Size {
    let id = id(app, path);
    app.ui().geometry(id).unwrap().unwrap().size
}

fn window_scale(app: &App, path: &str) -> f32 {
    let path = path.parse().unwrap();
    app.ui().widget_at::<Window>(&path).unwrap().scale()
}

#[test]
fn sizes_are_multiplied_by_scale_of_window() {
    let app = scaled_app(window(vec![("a", sized("a")), ("b", sized("b"))]), 2.0, "");
    assert_eq!(window_scale(&app, "root"), 2.0);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x60\n\
        .a 0,0 60x20\n\
        .b 0,20 100x40\n"
    );
    let style = app.ui().inherited_style(id(&app, ".a")).unwrap();
    assert_eq!(style.scale, 2.0);
    assert_eq!(style.zoom, 1.0);
}

#[test]
fn window_has_scale_one_without_event_loop() {
    let app = app(window(vec![("a", sized("a"))]), "");
    assert_eq!(window_scale(&app, "root"), 1.0);
    assert_eq!(geometry_size(&app, "root"), size(30, 10));
}

#[test]
fn changing_scale_of_window_updates_layout() {
    let mut app = app(window(vec![("a", sized("a")), ("b", sized("b"))]), "");
    assert_eq!(geometry_size(&app, "root"), size(50, 30));

    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    assert_eq!(window_scale(&app, "root"), 2.0);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 100x60\n\
        .a 0,0 60x20\n\
        .b 0,20 100x40\n"
    );

    app.scale_factor_changed(root, 1.0).unwrap();
    assert_eq!(geometry_size(&app, "root"), size(50, 30));
}

#[test]
fn text_is_measured_again_when_scale_changes() {
    let mut app = app(
        window(vec![("text", Text::new().with_text("some text").arc())]),
        "Text { font-size: 10px; line-height: 12px }",
    );
    let old_size = geometry_size(&app, ".text");
    assert_eq!(old_size.y(), 12.ppx());

    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    let new_size = geometry_size(&app, ".text");
    assert_eq!(new_size.y(), 24.ppx());
    assert!(new_size.x() > old_size.x());
}

#[test]
fn nested_window_has_its_own_scale() {
    let nested = window(vec![("b", sized("b"))]);
    let mut app = app(
        window(vec![("a", sized("a")), ("nested", nested.arc())]),
        "",
    );
    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    // The scale of a window doesn't propagate into another window.
    assert_eq!(geometry_size(&app, ".a"), size(60, 20));
    assert_eq!(geometry_size(&app, ".nested"), size(50, 20));

    let nested = id(&app, ".nested");
    app.scale_factor_changed(nested, 3.0).unwrap();
    assert_eq!(geometry_size(&app, "root"), size(60, 20));
    assert_eq!(geometry_size(&app, ".nested"), size(150, 60));
    assert_eq!(geometry_size(&app, ".nested.b"), size(150, 60));
}

#[test]
fn zoom_and_scale_are_multiplied() {
    let app = scaled_app(
        window(vec![("a", sized("a")), ("b", sized("b"))]),
        2.0,
        ".a { zoom: 3 }",
    );
    let style = app.ui().inherited_style(id(&app, ".a")).unwrap();
    assert_eq!(style.total_scale(), 6.0);
    assert_eq!(geometry_size(&app, ".a"), size(180, 60));
    assert_eq!(geometry_size(&app, ".b"), size(100, 40));
}

#[test]
fn fixed_scale_cannot_be_changed() {
    let mut app = scaled_app(window(vec![("a", sized("a"))]), 2.0, "");
    let root = app.ui().root();
    app.scale_factor_changed(root, 3.0).unwrap();
    assert_eq!(window_scale(&app, "root"), 2.0);
    assert_eq!(geometry_size(&app, "root"), size(60, 20));
}

#[test]
fn scale_can_only_be_set_for_window() {
    let mut app = app(window(vec![("a", sized("a"))]), "");
    let a = id(&app, ".a");
    let error = app.scale_factor_changed(a, 2.0).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} is not a Window"));
}

// Widgets that arrange their children.

/// What `Custom` has learned about its geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Arranged {
    size: Size,
    a: Rect,
    a_preferred: Size,
    scale: f32,
}

/// Contains the widgets `a`, `b` and `c`. `c` has `position: absolute`.
/// Moves `b` and `c` to the right by `shift`.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithLayout)]
struct Custom {
    #[property(required)]
    shift: Property<i32>,
    /// Makes `arrange` fail after it has moved the children.
    #[property(required)]
    fail: Property<bool>,
    /// `arrange` cannot change the widget, so what it learns is stored outside of it.
    arranged: Arc<Mutex<Option<Arranged>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Custom {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new()
            .with_child(keyed("a", sized("a")))?
            .with_child(keyed("b", sized("b")))?
            .with_child(
                Block::new()
                    .with_class("a")
                    .with_class("c")
                    .with_key("c")
                    .arc(),
            )
    }
}

impl WidgetWithLayout for Custom {
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        let a = Key::from("a");
        *self.arranged.lock().unwrap() = Some(Arranged {
            size: ctx.size(),
            a: ctx.rect(&a).unwrap(),
            a_preferred: ctx.preferred_size(&a).unwrap(),
            scale: ctx.style().inherited().total_scale(),
        });
        for key in ["b", "c"] {
            let key = Key::from(key);
            let rect = ctx.rect(&key).unwrap();
            let shift = Point::new(self.shift().ppx(), PhysicalPixels::ZERO);
            ctx.set_rect(&key, rect.translate(shift))?;
        }
        if self.fail() {
            let missing = Key::from("missing");
            assert_eq!(ctx.rect(&missing), None);
            assert_eq!(ctx.preferred_size(&missing), None);
            ctx.set_rect(&missing, Rect::default())?;
        }
        Ok(())
    }
}

const CUSTOM_CSS: &str = ".c { position: absolute; left: 1px; top: 2px }";

/// Creates a window with `Custom` (`.p.0`) in a `Proxy`.
fn custom_app(shift: i32, fail: bool) -> App {
    let proxy = Proxy::new(Custom::new(shift, fail).arc()).arc();
    app(window(vec![("p", proxy)]), CUSTOM_CSS)
}

fn arranged(app: &App) -> Arranged {
    let custom = app.ui().widget_at::<Custom>(&".p.#0".parse().unwrap());
    custom.unwrap().arranged.lock().unwrap().unwrap()
}

#[test]
fn widget_changes_rects_of_its_children() {
    let mut app = custom_app(5, false);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 50x30\n\
        .p 0,0 50x30\n\
        .p.#0 0,0 50x30\n\
        .p.#0.a 0,0 30x10\n\
        .p.#0.b 5,10 50x20 (shown: 5,10 45x20)\n\
        .p.#0.c 6,2 30x10\n"
    );
    // The size hint is not affected.
    assert_eq!(hints(&mut app, ".p.#0", None), fixed_hints(50, 30));
    assert_eq!(
        arranged(&app),
        Arranged {
            size: size(50, 30),
            a: rect(0, 0, 30, 10),
            a_preferred: size(30, 10),
            scale: 1.0,
        }
    );
}

#[test]
fn moved_child_is_clipped() {
    let app = custom_app(20, false);
    let geometry = *app.ui().geometry(id(&app, ".p.#0.b")).unwrap().unwrap();
    assert_eq!(geometry.rect(), rect(20, 10, 50, 20));
    assert_eq!(geometry.clip, rect(20, 10, 30, 20));
}

#[traced_test]
#[test]
fn failed_arrange_keeps_grid() {
    let app = custom_app(5, true);
    assert!(logs_contain("failed to arrange the children of a widget"));
    assert!(logs_contain("no child with key"));
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 50x30\n\
        .p 0,0 50x30\n\
        .p.#0 0,0 50x30\n\
        .p.#0.a 0,0 30x10\n\
        .p.#0.b 0,10 50x20\n\
        .p.#0.c 1,2 30x10\n"
    );
}

#[test]
fn modified_widget_arranges_its_children_again() {
    let mut app = custom_app(5, false);
    let (proxy, custom) = (id(&app, ".p"), id(&app, ".p.#0"));
    let layouts = log_layouts(app.ui_mut());
    let set_content = |app: &mut App, content: Custom| {
        let widget = app.ui_mut().widget_mut(proxy).unwrap();
        widget.downcast_mut::<Proxy>().unwrap().content = content.arc();
        let (ui, system) = app.ui_and_system_mut();
        ui.expand(system, proxy).unwrap();
        app.process_events().unwrap();
        layouts.take()
    };
    let b = id(&app, ".p.#0.b");
    // A different part of `b` is shown now.
    assert_eq!(set_content(&mut app, Custom::new(7, false)), [custom, b]);
    let origin = app.ui().geometry(b).unwrap().unwrap().origin;
    assert_eq!(origin, Point::new(7.ppx(), 10.ppx()));
    // Nothing is modified.
    assert_eq!(set_content(&mut app, Custom::new(7, false)), []);
}

#[test]
fn widget_arranges_its_children_again_when_scale_changes() {
    let mut app = custom_app(0, false);
    let root = app.ui().root();
    app.scale_factor_changed(root, 2.0).unwrap();
    let arranged = arranged(&app);
    assert_eq!(arranged.scale, 2.0);
    assert_eq!(arranged.size, size(100, 60));
}

#[test]
fn only_widget_with_layout_arranges_its_children_when_font_size_changes() {
    let other = layout(vec![("a", sized("a"))]).arc();
    let proxy = Proxy::new(Custom::new(0, false).arc()).arc();
    let mut app = app(window(vec![("o", other), ("p", proxy)]), CUSTOM_CSS);
    let (root, custom) = (app.ui().root(), id(&app, ".p.#0"));
    let layouts = log_layouts(app.ui_mut());
    let window = app.ui_mut().widget_mut(root).unwrap();
    let window = window.downcast_mut::<Window>().unwrap();
    AsMut::<Style>::as_mut(window).add_style("font-size: 20px");
    app.update_styles();
    app.update_layout();
    assert_eq!(layouts.take(), [custom]);
}

#[test]
fn widget_with_layout_survives_invalidation() {
    let mut app = custom_app(5, false);
    let dump = app.ui().layout_dump();
    app.ui_mut().invalidate_layout();
    app.update_layout();
    assert_eq!(app.ui().layout_dump(), dump);
}

// Widgets with content of their own that react to their size.

/// A widget with content of the size `size` that records the sizes it's arranged with
/// and asks to show `shown` (x, y, width, height) each time.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithSizeHint, WidgetWithLayout)]
struct Leaf {
    #[property(required, copy)]
    size: Property<(i32, i32)>,
    #[property(required, copy)]
    shown: Property<Option<(i32, i32, i32, i32)>>,
    /// Makes `arrange` fail after it has asked to show `shown`.
    #[property(required)]
    fail: Property<bool>,
    /// `arrange` cannot change the widget, so what it learns is stored outside of it.
    arranged: Arc<Mutex<Vec<Size>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Leaf {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl WidgetWithSizeHint for Leaf {
    fn size_hint(&self, _request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let (width, height) = self.size();
        Ok(size(width, height).into())
    }
}

impl WidgetWithLayout for Leaf {
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        self.arranged.lock().unwrap().push(ctx.size());
        if let Some((x, y, width, height)) = self.shown() {
            ctx.scroll_to_rect(rect(x, y, width, height));
        }
        if self.fail() {
            ctx.set_rect(&Key::from("missing"), Rect::default())?;
        }
        Ok(())
    }
}

/// Creates a window with a `Leaf` (`.p.0`) in a `Proxy`.
fn leaf_app(leaf: Leaf) -> App {
    app(window(vec![("p", Proxy::new(leaf.arc()).arc())]), "")
}

/// Sizes that the `Leaf` has been arranged with since the previous call.
fn take_arranged(app: &App) -> Vec<Size> {
    let leaf = app.ui().widget_at::<Leaf>(&".p.#0".parse().unwrap());
    mem::take(&mut *leaf.unwrap().arranged.lock().unwrap())
}

/// Makes the `Proxy` build another `Leaf` and updates the layout.
fn set_leaf(app: &mut App, leaf: Leaf) {
    let proxy = id(app, ".p");
    let widget = app.ui_mut().widget_mut(proxy).unwrap();
    widget.downcast_mut::<Proxy>().unwrap().content = leaf.arc();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, proxy).unwrap();
    app.update_layout();
}

#[test]
fn widget_with_content_is_told_its_size() {
    let mut app = leaf_app(Leaf::new((30, 10), None, false));
    assert_eq!(take_arranged(&app), [size(30, 10)]);
    // Nothing is modified.
    app.update_layout();
    assert_eq!(take_arranged(&app), []);

    set_leaf(&mut app, Leaf::new((40, 10), None, false));
    assert_eq!(take_arranged(&app), [size(40, 10)]);
    // The size hint is the size of the content.
    assert_eq!(hints(&mut app, ".p.#0", None), fixed_hints(40, 10));
}

#[test]
fn widget_with_content_is_arranged_again_when_it_could_have_changed() {
    let mut app = leaf_app(Leaf::new((30, 10), None, false));
    take_arranged(&app);
    // A handler of the widget could have changed what `arrange` depends on.
    let leaf = id(&app, ".p.#0");
    app.ui_mut().widget_mut(leaf).unwrap();
    app.update_layout();
    assert_eq!(take_arranged(&app), [size(30, 10)]);
}

#[test]
fn widget_with_content_is_arranged_again_when_another_part_of_it_is_shown() {
    let mut app = leaf_app(Leaf::new((30, 10), None, false));
    take_arranged(&app);
    resize(&mut app, "root", 20, 10);
    let geometry = *app.ui().geometry(id(&app, ".p.#0")).unwrap().unwrap();
    assert_eq!(geometry.rect(), rect(0, 0, 30, 10));
    assert_eq!(geometry.clip, rect(0, 0, 20, 10));
    assert_eq!(take_arranged(&app), [size(30, 10)]);
}

#[test]
fn widget_asks_to_show_its_part_when_it_is_arranged() {
    let mut app = leaf_app(Leaf::new((30, 10), None, false));
    assert_eq!(app.system_mut().take_scroll_requests(), []);

    set_leaf(&mut app, Leaf::new((30, 10), Some((5, 2, 1, 8)), false));
    let request = ScrollRequest {
        widget: id(&app, ".p.#0"),
        rect: Some(rect(5, 2, 1, 8)),
        only_closest: false,
    };
    assert_eq!(app.system_mut().take_scroll_requests(), [request]);

    // The widget is not arranged again.
    app.update_layout();
    assert_eq!(app.system_mut().take_scroll_requests(), []);
}

#[traced_test]
#[test]
fn requests_of_failed_arrange_are_discarded() {
    let mut app = leaf_app(Leaf::new((30, 10), None, false));
    set_leaf(&mut app, Leaf::new((30, 10), Some((5, 2, 1, 8)), true));
    assert!(logs_contain("failed to arrange the children of a widget"));
    assert_eq!(app.system_mut().take_scroll_requests(), []);
}

// Widgets that restrict the shown part of their children.

/// What `Peephole` has learned about `c`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Probed {
    content_rect: Rect,
    /// Preferred height of `c` for `Peephole::width`.
    height: PhysicalPixels,
    expanding_x: bool,
    expanding_y: bool,
}

/// Contains `c` that contains the text `t`. Only the part of `c` that is `inset` pixels
/// away from the boundary of the widget is shown, unless `inset` is negative.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithLayout)]
struct Peephole {
    #[property(required)]
    inset: Property<i32>,
    /// The width that the preferred height of `c` is requested for.
    #[property(required)]
    width: Property<i32>,
    #[property(required, copy)]
    text: Property<&'static str>,
    /// `arrange` cannot change the widget, so what it learns is stored outside of it.
    probed: Arc<Mutex<Option<Probed>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Peephole {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new().with_text(self.text()).arc();
        let content = Block::new().with_class("c").with_child(keyed("t", text))?;
        BuildOutput::new().with_child(content.with_key("c").arc())
    }
}

impl WidgetWithLayout for Peephole {
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        let c = Key::from("c");
        let missing = Key::from("missing");
        assert_eq!(ctx.preferred_height(&missing, 10.ppx()), None);
        assert_eq!(ctx.is_expanding(&missing, Axis::X), None);
        assert!(ctx.set_clip(&missing, None).is_err());

        *self.probed.lock().unwrap() = Some(Probed {
            content_rect: ctx.content_rect(),
            height: ctx.preferred_height(&c, self.width().ppx()).unwrap(),
            expanding_x: ctx.is_expanding(&c, Axis::X).unwrap(),
            expanding_y: ctx.is_expanding(&c, Axis::Y).unwrap(),
        });
        let inset = self.inset();
        if inset >= 0 {
            let (width, height) = (ctx.size().x().to_i32(), ctx.size().y().to_i32());
            let clip = rect(inset, inset, width - 2 * inset, height - 2 * inset);
            ctx.set_clip(&c, Some(clip))?;
        }
        Ok(())
    }
}

const LONG_TEXT: &str = "Hello world hello world";

/// Allows a text to be narrower than its content, so it can be wrapped.
const WRAPPING: &str = "Text:min { width: 40px }";

/// Creates a window with `Peephole` (`.p.0`) in a `Proxy`.
fn peephole_app(peephole: Peephole, css: &str) -> App {
    let proxy = Proxy::new(peephole.arc()).arc();
    app(window(vec![("p", proxy)]), css)
}

fn probed(app: &App) -> Probed {
    let peephole = app.ui().widget_at::<Peephole>(&".p.#0".parse().unwrap());
    peephole.unwrap().probed.lock().unwrap().unwrap()
}

fn geometry(app: &App, path: &str) -> Geometry {
    *app.ui().geometry(id(app, path)).unwrap().unwrap()
}

#[test]
fn widget_restricts_shown_part_of_its_child() {
    let app = peephole_app(
        Peephole::new(5, 100, "Hello"),
        ".c { width: 60px; height: 40px }",
    );
    let c = geometry(&app, ".p.#0.c");
    assert_eq!(c.rect(), rect(0, 0, 60, 40));
    assert_eq!(c.clip, rect(5, 5, 50, 30));
    let dump = app.ui().layout_dump();
    assert!(
        dump.contains(".p.#0.c 0,0 60x40 (shown: 5,5 50x30)\n"),
        "{dump}"
    );
}

#[test]
fn restriction_applies_to_content_of_child() {
    let app = peephole_app(
        Peephole::new(5, 100, "Hello"),
        ".c { width: 60px; height: 40px }",
    );
    let t = geometry(&app, ".p.#0.c.t");
    let (x, y) = (t.origin.x().to_i32(), t.origin.y().to_i32());
    let (width, height) = (t.size.x().to_i32(), t.size.y().to_i32());
    // The part of the text that is in the shown part of `c`, in the coordinates of `c`.
    let (left, top) = (x.max(5), y.max(5));
    let (right, bottom) = ((x + width).min(55), (y + height).min(35));
    assert!(left < right && top < bottom, "{t:?}");
    assert_eq!(t.clip, rect(left, top, right - left, bottom - top));
    assert_ne!(t.clip, t.rect());
}

#[test]
fn child_is_not_shown_when_restriction_is_empty() {
    let app = peephole_app(
        Peephole::new(30, 100, "Hello"),
        ".c { width: 60px; height: 40px }",
    );
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".p.#0.c 0,0 60x40 (not shown)\n"), "{dump}");
    assert!(geometry(&app, ".p.#0.c.t").clip.is_empty());
}

#[test]
fn child_without_restriction_is_cut_off_by_widget() {
    let app = peephole_app(
        Peephole::new(-1, 100, "Hello"),
        ".c { width: 60px; height: 40px }",
    );
    assert_eq!(geometry(&app, ".p.#0.c").clip, rect(0, 0, 60, 40));
}

#[test]
fn restriction_changes_when_widget_is_modified() {
    let mut app = peephole_app(
        Peephole::new(5, 100, "Hello"),
        ".c { width: 60px; height: 40px }",
    );
    let proxy = id(&app, ".p");
    let set_inset = |app: &mut App, inset: i32| {
        let widget = app.ui_mut().widget_mut(proxy).unwrap();
        let content = Peephole::new(inset, 100, "Hello").arc();
        widget.downcast_mut::<Proxy>().unwrap().content = content;
        let (ui, system) = app.ui_and_system_mut();
        ui.expand(system, proxy).unwrap();
        app.process_events().unwrap();
    };
    set_inset(&mut app, 10);
    assert_eq!(geometry(&app, ".p.#0.c").clip, rect(10, 10, 40, 20));
    set_inset(&mut app, -1);
    assert_eq!(geometry(&app, ".p.#0.c").clip, rect(0, 0, 60, 40));
}

#[test]
fn widget_gets_height_of_child_for_any_width() {
    let mut app = peephole_app(Peephole::new(-1, 80, LONG_TEXT), WRAPPING);
    let wrapped = probed(&app).height;
    assert!(wrapped >= 32.ppx(), "{wrapped:?}");
    assert_eq!(hints(&mut app, ".p.#0.c", Some(80)).preferred.y(), wrapped);
    // The child has its preferred width in the grid, so the text is not wrapped there.
    assert_eq!(geometry(&app, ".p.#0.c").size.y(), 16.ppx());

    let app = peephole_app(Peephole::new(-1, 1000, LONG_TEXT), WRAPPING);
    assert_eq!(probed(&app).height, 16.ppx());
}

#[test]
fn widget_is_arranged_again_when_height_of_child_changes() {
    let mut app = peephole_app(Peephole::new(-1, 80, LONG_TEXT), WRAPPING);
    let (proxy, peephole) = (id(&app, ".p"), id(&app, ".p.#0"));
    assert!(probed(&app).height >= 32.ppx());

    let layouts = log_layouts(app.ui_mut());
    let widget = app.ui_mut().widget_mut(proxy).unwrap();
    let content = Peephole::new(-1, 80, "Hello").arc();
    widget.downcast_mut::<Proxy>().unwrap().content = content;
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, proxy).unwrap();
    app.process_events().unwrap();
    assert!(layouts.take().contains(&peephole));
    assert_eq!(probed(&app).height, 16.ppx());
}

#[test]
fn widget_knows_which_children_take_extra_space() {
    let app = peephole_app(Peephole::new(-1, 80, "Hello"), "");
    let probed_fixed = probed(&app);
    assert!(!probed_fixed.expanding_x && !probed_fixed.expanding_y);

    let app = peephole_app(
        Peephole::new(-1, 80, "Hello"),
        ".c { size-policy-y: expanding }",
    );
    let probed_expanding = probed(&app);
    assert!(!probed_expanding.expanding_x && probed_expanding.expanding_y);
}

#[test]
fn widget_knows_its_area_inside_padding_and_border() {
    let app = peephole_app(
        Peephole::new(-1, 80, "Hello"),
        "
        .c { width: 60px; height: 40px }
        Peephole { padding: 3px 7px; border: 1px solid #000000 }
        ",
    );
    assert_eq!(geometry(&app, ".p.#0").size, size(76, 48));
    assert_eq!(probed(&app).content_rect, rect(8, 4, 60, 40));
    assert_eq!(geometry(&app, ".p.#0.c").rect(), rect(8, 4, 60, 40));
}

// Widgets that contain other widgets and replace their size hints.

/// What a `Frame` has been asked for: the width of the request and the hint of the grid.
type FrameRequest = (Option<i32>, SizeHint);

/// Contains `a` and `b` (see `SIZES`). Its preferred size is larger than the one
/// of its grid by `extra`, and its minimal size is the minimal size of `b`.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithSizeHint)]
struct Frame {
    #[property(required, copy)]
    extra: Property<i32>,
    /// Makes `size_hint` fail.
    #[property(required, copy)]
    fail: Property<bool>,
    /// `size_hint` cannot change the widget, so what it learns is stored outside of it.
    requests: Arc<Mutex<Vec<FrameRequest>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Frame {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new()
            .with_child(keyed("a", sized("a")))?
            .with_child(keyed("b", sized("b")))
    }
}

impl WidgetWithSizeHint for Frame {
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let width = request.width();
        let grid = request.default_hint();
        let record = (width.map(|width| width.to_i32()), grid);
        self.requests.lock().unwrap().push(record);
        if self.fail() {
            bail!("no size");
        }
        let missing = Key::from("missing");
        assert_eq!(request.child_width_hint(&missing), None);
        assert_eq!(request.child_height_hint(&missing, 10.ppx()), None);

        let b = Key::from("b");
        let b_width = request.child_width_hint(&b).unwrap();
        let extra = self.extra().ppx();
        let zero = 0.ppx();
        Ok(if width.is_none() {
            SizeHint {
                min: Size::new(b_width.min, zero),
                preferred: Size::new(grid.preferred.x() + extra, zero),
            }
        } else {
            let b_height = request.child_height_hint(&b, b_width.min).unwrap();
            SizeHint {
                min: Size::new(zero, b_height.min),
                preferred: Size::new(zero, grid.preferred.y() + extra),
            }
        })
    }
}

/// The minimal size of `b` of a `Frame`.
const FRAME_CSS: &str = ".b:min { width: 20px; height: 8px }";

/// Creates a window with a `Frame` (`.p.0`) in a `Proxy`.
fn frame_app(frame: Frame, css: &str) -> App {
    let proxy = Proxy::new(frame.arc()).arc();
    app(window(vec![("p", proxy)]), &format!("{FRAME_CSS}\n{css}"))
}

/// What the `Frame` has been asked for since the previous call, without repetitions.
fn take_frame_requests(app: &App) -> Vec<FrameRequest> {
    let frame = app.ui().widget_at::<Frame>(&".p.#0".parse().unwrap());
    let mut requests = mem::take(&mut *frame.unwrap().requests.lock().unwrap());
    requests.dedup();
    requests
}

fn frame_hints(min: (i32, i32), preferred: (i32, i32)) -> SizeHints {
    SizeHints {
        min: size(min.0, min.1),
        preferred: size(preferred.0, preferred.1),
        expanding_x: false,
        expanding_y: false,
    }
}

#[test]
fn container_replaces_its_size_hints() {
    let mut app = frame_app(Frame::new(5, false), "");
    // Without the widget, the hints would be 30x18 and 50x30.
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((20, 8), (55, 35))
    );
    assert_eq!(hints(&mut app, "root", None).preferred, size(55, 35));
    // The widgets are arranged in the grid as usual.
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".p.#0 0,0 55x35\n"), "{dump}");
    assert!(dump.contains(".p.#0.a 0,0 30x10\n"), "{dump}");
    assert!(dump.contains(".p.#0.b 0,10 50x20\n"), "{dump}");
}

#[test]
fn container_is_given_hint_of_its_grid_along_requested_axis() {
    let mut app = frame_app(Frame::new(5, false), "");
    let horizontal = SizeHint {
        min: size(30, 0),
        preferred: size(50, 0),
    };
    let vertical = SizeHint {
        min: size(0, 18),
        preferred: size(0, 30),
    };
    assert_eq!(
        take_frame_requests(&app),
        [(None, horizontal), (Some(55), vertical)]
    );
    hints(&mut app, ".p.#0", Some(70));
    assert_eq!(take_frame_requests(&app), [(Some(70), vertical)]);
}

#[test]
fn padding_and_border_of_container_are_added_to_its_size_hints() {
    let css = "
        Frame { padding: 3px 7px; border: 1px solid #000000 }
        Frame:min { padding: 1px 2px }
    ";
    let mut app = frame_app(Frame::new(5, false), css);
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((20 + 6, 8 + 4), (55 + 16, 35 + 8))
    );
    // The widget deals with what is inside its paddings and its border.
    let horizontal = SizeHint {
        min: size(30, 0),
        preferred: size(50, 0),
    };
    let vertical = SizeHint {
        min: size(0, 18),
        preferred: size(0, 30),
    };
    assert_eq!(
        take_frame_requests(&app),
        [(None, horizontal), (Some(55), vertical)]
    );
}

#[test]
fn container_knows_hints_of_child_that_is_not_in_grid() {
    let mut app = frame_app(Frame::new(5, false), ".b { position: absolute }");
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((20, 8), (35, 15))
    );
}

#[test]
fn size_hints_of_container_follow_its_children() {
    let mut app = frame_app(Frame::new(5, false), "");
    add_css(&mut app, ".b:min { width: 25px; height: 9px }");
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((25, 9), (55, 35))
    );
}

#[test]
fn size_hints_of_container_are_calculated_again_when_it_could_have_changed() {
    let mut app = frame_app(Frame::new(5, false), "");
    let frame = id(&app, ".p.#0");
    let widget = app.ui_mut().widget_mut(frame).unwrap();
    widget.downcast_mut::<Frame>().unwrap().extra.specify(8);
    app.update_layout();
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((20, 8), (58, 38))
    );
    assert_eq!(hints(&mut app, "root", None).preferred, size(58, 38));
}

#[traced_test]
#[test]
fn container_that_fails_has_size_hints_of_its_grid() {
    let mut app = frame_app(Frame::new(5, true), "");
    assert_eq!(
        hints(&mut app, ".p.#0", None),
        frame_hints((30, 18), (50, 30))
    );
    assert!(logs_contain("failed to calculate size hint: no size"));
}

// Widgets whose width depends on their height.

/// A widget whose content prefers the size `size` and can be lower. When it's lower
/// than that, it prefers to be wider by `extra`.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithSizeHint)]
struct Squeezed {
    #[property(required, copy)]
    size: Property<(i32, i32)>,
    #[property(required, copy)]
    extra: Property<i32>,
    /// The heights that `size_hint` has been asked for.
    /// It cannot change the widget, so they are stored outside of it.
    heights: Arc<Mutex<Vec<i32>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Squeezed {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl WidgetWithSizeHint for Squeezed {
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let (width, height) = self.size();
        let Some(request_height) = request.height() else {
            assert_eq!(request.unrestricted_hint(), SizeHint::default());
            return Ok(SizeHint {
                min: size(width, 0),
                preferred: size(width, height),
            });
        };
        self.heights.lock().unwrap().push(request_height.to_i32());
        assert_eq!(request.width(), None);
        let unrestricted = SizeHint {
            min: size(width, 0),
            preferred: size(width, 0),
        };
        assert_eq!(request.unrestricted_hint(), unrestricted);
        Ok(SizeHint {
            min: size(width, 0),
            preferred: size(width + self.extra(), 0),
        })
    }

    fn width_depends_on_height(&self) -> bool {
        true
    }
}

/// A `Squeezed` that prefers 40x60 and 50 pixels of width when it's lower.
fn squeezed() -> WidgetArc {
    Squeezed::new((40, 60), 10).arc()
}

/// Places the widgets of a window side by side.
const ROW_CSS: &str = "Window { grid-auto-flow: column }";

/// Creates a window with `widget` (`.s`) and a widget of the size 50x20 (`.z`)
/// to the right of it.
fn squeezed_app(widget: WidgetArc, css: &str) -> App {
    app(
        window(vec![("s", widget), ("z", sized("b"))]),
        &format!("{ROW_CSS}\n{css}"),
    )
}

/// The heights that the `Squeezed` at `path` has been asked for since the previous
/// call, without repetitions.
fn take_heights(app: &App, path: &str) -> Vec<i32> {
    let widget = app.ui().widget_at::<Squeezed>(&path.parse().unwrap());
    let mut heights = mem::take(&mut *widget.unwrap().heights.lock().unwrap());
    heights.sort();
    heights.dedup();
    heights
}

#[test]
fn widget_gets_width_for_its_restricted_height() {
    let mut app = squeezed_app(squeezed(), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 90x60\n\
        .s 0,0 40x60\n\
        .z 40,0 50x20\n"
    );
    resize(&mut app, "root", 120, 30);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 120x30\n\
        .s 0,0 50x30\n\
        .z 50,0 50x20\n"
    );
    assert_eq!(take_heights(&app, ".s"), [30]);
}

#[test]
fn height_that_is_not_smaller_than_preferred_does_not_restrict_widget() {
    let mut app = squeezed_app(squeezed(), "");
    for height in [60, 80] {
        resize(&mut app, "root", 120, height);
        let dump = app.ui().layout_dump();
        assert!(dump.contains(".s 0,0 40x60\n"), "{dump}");
        assert!(dump.contains(".z 40,0 50x20\n"), "{dump}");
    }
    // The widget is not asked.
    assert!(take_heights(&app, ".s").is_empty());
}

#[test]
fn hints_of_unrestricted_widgets_do_not_depend_on_height() {
    let mut app = squeezed_app(squeezed(), "");
    resize(&mut app, "root", 120, 30);
    let squeezed_hints = SizeHints {
        min: size(40, 0),
        preferred: size(40, 60),
        expanding_x: false,
        expanding_y: false,
    };
    assert_eq!(hints(&mut app, ".s", None), squeezed_hints);
    assert_eq!(hints(&mut app, "root", None).preferred, size(90, 60));
    // The window has its preferred size again.
    let root = id(&app, "root");
    app.resized(root, None).unwrap();
    let dump = app.ui().layout_dump();
    assert!(dump.starts_with("root 0,0 90x60\n.s 0,0 40x60\n"), "{dump}");
}

#[test]
fn widget_gets_width_for_height_if_there_is_space_for_it() {
    let mut app = squeezed_app(squeezed(), ".b:min { width: 0px }");
    // The widgets share the space according to their hints: the widget
    // that prefers to be wider takes a part of the space of the other one.
    resize(&mut app, "root", 90, 30);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 90x30\n\
        .s 0,0 48x30\n\
        .z 48,0 42x20\n"
    );
    // Without the restriction, both widgets have their preferred widths.
    resize(&mut app, "root", 90, 60);
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".s 0,0 40x60\n"), "{dump}");
    assert!(dump.contains(".z 40,0 50x20\n"), "{dump}");
}

#[test]
fn width_for_height_reaches_widget_through_containers() {
    let inner = layout(vec![("s", squeezed())]).arc();
    let outer = layout(vec![("i", inner), ("k", sized("a"))]).arc();
    let mut app = squeezed_app(outer, "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 90x70\n\
        .s 0,0 40x70\n\
        .s.i 0,0 40x60\n\
        .s.i.s 0,0 40x60\n\
        .s.k 0,60 30x10\n\
        .z 40,0 50x20\n"
    );
    // The containers ask for the width that the widget needs for the height
    // that it gets in them.
    resize(&mut app, "root", 120, 40);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 120x40\n\
        .s 0,0 50x40\n\
        .s.i 0,0 50x30\n\
        .s.i.s 0,0 50x30\n\
        .s.k 0,30 30x10\n\
        .z 50,0 50x20\n"
    );
    assert_eq!(take_heights(&app, ".s.i.s"), [30]);
    resize(&mut app, "root", 120, 70);
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".s 0,0 40x70\n"), "{dump}");
    assert!(dump.contains(".s.i.s 0,0 40x60\n"), "{dump}");
}

#[test]
fn width_set_by_stylesheet_does_not_depend_on_height() {
    let mut app = squeezed_app(squeezed(), "Squeezed { width: 45px }");
    resize(&mut app, "root", 120, 30);
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".s 0,0 45x30\n"), "{dump}");
    assert!(dump.contains(".z 45,0 50x20\n"), "{dump}");
}

#[test]
fn height_set_by_stylesheet_restricts_widget() {
    let mut app = squeezed_app(squeezed(), "Squeezed { height: 30px }");
    // The preferred size of the window is for the widths of the widgets
    // that nothing restricts.
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 90x30\n\
        .s 0,0 40x30\n\
        .z 40,0 50x20\n"
    );
    resize(&mut app, "root", 120, 30);
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".s 0,0 50x30\n"), "{dump}");
    assert!(dump.contains(".z 50,0 50x20\n"), "{dump}");
}

/// Contains a `Squeezed` (`s`). Its preferred size is larger than the one of its grid
/// by `extra`.
#[derive(Debug, Clone, Widget)]
#[provide_extensions(WidgetWithSizeHint)]
struct Wrapper {
    #[property(required, copy)]
    extra: Property<i32>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Wrapper {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new().with_child(keyed("s", squeezed()))
    }
}

impl WidgetWithSizeHint for Wrapper {
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let grid = request.default_hint();
        let (extra, zero) = (self.extra().ppx(), 0.ppx());
        let preferred = if request.width().is_none() {
            Size::new(grid.preferred.x() + extra, zero)
        } else {
            Size::new(zero, grid.preferred.y() + extra)
        };
        Ok(SizeHint {
            min: grid.min,
            preferred,
        })
    }
}

#[test]
fn container_that_replaces_its_size_hints_is_asked_for_width_for_height() {
    let mut app = squeezed_app(Wrapper::new(5).arc(), "");
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 95x65\n\
        .s 0,0 45x65\n\
        .s.s 0,0 40x60\n\
        .z 45,0 50x20\n"
    );
    // The hint of the grid is the one for the height.
    resize(&mut app, "root", 120, 30);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 120x30\n\
        .s 0,0 55x30\n\
        .s.s 0,0 50x30\n\
        .z 55,0 50x20\n"
    );
}

#[test]
fn width_for_height_follows_changes_of_widget() {
    let content = |height: i32, extra: i32| {
        let inner = layout(vec![("s", Squeezed::new((40, height), extra).arc())]);
        window(vec![("s", inner.arc()), ("z", sized("b"))]).arc()
    };
    let mut app = app(Proxy::new(content(60, 10)), ROW_CSS);
    resize(&mut app, ".#0", 120, 30);
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".#0.s.s 0,0 50x30\n"), "{dump}");
    assert!(dump.contains(".#0.z 50,0 50x20\n"), "{dump}");

    // The width for the height changes, and the other hints stay.
    set_content(&mut app, content(60, 25));
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".#0.s.s 0,0 65x30\n"), "{dump}");
    assert!(dump.contains(".#0.z 65,0 50x20\n"), "{dump}");
    assert_same_as_full_layout(&mut app, "extra");

    // The height doesn't restrict the widget anymore.
    set_content(&mut app, content(20, 25));
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".#0.s.s 0,0 40x20\n"), "{dump}");
    assert!(dump.contains(".#0.z 40,0 50x20\n"), "{dump}");
    assert_same_as_full_layout(&mut app, "not restricted");

    set_content(&mut app, content(60, 25));
    let dump = app.ui().layout_dump();
    assert!(dump.contains(".#0.s.s 0,0 65x30\n"), "{dump}");
    assert_same_as_full_layout(&mut app, "restricted again");
}

#[test]
fn width_for_height_is_stored() {
    let inner = layout(vec![("s", squeezed())]).arc();
    let mut app = squeezed_app(inner, "");
    resize(&mut app, "root", 120, 30);
    let (hint_log, layouts) = logs(&mut app);
    app.update_styles();
    app.update_layout();
    assert_eq!(hint_log.take(), []);
    assert_eq!(layouts.take(), []);

    // The widgets have the same sizes in a wider window.
    resize(&mut app, "root", 130, 30);
    assert_eq!(hint_log.take(), []);
    assert_eq!(layout_paths(&app, &layouts), ["root"]);

    resize(&mut app, "root", 130, 25);
    let (inner, widget) = (id(&app, ".s"), id(&app, ".s.s"));
    let kind = SizeHintKind::WidthForHeight(25.ppx());
    assert_eq!(hint_log.take(), [(widget, kind), (inner, kind)]);
}
