use {
    super::*,
    crate::{
        app::App,
        input::KeyboardInput,
        key::{Key, KeyPath},
        shortcut::standard_shortcuts,
        style::{Theme, WidgetWithStyle},
        test_widgets::{
            KeyCode, Proxy, UpdateForTests, accessibility_tree, advance_time, built_children,
            key_input, move_mouse_to, shortcut_press, test_app_builder, test_app_with_font,
            test_font_path,
        },
        types::{Point, PpxSuffix, Rect, Size},
        widget::{TypeMismatch, UpdateFlags},
        widgets::{Block, Window},
    },
    derive_more::Debug,
    std::{collections::BTreeSet, time::Duration},
    winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, ElementState, MouseScrollDelta, TouchPhase},
        keyboard::NamedKey,
    },
};

/// Builds a window with a text area whose value is specified (as `notes`)
/// and with another one, and records the values reported by `value_change_requested`.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    notes: String,
    edits: Vec<String>,
    /// Whether the lines of `notes` are not wrapped.
    no_wrap: bool,
    /// Whether `notes` grows to fit its text horizontally and vertically.
    grow: (bool, bool),
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn notes_edited(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.edits.push(value.clone());
        self.notes = value;
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut notes = TextArea::new()
            .with_value(&self.notes)
            .with_grow_to_fit_x(self.grow.0)
            .with_grow_to_fit_y(self.grow.1)
            .on_value_change_requested(ctx, Self::notes_edited);
        if self.no_wrap {
            notes = notes.with_wrap(Wrap::None);
        }
        Ok(Window::new("window")
            .with_child(notes.with_key("notes").arc())?
            .with_child(TextArea::new().with_key("other").arc())?
            .arc()
            .into())
    }
}

const NOTES: &str = ".#0.notes";
const OTHER: &str = ".#0.other";
/// Path of the `Text` of a text area relative to the area.
const TEXT: &str = ".#0.0";

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn host(app: &App) -> &Host {
    app.ui().widget_at::<Host>(&path("root")).unwrap()
}

fn value<'a>(app: &'a App, at: &str) -> &'a str {
    app.ui().widget_at::<TextArea>(&path(at)).unwrap().value()
}

/// Sends a key press to the widget at the path. Returns whether it's consumed.
fn press(app: &mut App, at: &str, input: KeyboardInput) -> bool {
    app.keyboard_input(&path(at), input).unwrap()
}

fn type_text(app: &mut App, at: &str, text: &str) {
    for char in text.chars() {
        let key = key_input(KeyCode::Char(char), ElementState::Pressed);
        assert!(press(app, at, key));
    }
}

fn enter() -> KeyboardInput {
    shortcut_press(&standard_shortcuts().insert_paragraph_separator)
}

#[test]
fn with_value() {
    assert_eq!(TextArea::new().value(), "");
    assert_eq!(TextArea::new().with_value("a\nb").value(), "a\nb");
}

#[test]
fn update_takes_specified_value_and_retains_unspecified_one() {
    let mut area = TextArea::new().with_value("old");
    let flags = area
        .update_for_tests(&TextArea::new().with_value("new"))
        .unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!(area.value(), "new");

    let mut area = TextArea::new();
    area.value.set_or_emit("typed".into());
    assert!(area.update_for_tests(&TextArea::new()).unwrap().is_empty());
    assert_eq!(area.value(), "typed");
    assert_eq!(
        area.update_for_tests(&Text::new().with_text("a")),
        Err(TypeMismatch)
    );
}

#[test]
fn builds_editable_multiline_text() {
    let area = TextArea::new().with_value("a\nb");
    let children = built_children(&area);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::auto(0)]);
    let scroll = children.get(&Key::auto(0)).unwrap();
    let scroll = scroll.downcast_ref::<ScrollArea>().unwrap();
    // The text is wrapped at the width of the scroll area.
    assert!(!scroll.allow_expand_x());
    let text = scroll.content().downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "a\nb");
    assert!(text.is_editable());
    assert!(text.is_multiline());
    // The area receives the focus, and the text handles the keys.
    assert!(!text.is_focusable());
    assert!(area.is_focusable());
    assert_eq!(area.key_event_delegate(), Some(path(TEXT)));
}

#[test]
fn tree_shape() {
    let app = test_app_with_font(Host::new());
    let dump = app.ui().dump();
    // The parts of the scroll bars are left out.
    let paths: Vec<_> = dump
        .lines()
        .map(|line| line.split(" {").next().unwrap())
        .filter(|line| !line.contains(".#0.2."))
        .collect();
    assert_eq!(
        paths,
        [
            "root Host",
            ".#0 Window",
            ".#0.notes TextArea",
            ".#0.notes.#0 ScrollArea",
            ".#0.notes.#0.0 Text",
            ".#0.notes.#0.2 ScrollBar",
            ".#0.other TextArea",
            ".#0.other.#0 ScrollArea",
            ".#0.other.#0.0 Text",
            ".#0.other.#0.2 ScrollBar",
        ]
    );
}

#[test]
fn enter_starts_new_line() {
    let mut app = test_app_with_font(Host::new());
    type_text(&mut app, NOTES, "ab");
    assert!(press(&mut app, NOTES, enter()));
    type_text(&mut app, NOTES, "c");
    assert_eq!(value(&app, NOTES), "ab\nc");
    assert_eq!(host(&app).notes, "ab\nc");
    assert_eq!(host(&app).edits, ["a", "ab", "ab\n", "ab\nc"]);
    let text = app.ui().widget_at::<Text>(&path(&format!("{NOTES}{TEXT}")));
    assert_eq!(text.unwrap().text(), "ab\nc");
}

#[test]
fn keys_of_lines_are_handled() {
    let mut app = test_app_with_font(Host::new());
    type_text(&mut app, NOTES, "ab");
    press(&mut app, NOTES, enter());
    type_text(&mut app, NOTES, "cd");
    // The next key is typed at the end of the first line.
    let up = shortcut_press(&standard_shortcuts().move_to_previous_line);
    assert!(press(&mut app, NOTES, up));
    type_text(&mut app, NOTES, "x");
    assert_eq!(value(&app, NOTES), "abx\ncd");
}

#[test]
fn unspecified_value_is_kept_by_area() {
    let mut app = test_app_with_font(Host::new());
    type_text(&mut app, OTHER, "a");
    press(&mut app, OTHER, enter());
    type_text(&mut app, OTHER, "b");
    assert_eq!(value(&app, OTHER), "a\nb");
    // The other area is not affected, and its handler is not called.
    assert_eq!(value(&app, NOTES), "");
    assert!(host(&app).edits.is_empty());
}

#[test]
fn tab_moves_focus_to_next_widget() {
    let mut app = test_app_with_font(Host::new());
    let window = app.ui().find(&path(".#0")).unwrap();
    let focused = |app: &App| {
        let focused = app.ui().focused_widget(window).unwrap();
        app.ui().path_of(focused).unwrap().to_string()
    };
    assert_eq!(focused(&app), NOTES);
    assert!(app.ui().is_ime_allowed(window));
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    assert!(!press(&mut app, NOTES, tab.clone()));
    app.window_keyboard_input(window, tab).unwrap();
    assert_eq!(focused(&app), OTHER);
    assert_eq!(value(&app, NOTES), "");

    // The focused area receives the keys of the window.
    app.window_keyboard_input(window, enter()).unwrap();
    assert_eq!(value(&app, OTHER), "\n");
}

// Accessibility.

/// Creates an application without a theme whose root widget is a window
/// with an empty `TextArea` at `.a` that has a padding.
fn padded_app() -> App {
    let window = Window::new("window")
        .with_child(TextArea::new().with_key("a").arc())
        .unwrap();
    test_app_builder(window)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css("TextArea { width: 100px; padding: 4px }")
        .unwrap()
        .build()
        .unwrap()
}

#[test]
fn accessibility_delegate_is_text() {
    let mut widget = TextArea::new();
    assert_eq!(widget.accessibility_delegate(), Some(path(TEXT)));
    assert!(widget.as_widget_with_accessibility().is_some());
    assert!(widget.as_widget_with_accessibility_mut().is_some());
    assert!(widget.accessibility.is_enabled());
}

#[test]
fn node_of_text_has_bounds_of_widget() {
    let mut app = padded_app();
    let tree = accessibility_tree(&mut app, &path("root"));
    // The runs have the position of the text. The scroll bar is not shown.
    assert_eq!(
        tree,
        "tree root=root\n\
         root: Window label=\"window\" children=[.a.#0.0, .a.#0.2]\n\
         .a.#0.0: MultilineTextInput value=\"\" bounds=0,0 100x24 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=4,4 1x16\n\
         .a.#0.2: ScrollBar bounds=4,4 0x0 actions=[SetValue]\n\
         focus=.a.#0.0\n"
    );
}

// Scrolling.

/// Vertical scroll position of the scroll area of the text area at the path.
fn scroll_y(app: &App, at: &str) -> i32 {
    let scroll = path(&format!("{at}.#0"));
    app.ui()
        .widget_at::<ScrollArea>(&scroll)
        .unwrap()
        .scroll_y()
}

/// Position of the text of the text area at the path and of its shown part,
/// in the coordinates of the scroll area.
fn text_rects(app: &App, at: &str) -> (Rect, Rect) {
    let text = app.ui().find(&path(&format!("{at}{TEXT}"))).unwrap();
    let geometry = app.ui().geometry(text).unwrap().unwrap();
    (geometry.rect(), geometry.clip)
}

/// Types the specified number of lines into the text area at the path.
fn type_lines(app: &mut App, at: &str, count: usize) {
    for _ in 0..count {
        type_text(app, at, "a");
        assert!(press(app, at, enter()));
    }
}

/// Scrolls with the mouse wheel by a distance in pixels over the text area at the path.
/// A positive distance moves the text down.
fn wheel(app: &mut App, at: &str, distance: f64) {
    move_mouse_to(app, &path(at));
    let window = app.ui().find(&path(".#0")).unwrap();
    let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, distance));
    app.mouse_wheel(window, DeviceId::dummy(), delta, TouchPhase::Moved)
        .unwrap();
}

#[test]
fn text_takes_the_whole_scroll_area() {
    let app = test_app_with_font(Host::new());
    let scroll = app.ui().find(&path(&format!("{NOTES}.#0"))).unwrap();
    let geometry = app.ui().geometry(scroll).unwrap().unwrap();
    // The area is 130 wide, with a border of 1. The paddings are inside the text.
    assert_eq!(geometry.origin, Point::new(1.ppx(), 1.ppx()));
    let size = geometry.size;
    assert_eq!(size.x(), 128.ppx());
    assert!(size.y() > 50.ppx(), "{size:?}");
    // A press below the last line reaches the text.
    let whole = Rect::from_pos_size(Point::default(), size);
    assert_eq!(text_rects(&app, NOTES), (whole, whole));
    assert_eq!(scroll_y(&app, NOTES), 0);
}

#[test]
fn text_higher_than_area_is_scrolled_to_cursor() {
    let mut app = test_app_with_font(Host::new());
    type_lines(&mut app, NOTES, 10);
    let scroll = scroll_y(&app, NOTES);
    assert!(scroll > 0);
    let (text, shown) = text_rects(&app, NOTES);
    assert_eq!(text.top().to_i32(), -scroll);
    // The last line, where the cursor is, is shown.
    assert_eq!(shown.bottom(), text.bottom());
    assert!(shown.top() > text.top());
    // The other area is not affected.
    assert_eq!(scroll_y(&app, OTHER), 0);

    let start = shortcut_press(&standard_shortcuts().move_to_start_of_document);
    assert!(press(&mut app, NOTES, start));
    assert_eq!(scroll_y(&app, NOTES), 0);
    let (text, shown) = text_rects(&app, NOTES);
    assert_eq!(shown.top(), text.top());
    assert!(shown.bottom() < text.bottom());
}

#[test]
fn cursor_is_shown_when_scroll_bar_makes_text_narrower() {
    let mut app = test_app_with_font(Host::new());
    let mut widths = BTreeSet::new();
    // The text is wrapped. Its last line, where the cursor is, is always shown.
    for count in 0..40 {
        type_text(&mut app, NOTES, "word");
        let space = key_input(KeyCode::Space, ElementState::Pressed);
        assert!(press(&mut app, NOTES, space));
        let (text, shown) = text_rects(&app, NOTES);
        assert_eq!(shown.bottom(), text.bottom(), "{count}");
        widths.insert(text.size_x().to_i32());
    }
    // The area is 130 wide, with a border of 1 that stays as it is.
    // The text is wrapped at a smaller width when the scroll bar is shown.
    let widths: Vec<i32> = widths.into_iter().collect();
    assert_eq!(widths.len(), 2, "{widths:?}");
    assert_eq!(widths[1], 128);
    assert!(scroll_y(&app, NOTES) > 0);
}

#[test]
fn part_chosen_by_user_is_shown_until_text_is_used() {
    let mut app = test_app_with_font(Host::new());
    type_lines(&mut app, NOTES, 10);
    assert!(scroll_y(&app, NOTES) > 0);

    wheel(&mut app, NOTES, 10000.0);
    assert_eq!(scroll_y(&app, NOTES), 0);
    // The cursor blinks.
    advance_time(&mut app, Duration::from_secs(2));
    assert_eq!(scroll_y(&app, NOTES), 0);

    type_text(&mut app, NOTES, "x");
    assert!(scroll_y(&app, NOTES) > 0);
}

#[test]
fn area_in_scroll_area_is_scrolled_to_cursor_by_both() {
    // The text area is below the part of the outer scroll area that is shown.
    let content = Block::vertical()
        .with_child(
            Block::new()
                .with_style("height: 300px")
                .with_key("above")
                .arc(),
        )
        .unwrap()
        .with_child(TextArea::new().with_key("notes").arc())
        .unwrap();
    let outer = ScrollArea::new(content.arc())
        .with_style("size-policy-x: expanding; size-policy-y: expanding");
    let window = Window::new("window")
        .with_child(outer.with_key("outer").arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(window.arc()));
    let window = app.ui().find(&path(".#0")).unwrap();
    let size = Size::new(200.ppx(), 150.ppx());
    app.resized(window, Some(size)).unwrap();
    app.process_events().unwrap();

    const OUTER: &str = ".#0.outer";
    const INNER: &str = ".#0.outer.0.notes";
    let outer_scroll = |app: &App| {
        let outer = app.ui().widget_at::<ScrollArea>(&path(OUTER));
        outer.unwrap().scroll_y()
    };
    let is_cursor_shown = |app: &App| {
        let (text, shown) = text_rects(app, INNER);
        // The cursor is on the last line.
        shown.bottom() == text.bottom()
    };

    wheel(&mut app, OUTER, 10000.0);
    assert_eq!(outer_scroll(&app), 0);
    type_lines(&mut app, INNER, 10);
    assert!(scroll_y(&app, INNER) > 0);
    assert!(outer_scroll(&app) > 0);
    assert!(is_cursor_shown(&app));
}

/// Returns the size of the text area at the path.
fn size_of(app: &App, at: &str) -> Size {
    let area = app.ui().find(&path(at)).unwrap();
    app.ui().geometry(area).unwrap().unwrap().size
}

fn scroll_x(app: &App, at: &str) -> i32 {
    let scroll = app.ui().widget_at::<ScrollArea>(&path(&format!("{at}.#0")));
    scroll.unwrap().scroll_x()
}

#[test]
fn wrap_is_passed_to_text() {
    assert_eq!(TextArea::new().wrap(), Wrap::WordOrGlyph);
    let area = TextArea::new().with_wrap(Wrap::None);
    assert_eq!(area.wrap(), Wrap::None);
    let children = built_children(&area);
    let scroll = children.get(&Key::auto(0)).unwrap();
    let scroll = scroll.downcast_ref::<ScrollArea>().unwrap();
    // The text can be wider than the scroll area.
    assert!(scroll.allow_expand_x());
    let text = scroll.content().downcast_ref::<Text>().unwrap();
    assert_eq!(text.wrap(), Wrap::None);
}

#[test]
fn text_that_is_not_wrapped_is_scrolled_horizontally_to_cursor() {
    let host = Host {
        no_wrap: true,
        ..Host::new()
    };
    let mut app = test_app_with_font(host);
    let one_line = text_rects(&app, NOTES).0.size_y();
    for _ in 0..10 {
        type_text(&mut app, NOTES, "word");
        let space = key_input(KeyCode::Space, ElementState::Pressed);
        assert!(press(&mut app, NOTES, space));
    }
    let (text, shown) = text_rects(&app, NOTES);
    // The text is still one line, which is wider than the area.
    assert!(text.size_x() > size_of(&app, NOTES).x(), "{text:?}");
    let scroll = scroll_x(&app, NOTES);
    assert!(scroll > 0);
    assert_eq!(text.left().to_i32(), -scroll);
    // The end of the line, where the cursor is, is shown. The position of the cursor
    // is rounded down and the width of the text is rounded up, so a pixel
    // of the padding after the cursor can be cut off.
    assert!(
        text.right() - shown.right() <= 1.ppx(),
        "{text:?} {shown:?}"
    );
    assert_eq!(scroll_y(&app, NOTES), 0);
    // The horizontal scroll bar takes a part of the height of the area.
    assert!(shown.size_y() < one_line, "{shown:?}");

    // The same text is wrapped in an area that wraps.
    let mut app = test_app_with_font(Host::new());
    for _ in 0..10 {
        type_text(&mut app, NOTES, "word");
        let space = key_input(KeyCode::Space, ElementState::Pressed);
        assert!(press(&mut app, NOTES, space));
    }
    assert_eq!(scroll_x(&app, NOTES), 0);
    assert!(text_rects(&app, NOTES).0.size_x() <= size_of(&app, NOTES).x());
}

#[test]
fn area_does_not_grow_with_its_text_by_default() {
    let mut app = test_app_with_font(Host::new());
    let size = size_of(&app, NOTES);
    type_lines(&mut app, NOTES, 10);
    type_text(
        &mut app,
        NOTES,
        "a long line that does not fit into the area",
    );
    assert_eq!(size_of(&app, NOTES), size);
}

#[test]
fn area_that_grows_vertically_is_as_high_as_its_text() {
    let host = Host {
        grow: (false, true),
        ..Host::new()
    };
    let mut app = test_app_with_font(host);
    let size = size_of(&app, NOTES);
    let other = size_of(&app, OTHER);
    // An empty text has one line.
    assert!(size.y() < other.y(), "{size:?}");
    assert_eq!(size.x(), other.x());

    type_lines(&mut app, NOTES, 10);
    let grown = size_of(&app, NOTES);
    assert!(grown.y() > other.y(), "{grown:?}");
    assert_eq!(grown.x(), size.x());
    // The whole text is shown.
    assert_eq!(scroll_y(&app, NOTES), 0);
    let (text, shown) = text_rects(&app, NOTES);
    assert_eq!(text, shown);
    // The area is the text with its borders.
    assert_eq!(grown.y(), text.size_y() + 2.ppx());
}

#[test]
fn area_that_grows_horizontally_is_as_wide_as_its_text() {
    let host = Host {
        grow: (true, false),
        ..Host::new()
    };
    let mut app = test_app_with_font(host);
    let size = size_of(&app, NOTES);
    let other = size_of(&app, OTHER);
    assert_eq!(size.y(), other.y());

    type_text(
        &mut app,
        NOTES,
        "a long line that does not fit into the area",
    );
    let grown = size_of(&app, NOTES);
    assert!(grown.x() > 200.ppx(), "{grown:?}");
    assert_eq!(grown.y(), size.y());
    // The text is one line that is shown entirely.
    assert_eq!(scroll_x(&app, NOTES), 0);
    let (text, shown) = text_rects(&app, NOTES);
    assert_eq!(text.size_x(), shown.size_x());
    assert_eq!(grown.x(), text.size_x() + 2.ppx());
}

#[test]
fn growing_is_a_class_that_can_be_turned_off() {
    let area = TextArea::new().with_grow_to_fit(true);
    assert_eq!(
        AsRef::<Style>::as_ref(&area).classes(),
        ["grow-x", "grow-y"]
    );
    let area = area.with_grow_to_fit_x(false);
    assert_eq!(AsRef::<Style>::as_ref(&area).classes(), ["grow-y"]);
}

#[test]
fn selected_text_follows_text() {
    let mut app = test_app_with_font(Host::new());
    let selected = |app: &App| {
        let area = app.ui().widget_at::<TextArea>(&path(OTHER)).unwrap();
        area.selected_text().map(str::to_owned)
    };
    assert_eq!(selected(&app), None);
    type_text(&mut app, OTHER, "a");
    assert!(press(&mut app, OTHER, enter()));
    type_text(&mut app, OTHER, "b");
    assert_eq!(selected(&app), None);
    let select_all = shortcut_press(&standard_shortcuts().select_all);
    assert!(press(&mut app, OTHER, select_all));
    assert_eq!(selected(&app).as_deref(), Some("a\nb"));
    let start = shortcut_press(&standard_shortcuts().move_to_start_of_document);
    assert!(press(&mut app, OTHER, start));
    assert_eq!(selected(&app), None);
}
