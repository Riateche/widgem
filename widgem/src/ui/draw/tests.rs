use {
    super::*,
    crate::{
        app::App,
        style::{Theme, WidgetWithStyle},
        test_widgets::{keyed, test_app_builder, test_font_path},
        widget::{Widget, WidgetArc},
        widgets::{Block, Image, Text, Window},
    },
};

/// Sizes of the widgets created by `sized`.
const SIZES: &str = "
    .a { width: 30px; height: 10px }
    .b { width: 50px; height: 20px }
";

const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];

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
fn sized(class: &'static str) -> Block {
    Block::new().with_class(class)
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

/// An image of the specified size filled with magenta.
fn image(width: u32, height: u32) -> Image {
    let mut pixmap = Pixmap::new(width, height).unwrap();
    pixmap.fill(Color::from_rgba8(255, 0, 255, 255));
    Image::new(pixmap.into())
}

fn id(app: &App, path: &str) -> WidgetId {
    app.ui().find(&path.parse().unwrap()).unwrap()
}

/// Draws the window at `path` into a pixmap of the specified size.
fn draw_at(app: &mut App, path: &str, width: u32, height: u32) -> Pixmap {
    let id = id(app, path);
    // The pixmap is filled, so its content doesn't matter.
    let mut pixmap = Pixmap::new(width, height).unwrap();
    pixmap.fill(Color::from_rgba8(1, 2, 3, 255));
    app.draw_window(id, &mut pixmap).unwrap();
    pixmap
}

/// Draws the root window into a pixmap of 100x60.
fn draw(app: &mut App) -> Pixmap {
    draw_at(app, "root", 100, 60)
}

/// Returns the red, green, blue and alpha components of a pixel.
fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let color = pixmap.pixel(x, y).unwrap();
    [color.red(), color.green(), color.blue(), color.alpha()]
}

/// Checks that the pixels of `rect` (left, top, width, height) have `inside` color
/// and all other pixels have `outside` color.
#[track_caller]
fn assert_rect(pixmap: &Pixmap, rect: (u32, u32, u32, u32), inside: [u8; 4], outside: [u8; 4]) {
    let (left, top, width, height) = rect;
    for y in 0..pixmap.height() {
        for x in 0..pixmap.width() {
            let is_inside = (left..left + width).contains(&x) && (top..top + height).contains(&y);
            let expected = if is_inside { inside } else { outside };
            assert_eq!(pixel(pixmap, x, y), expected, "{x},{y}");
        }
    }
}

// Window.

#[test]
fn window_without_background_is_white() {
    let mut app = app(window(vec![("a", sized("a").arc())]), "");
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), WHITE, WHITE);
}

#[test]
fn background_color_of_window_fills_whole_pixmap() {
    let mut app = app(
        window(vec![("a", sized("a").arc())]),
        "Window { background: #0000ff }",
    );
    assert_eq!(app.ui().layout_dump(), "root 0,0 30x10\n.a 0,0 30x10\n");
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), BLUE, BLUE);
}

#[test]
fn translucent_background_of_window_is_over_white() {
    let mut app = app(
        window(vec![("a", sized("a").arc())]),
        "Window { background: rgba(255, 0, 0, 0.5) }",
    );
    let pixmap = draw(&mut app);
    for (x, y) in [(5, 5), (90, 50)] {
        let [red, green, blue, alpha] = pixel(&pixmap, x, y);
        assert_eq!((red, alpha), (255, 255), "{x},{y}");
        assert!((120..136).contains(&green), "{green}");
        assert_eq!(green, blue);
    }
}

#[test]
fn gradient_of_window_takes_its_rect_over_white() {
    let mut app = app(
        window(vec![("b", sized("b").arc())]),
        "Window { background: linear-gradient(#ff0000 0%, #0000ff 100%) }",
    );
    let pixmap = draw(&mut app);
    let [red, _, blue, alpha] = pixel(&pixmap, 25, 0);
    assert!(red > 230 && blue < 25 && alpha == 255, "{red} {blue}");
    let [red, _, blue, _] = pixel(&pixmap, 25, 19);
    assert!(red < 25 && blue > 230, "{red} {blue}");
    assert_eq!(pixel(&pixmap, 50, 10), WHITE);
    assert_eq!(pixel(&pixmap, 25, 20), WHITE);
}

#[test]
fn pixmap_can_be_smaller_than_window() {
    let mut app = app(
        window(vec![("b", sized("b").arc())]),
        ".b { background: #ff0000 }",
    );
    let pixmap = draw_at(&mut app, "root", 10, 5);
    assert_rect(&pixmap, (0, 0, 10, 5), RED, WHITE);
}

#[test]
fn only_window_can_be_drawn() {
    let mut app = app(window(vec![("a", sized("a").arc())]), "");
    let a = id(&app, ".a");
    let mut pixmap = Pixmap::new(10, 10).unwrap();
    let error = app.draw_window(a, &mut pixmap).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} is not a Window"));
    assert!(
        app.draw_window(WidgetId::for_tests(100), &mut pixmap)
            .is_err()
    );
}

#[test]
fn window_in_window_is_drawn_separately() {
    let inner = window(vec![("b", sized("b").arc())]).with_class("inner");
    let mut app = app(
        window(vec![("a", sized("a").arc()), ("inner", inner.arc())]),
        "
        .inner { background: #ff0000 }
        .b { background: #00ff00 }
        ",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), WHITE, WHITE);

    let pixmap = draw_at(&mut app, ".inner", 100, 60);
    assert_rect(&pixmap, (0, 0, 50, 20), GREEN, RED);
}

// Background and border.

#[test]
fn background_takes_rect_of_widget() {
    let mut app = app(
        window(vec![("a", sized("a").arc()), ("b", sized("b").arc())]),
        ".b { background: #ff0000 }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 50x30\n.a 0,0 30x10\n.b 0,10 50x20\n"
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 10, 50, 20), RED, WHITE);
}

#[test]
fn border_is_drawn_around_background() {
    let mut app = app(
        window(vec![("b", sized("b").arc())]),
        ".b { background: #00ff00; border: 2px solid #ff0000 }",
    );
    let rect = app.ui().geometry(id(&app, ".b")).unwrap().unwrap().rect();
    let (right, bottom) = (rect.right().to_i32() as u32, rect.bottom().to_i32() as u32);
    let pixmap = draw(&mut app);
    for (x, y) in [
        (0, 5),
        (1, 5),
        (right - 1, 5),
        (right - 2, 5),
        (10, 0),
        (10, 1),
        (10, bottom - 1),
        (10, bottom - 2),
    ] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    for (x, y) in [(2, 2), (right - 3, bottom - 3), (10, 5)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
    assert_eq!(pixel(&pixmap, right, 5), WHITE);
    assert_eq!(pixel(&pixmap, 10, bottom), WHITE);
}

#[test]
fn border_can_have_different_sides() {
    let mut app = app(
        window(vec![("b", sized("b").arc())]),
        ".b { \
            background: #00ff00; \
            border: 2px solid #ff0000; \
            border-bottom-width: 0; \
            border-left-color: #0000ff; \
        }",
    );
    let rect = app.ui().geometry(id(&app, ".b")).unwrap().unwrap().rect();
    let (right, bottom) = (rect.right().to_i32() as u32, rect.bottom().to_i32() as u32);
    let pixmap = draw(&mut app);
    for (x, y) in [(10, 0), (10, 1), (right - 1, 5), (right - 2, bottom - 1)] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    for (x, y) in [(0, 5), (1, 5), (0, bottom - 1), (1, bottom - 1)] {
        assert_eq!(pixel(&pixmap, x, y), BLUE, "{x},{y}");
    }
    // The side without a border has the background.
    for (x, y) in [(10, 5), (10, bottom - 1), (2, bottom - 1)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
    assert_eq!(pixel(&pixmap, 10, bottom), WHITE);
}

#[test]
fn border_radius_rounds_corners() {
    let mut app = app(
        window(vec![("b", sized("b").arc())]),
        ".b { background: #00ff00; border: 1px solid #ff0000; border-radius: 6px }",
    );
    let pixmap = draw(&mut app);
    assert_eq!(pixel(&pixmap, 0, 0), WHITE);
    assert_eq!(pixel(&pixmap, 0, 10), RED);
    assert_eq!(pixel(&pixmap, 25, 10), GREEN);
}

#[test]
fn gradient_background_takes_rect_of_widget() {
    let mut app = app(
        window(vec![("a", sized("a").arc()), ("b", sized("b").arc())]),
        ".b { background: linear-gradient(#ff0000 0%, #0000ff 100%) }",
    );
    let pixmap = draw(&mut app);
    let [red, _, blue, _] = pixel(&pixmap, 25, 10);
    assert!(red > 230 && blue < 25, "{red} {blue}");
    let [red, _, blue, _] = pixel(&pixmap, 25, 29);
    assert!(red < 25 && blue > 230, "{red} {blue}");
    assert_eq!(pixel(&pixmap, 25, 9), WHITE);
    assert_eq!(pixel(&pixmap, 25, 30), WHITE);
}

// Order.

#[test]
fn widget_is_drawn_over_its_parent() {
    let outer = layout(vec![("a", sized("a").arc())]).with_class("outer");
    let mut app = app(
        window(vec![("outer", outer.arc())]),
        "
        Window { background: #0000ff }
        .outer { background: #ff0000; padding: 5px }
        .a { background: #00ff00 }
        ",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 40x20\n.outer 0,0 40x20\n.outer.a 5,5 30x10\n"
    );
    let pixmap = draw(&mut app);
    assert_eq!(pixel(&pixmap, 2, 2), RED);
    assert_eq!(pixel(&pixmap, 37, 17), RED);
    assert_eq!(pixel(&pixmap, 5, 5), GREEN);
    assert_eq!(pixel(&pixmap, 34, 14), GREEN);
    assert_eq!(pixel(&pixmap, 40, 10), BLUE);
}

#[test]
fn widgets_are_drawn_in_order_of_keys() {
    let mut app = app(
        window(vec![
            ("1", sized("b").arc()),
            ("2", sized("a").with_class("over").arc()),
            ("3", sized("a").with_class("top").arc()),
        ]),
        "
        .b { background: #ff0000 }
        .over { position: absolute; left: 10px; top: 5px; background: #00ff00 }
        .top { position: absolute; left: 30px; top: 10px; background: #0000ff }
        ",
    );
    let pixmap = draw(&mut app);
    assert_eq!(pixel(&pixmap, 5, 5), RED);
    assert_eq!(pixel(&pixmap, 15, 7), GREEN);
    assert_eq!(pixel(&pixmap, 35, 12), BLUE);
    assert_eq!(pixel(&pixmap, 45, 17), BLUE);
}

#[test]
fn widgets_are_drawn_in_order_of_sorting_keys() {
    let mut app = app(
        window(vec![
            ("1", sized("b").arc()),
            ("2", sized("a").with_class("over").with_sorting_key(2).arc()),
            ("3", sized("a").with_class("top").with_sorting_key(1).arc()),
        ]),
        "
        .b { background: #ff0000 }
        .over { position: absolute; left: 10px; top: 5px; background: #00ff00 }
        .top { position: absolute; left: 30px; top: 10px; background: #0000ff }
        ",
    );
    let pixmap = draw(&mut app);
    assert_eq!(pixel(&pixmap, 5, 5), RED);
    assert_eq!(pixel(&pixmap, 15, 7), GREEN);
    // `2` is drawn over `3`.
    assert_eq!(pixel(&pixmap, 35, 12), GREEN);
    assert_eq!(pixel(&pixmap, 45, 17), BLUE);
}

#[test]
fn widgets_are_drawn_in_the_order_in_which_they_are_added() {
    // The keys of the widgets do not matter.
    let mut app = app(
        window(vec![
            ("3", sized("b").arc()),
            ("2", sized("a").with_class("under").arc()),
            ("1", sized("a").with_class("top").arc()),
        ]),
        "
        .b { background: #ff0000 }
        .under { position: absolute; left: 10px; top: 5px; background: #00ff00 }
        .top { position: absolute; left: 30px; top: 10px; background: #0000ff }
        ",
    );
    let pixmap = draw(&mut app);
    assert_eq!(pixel(&pixmap, 5, 5), RED);
    assert_eq!(pixel(&pixmap, 15, 7), GREEN);
    // `1` is drawn over `2`.
    assert_eq!(pixel(&pixmap, 35, 12), BLUE);
    assert_eq!(pixel(&pixmap, 45, 17), BLUE);
}

// Clipping.

#[test]
fn widget_is_cut_off_by_its_parent() {
    let outer = layout(vec![("a", sized("a").arc())]).with_class("b");
    let mut app = app(
        window(vec![("outer", outer.arc()), ("space", sized("b").arc())]),
        ".a { position: absolute; left: 40px; top: 15px; background: #ff0000 }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 50x40\n\
         .outer 0,0 50x20\n\
         .outer.a 40,15 30x10 (shown: 40,15 10x5)\n\
         .space 0,20 50x20\n"
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (40, 15, 10, 5), RED, WHITE);
}

#[test]
fn widget_is_cut_off_by_window() {
    let mut app = app(
        window(vec![("a", sized("a").arc()), ("b", sized("b").arc())]),
        ".a { position: absolute; left: 40px; top: 15px; background: #ff0000 }",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (40, 15, 10, 5), RED, WHITE);
}

#[test]
fn widget_is_cut_off_by_all_ancestors() {
    let middle = layout(vec![("b", sized("b").arc())]).with_class("a");
    let outer = layout(vec![("middle", middle.arc())]).with_class("b");
    let mut app = app(
        window(vec![("outer", outer.arc()), ("space", sized("b").arc())]),
        "
        .a { position: absolute; left: 40px; top: 5px }
        .a > .b { position: absolute; left: -5px; top: -2px; background: #ff0000 }
        ",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 50x40\n\
         .outer 0,0 50x20\n\
         .outer.middle 40,5 30x10 (shown: 40,5 10x10)\n\
         .outer.middle.b -5,-2 50x20 (shown: 0,0 10x10)\n\
         .space 0,20 50x20\n"
    );
    let pixmap = draw(&mut app);
    // The widget takes 35,3 50x20. It's cut off by the left and the top
    // of its parent and by the right of the parent of its parent.
    assert_rect(&pixmap, (40, 5, 10, 10), RED, WHITE);
}

#[test]
fn widget_is_not_cut_off_by_its_own_rect() {
    let mut app = app(
        window(vec![("a", image(8, 6).arc()), ("b", sized("b").arc())]),
        "Image { width: 3px; height: 2px }",
    );
    assert_eq!(
        app.ui().layout_dump(),
        "root 0,0 50x22\n.a 0,0 3x2\n.b 0,2 50x20\n"
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 8, 6), MAGENTA, WHITE);
}

#[test]
fn widget_that_is_not_shown_is_not_drawn() {
    let outer = layout(vec![("image", image(8, 6).arc())]).with_class("a");
    let mut app = app(
        window(vec![("outer", outer.arc()), ("space", sized("b").arc())]),
        "Image { position: absolute; left: 30px; top: 0px }",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), WHITE, WHITE);
}

#[test]
fn hidden_widget_is_not_drawn() {
    let hidden = layout(vec![("image", image(8, 6).arc())]).with_class("hidden");
    let mut app = app(
        window(vec![("b", sized("b").arc()), ("hidden", hidden.arc())]),
        ".hidden { display: none; background: #ff0000 }",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), WHITE, WHITE);
}

// Content.

#[test]
fn image_is_drawn_at_its_position() {
    let mut app = app(
        window(vec![("a", sized("a").arc()), ("image", image(8, 6).arc())]),
        "",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 10, 8, 6), MAGENTA, WHITE);
}

#[test]
fn image_is_scaled_by_zoom() {
    let mut app = app(
        window(vec![("image", image(8, 6).arc())]),
        "Image { zoom: 2 }",
    );
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 16, 12), MAGENTA, WHITE);
}

#[test]
fn image_is_scaled_by_scale_of_window() {
    let mut app = test_app_builder(window(vec![("image", image(8, 6).arc())]))
        .with_theme(Theme::empty())
        .with_scale(1.5)
        .build()
        .unwrap();
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 12, 9), MAGENTA, WHITE);
}

/// Returns the bounding rect (left, top, right, bottom; the last two are not inclusive)
/// of the pixels that are not white.
fn drawn_rect(pixmap: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let mut rect: Option<(u32, u32, u32, u32)> = None;
    for y in 0..pixmap.height() {
        for x in 0..pixmap.width() {
            if pixel(pixmap, x, y) == WHITE {
                continue;
            }
            rect = Some(match rect {
                None => (x, y, x + 1, y + 1),
                Some((left, top, right, bottom)) => {
                    (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1))
                }
            });
        }
    }
    rect
}

#[test]
fn text_is_drawn_in_its_rect_with_its_color() {
    let mut app = app(
        window(vec![
            ("a", sized("a").arc()),
            ("text", Text::new().with_text("Hello").arc()),
        ]),
        "Text { color: #ff0000 }",
    );
    let rect = app
        .ui()
        .geometry(id(&app, ".text"))
        .unwrap()
        .unwrap()
        .rect();
    assert_eq!(rect.top().to_i32(), 10);
    let pixmap = draw(&mut app);
    let (left, top, right, bottom) = drawn_rect(&pixmap).unwrap();
    assert!(left as i32 >= rect.left().to_i32(), "{left}");
    assert!(top as i32 >= rect.top().to_i32(), "{top}");
    assert!(right as i32 <= rect.right().to_i32(), "{right}");
    assert!(bottom as i32 <= rect.bottom().to_i32(), "{bottom}");
    // The text takes most of the width.
    assert!(right - left > rect.size_x().to_i32() as u32 / 2);
    // Red over white.
    let mut has_dark = false;
    for color in pixmap.pixels() {
        assert_eq!((color.red(), color.alpha()), (255, 255));
        assert_eq!(color.green(), color.blue());
        has_dark |= color.green() < 128;
    }
    assert!(has_dark);
}

#[test]
fn text_is_cut_off_by_its_parent() {
    let outer = layout(vec![("text", Text::new().with_text("__________").arc())]).with_class("b");
    let mut app = app(
        window(vec![("outer", outer.arc()), ("space", sized("b").arc())]),
        "Text { position: absolute; left: 20px; top: 0px }",
    );
    let text = id(&app, ".outer.text");
    let rect = app.ui().geometry(text).unwrap().unwrap().rect();
    assert!(rect.right().to_i32() > 60, "{rect:?}");
    let pixmap = draw(&mut app);
    let (left, _, right, bottom) = drawn_rect(&pixmap).unwrap();
    assert!(left >= 20, "{left}");
    assert_eq!(right, 50);
    assert!(bottom <= 20, "{bottom}");
}

#[test]
fn text_is_not_drawn_without_fonts() {
    let mut app = test_app_builder(window(vec![
        ("a", sized("a").arc()),
        ("text", Text::new().with_text("Hello").arc()),
    ]))
    .with_theme(Theme::empty())
    .build()
    .unwrap();
    let pixmap = draw(&mut app);
    assert_rect(&pixmap, (0, 0, 0, 0), WHITE, WHITE);
}

#[test]
fn drawing_again_gives_the_same_result() {
    let outer = layout(vec![
        ("image", image(8, 6).arc()),
        ("text", Text::new().with_text("Hello").arc()),
    ])
    .with_class("outer");
    let mut app = app(
        window(vec![("outer", outer.arc())]),
        "
        Window { background: #cccccc }
        .outer { background: #00ff00; border: 2px solid #ff0000; padding: 3px }
        ",
    );
    let first = draw(&mut app);
    assert_eq!(draw(&mut app).data(), first.data());
    // Drawing doesn't change the layout.
    let dump = app.ui().layout_dump();
    app.update_styles();
    app.update_layout();
    assert_eq!(app.ui().layout_dump(), dump);
    assert_eq!(draw(&mut app).data(), first.data());
}
