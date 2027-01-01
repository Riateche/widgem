//! Tests of the layout of the built-in widgets with the built-in theme.

use crate::{
    app::App,
    style::WidgetWithStyle,
    test_widgets::{keyed, test_app_builder, test_font_path},
    tree::WidgetId,
    types::{PpxSuffix, Rect, Size},
    widget::{Widget, WidgetArc},
    widgets::{Block, Button, Text, TextInput, Window},
};

/// Height of a line of text in the built-in theme.
const LINE: i32 = 18;

/// Creates an application with a font, with the built-in theme
/// and the specified stylesheet.
fn app(root: impl Widget, css: &str) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn window(children: Vec<(&'static str, WidgetArc)>) -> Window {
    let mut window = Window::new("window");
    for (key, child) in children {
        window = window.with_child(keyed(key, child)).unwrap();
    }
    window
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Block {
    let mut layout = Block::new();
    for (key, child) in children {
        layout = layout.with_child(keyed(key, child)).unwrap();
    }
    layout
}

fn id(app: &App, path: &str) -> WidgetId {
    app.ui().find(&path.parse().unwrap()).unwrap()
}

/// Returns the width of the widget at `path`.
fn width(app: &App, path: &str) -> i32 {
    let geometry = app.ui().geometry(id(app, path)).unwrap().unwrap();
    geometry.size.x().to_i32()
}

/// Returns the minimal and the preferred size of the widget at `path`.
fn hints(app: &mut App, path: &str) -> ((i32, i32), (i32, i32)) {
    let id = id(app, path);
    let (tree, system) = app.ui_and_system_mut();
    let hints = tree.size_hint(system, id, None).unwrap();
    (
        (hints.min.x().to_i32(), hints.min.y().to_i32()),
        (hints.preferred.x().to_i32(), hints.preferred.y().to_i32()),
    )
}

/// Sets the size of the root window and updates the layout.
fn resize(app: &mut App, width: i32, height: i32) {
    let root = app.ui().root();
    let size = Size::new(width.ppx(), height.ppx());
    app.resized(root, Some(size)).unwrap();
}

#[test]
fn text_uses_font_of_theme() {
    let app = app(
        window(vec![("t", Text::new().with_text("Submit").arc())]),
        "",
    );
    let text = width(&app, ".t");
    assert!(text > 20, "{text}");
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {text}x{LINE}\n\
            .t 0,0 {text}x{LINE}\n"
        )
    );
}

#[test]
fn button_with_text() {
    let mut app = app(window(vec![("b", Button::new("Submit").arc())]), "");
    let text = width(&app, ".b.text");
    // The text is surrounded by a padding of 4 and a border of 1.
    let button = format!("{}x{}", text + 10, LINE + 10);
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {button}\n\
            .b 0,0 {button}\n\
            .b.icon 0,0 0x0 (not shown)\n\
            .b.text 5,5 {text}x{LINE}\n"
        )
    );
    // The minimal padding is 0 vertically and 1 horizontally.
    assert_eq!(
        hints(&mut app, ".b"),
        ((text + 4, LINE + 2), (text + 10, LINE + 10))
    );
}

#[test]
fn button_with_icon_and_text() {
    let icon = tiny_skia::Pixmap::new(16, 12).unwrap();
    let button = Button::new("Submit").with_icon(icon.into());
    let app = app(window(vec![("b", button.arc())]), "");
    let text = width(&app, ".b.text");
    // The icon and the text are separated by a gap of 4.
    let button = format!("{}x{}", text + 30, LINE + 10);
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {button}\n\
            .b 0,0 {button}\n\
            .b.icon 5,5 16x12\n\
            .b.text 25,5 {text}x{LINE}\n"
        )
    );
}

#[test]
fn button_keeps_its_size_in_larger_window() {
    let mut app = app(window(vec![("b", Button::new("Submit").arc())]), "");
    let text = width(&app, ".b.text");
    resize(&mut app, 200, 100);
    let button = format!("{}x{}", text + 10, LINE + 10);
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 200x100\n\
            .b 0,0 {button}\n\
            .b.icon 0,0 0x0 (not shown)\n\
            .b.text 5,5 {text}x{LINE}\n"
        )
    );
}

#[test]
fn content_of_stretched_button_is_centered() {
    let mut app = app(
        window(vec![("b", Button::new("Submit").arc())]),
        "
        Button { size-policy-x: expanding; size-policy-y: expanding }
        ",
    );
    let text = width(&app, ".b.text");
    resize(&mut app, 200, 100);
    let x = 5 + (190 - text) / 2;
    let y = 5 + (90 - LINE) / 2;
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 200x100\n\
            .b 0,0 200x100\n\
            .b.icon 0,0 0x0 (not shown)\n\
            .b.text {x},{y} {text}x{LINE}\n"
        )
    );
}

#[test]
fn button_shrinks_to_its_minimal_size() {
    let mut app = app(window(vec![("b", Button::new("Submit").arc())]), "");
    let text = width(&app, ".b.text");
    resize(&mut app, text + 4, LINE + 2);
    let button = format!("{}x{}", text + 4, LINE + 2);
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {button}\n\
            .b 0,0 {button}\n\
            .b.icon 0,0 0x0 (not shown)\n\
            .b.text 2,1 {text}x{LINE}\n"
        )
    );
}

#[test]
fn text_input() {
    let mut app = app(window(vec![("i", TextInput::new().arc())]), "");
    // The width is 10em, and the font size is 13px. The text is surrounded
    // by a padding of 3 and a border of 1. A text that is narrower takes
    // the whole area inside them.
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 130x{height}\n\
            .i 0,0 130x{height}\n\
            .i.#0 4,4 122x{LINE}\n",
            height = LINE + 8
        )
    );
    // The minimal width is 2em, and the minimal vertical padding is 0.
    assert_eq!(hints(&mut app, ".i"), ((26, LINE + 2), (130, LINE + 8)));
}

#[test]
fn text_input_with_long_value_keeps_its_width() {
    let value = "A value that is much longer than the input";
    let app = app(
        window(vec![("i", TextInput::new().with_value(value).arc())]),
        "",
    );
    let text = width(&app, ".i.#0");
    assert!(text > 130, "{text}");
    assert_eq!(width(&app, ".i"), 130);
    // The text is not wrapped. The part of it that is inside the padding
    // and the border is shown: the input has the focus, so it's the start of the text,
    // where the cursor is.
    let geometry = app.ui().geometry(id(&app, ".i.#0")).unwrap().unwrap();
    assert_eq!(
        geometry.clip,
        Rect::from_xywh(4.ppx(), 4.ppx(), 122.ppx(), LINE.ppx())
    );
    let rect = geometry.rect();
    assert_eq!(rect.left(), 4.ppx(), "{rect:?}");
    assert!(rect.right() > 126.ppx(), "{rect:?}");
}

#[test]
fn text_input_follows_font_size() {
    let app = app(
        window(vec![("i", TextInput::new().arc())]),
        "TextInput { font-size: 20px; line-height: 30px }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 200x38\n\
        .i 0,0 200x38\n\
        .i.#0 4,4 192x30\n"
    );
}

#[test]
fn form() {
    let form = layout(vec![
        ("1", Text::new().with_text("User name:").arc()),
        ("2", TextInput::new().with_class("field").arc()),
        (
            "3",
            Text::new()
                .with_text("Multiline label\nSecond line")
                .with_class("field")
                .arc(),
        ),
        ("4", Text::new().with_text("Comment:").arc()),
        ("5", TextInput::new().with_class("field").arc()),
        ("6", Button::new("Submit").with_class("field").arc()),
    ]);
    let app = app(
        window(vec![("f", form.arc())]),
        "
        Window { padding: 10px }
        .field { grid-column-start: 2 }
        ",
    );
    let label = width(&app, r#".f."1""#);
    let short_label = width(&app, r#".f."4""#);
    let multiline = width(&app, r#".f."3""#);
    let button_text = width(&app, r#".f."6".text"#);
    assert!(short_label < label, "{short_label} {label}");
    assert!(multiline < 130, "{multiline}");

    // The gaps are 7. The rows have the heights of an input (26),
    // of two lines (36), of an input (26) and of a button (28).
    let field_x = label + 7;
    let form_size = format!("{}x137", field_x + 130);
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {window_width}x157\n\
            .f 10,10 {form_size}\n\
            .f.\"1\" 0,0 {label}x{LINE}\n\
            .f.\"2\" {field_x},0 130x26\n\
            .f.\"2\".#0 4,4 122x{LINE}\n\
            .f.\"3\" {field_x},33 {multiline}x36\n\
            .f.\"4\" 0,76 {short_label}x{LINE}\n\
            .f.\"5\" {field_x},76 130x26\n\
            .f.\"5\".#0 4,4 122x{LINE}\n\
            .f.\"6\" {field_x},109 {button_width}x28\n\
            .f.\"6\".icon 0,0 0x0 (not shown)\n\
            .f.\"6\".text 5,5 {button_text}x{LINE}\n",
            window_width = field_x + 150,
            button_width = button_text + 10,
        )
    );
}

#[test]
fn form_shrinks_gaps_and_inputs() {
    let form = layout(vec![
        ("1", Text::new().with_text("User name:").arc()),
        ("2", TextInput::new().with_class("field").arc()),
    ]);
    let mut app = app(
        window(vec![("f", form.arc())]),
        ".field { grid-column-start: 2 }",
    );
    let label = width(&app, r#".f."1""#);
    // The minimal gap is 1, and the minimal width of an input is 2em.
    assert_eq!(
        hints(&mut app, ".f"),
        ((label + 1 + 26, LINE + 2), (label + 7 + 130, LINE + 8))
    );
    resize(&mut app, label + 1 + 26, LINE + 2);
    // The text is shown inside the horizontal padding that the input has
    // when there is enough space. The vertical padding is reduced.
    assert_eq!(
        app.ui().layout_dump(),
        format!(
            "\
            root 0,0 {form_size}\n\
            .f 0,0 {form_size}\n\
            .f.\"1\" 0,0 {label}x{LINE}\n\
            .f.\"2\" {field_x},0 26x{height}\n\
            .f.\"2\".#0 4,1 18x{LINE}\n",
            form_size = format!("{}x{}", label + 27, LINE + 2),
            field_x = label + 1,
            height = LINE + 2,
        )
    );
}

#[test]
fn horizontal_and_vertical_blocks() {
    let cell = || Block::new().with_class("cell").arc();
    let block = |block: Block| {
        block
            .with_child(keyed("1", cell()))
            .unwrap()
            .with_child(keyed("2", cell()))
            .unwrap()
            .arc()
    };
    let css = "
        Window, Block { gap: 0 }
        Window:min, Block:min { gap: 0 }
        .cell { width: 30px; height: 20px }
    ";
    let app = app(
        window(vec![
            ("h", block(Block::horizontal())),
            ("v", block(Block::vertical())),
        ]),
        css,
    );
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 60x60\n\
        .h 0,0 60x20\n\
        .h.\"1\" 0,0 30x20\n\
        .h.\"2\" 30,0 30x20\n\
        .v 0,20 30x40\n\
        .v.\"1\" 0,0 30x20\n\
        .v.\"2\" 0,20 30x20\n"
    );
}

#[test]
fn row_with_collapsed_borders() {
    let cell = || Block::new().with_class("cell").arc();
    let row = |count: i32| {
        let mut row = Block::horizontal().with_class("row");
        for key in 1..=count {
            row = row.with_child(keyed(key, cell())).unwrap();
        }
        row.arc()
    };
    let css = "
        .row { gap: 0; border-collapse: collapse }
        .row:min { gap: 0 }
        .cell { border: 2px solid black; width: 30px; height: 20px }
    ";
    let app = app(window(vec![("r", row(3))]), css);
    // The borders of adjacent cells are in the same place.
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 86x20\n\
        .r 0,0 86x20\n\
        .r.1 0,0 30x20\n\
        .r.2 28,0 30x20\n\
        .r.3 56,0 30x20\n"
    );

    let separate = css.replace("collapse }", "separate }");
    let app = self::app(window(vec![("r", row(2))]), &separate);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 60x20\n\
        .r 0,0 60x20\n\
        .r.1 0,0 30x20\n\
        .r.2 30,0 30x20\n"
    );
}

#[test]
fn collapsed_borders_use_sides_between_cells() {
    let cell = || Block::new().with_class("cell").arc();
    let cells = |block: Block| {
        block
            .with_class("cells")
            .with_child(cell())
            .unwrap()
            .with_child(cell())
            .unwrap()
            .arc()
    };
    let css = "
        .cells { gap: 0; border-collapse: collapse }
        .cells:min { gap: 0 }
        .cell { border-left: 2px solid black; border-top: 3px solid black; width: 30px; height: 20px }
    ";
    // The cells of a row overlap by the width of the left border.
    let app = app(window(vec![("c", cells(Block::horizontal()))]), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 58x20\n\
        .c 0,0 58x20\n\
        .c.#0 0,0 30x20\n\
        .c.#1 28,0 30x20\n"
    );
    // The cells of a column overlap by the width of the top border.
    let app = self::app(window(vec![("c", cells(Block::vertical()))]), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x37\n\
        .c 0,0 30x37\n\
        .c.#0 0,0 30x20\n\
        .c.#1 0,17 30x20\n"
    );
}

#[test]
fn border_takes_space_on_its_sides() {
    let content = Block::new().with_class("content").arc();
    let frame = |class: &'static str| {
        window(vec![(
            "f",
            layout(vec![("c", content.clone())]).with_class(class).arc(),
        )])
    };
    let css = "
        .frame { border-top: 2px solid black; border-left: 4px solid black; padding: 1px }
        .base { border-bottom: 2px solid black }
        .ignoring { border-bottom: 2px solid black; layout-ignores-border: true }
        .content { width: 30px; height: 20px }
    ";
    let app = app(frame("frame"), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 36x24\n\
        .f 0,0 36x24\n\
        .f.c 5,3 30x20\n"
    );
    let app = self::app(frame("base"), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x22\n\
        .f 0,0 30x22\n\
        .f.c 0,0 30x20\n"
    );
    // The content is over the border.
    let app = self::app(frame("ignoring"), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 30x20\n\
        .f 0,0 30x20\n\
        .f.c 0,0 30x20\n"
    );
}

#[test]
fn container_that_ignores_its_border() {
    let content = Block::new().with_class("content").arc();
    let frame = |class: &'static str| {
        window(vec![(
            "f",
            layout(vec![("c", content.clone())]).with_class(class).arc(),
        )])
    };
    let css = "
        .frame { border: 2px solid black; padding: 3px }
        .ignoring { border: 2px solid black; padding: 3px; layout-ignores-border: true }
        .content { width: 30px; height: 20px }
    ";
    let app = app(frame("frame"), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 40x30\n\
        .f 0,0 40x30\n\
        .f.c 5,5 30x20\n"
    );
    let app = self::app(frame("ignoring"), css);
    assert_eq!(
        app.ui().layout_dump(),
        "\
        root 0,0 36x26\n\
        .f 0,0 36x26\n\
        .f.c 3,3 30x20\n"
    );
}
