use {
    super::*,
    crate::{
        declarative::{
            app::App,
            input::KeyboardInput,
            key::{Key, KeyPath},
            style::{Theme, WidgetWithStyle},
            test_widgets::{
                KeyCode, Proxy, UpdateForTests, accessibility_tree, advance_time, built_children,
                key_input, move_mouse_to, shortcut_press, test_app_builder, test_app_with_font,
                test_font_path,
            },
            widget::{TypeMismatch, UpdateFlags},
            widgets::{Block, Window},
        },
        shortcut::standard_shortcuts,
        types::{Point, PpxSuffix, Rect, Size},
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
        let notes = TextArea::new()
            .with_value(&self.notes)
            .on_value_change_requested(ctx, Self::notes_edited);
        Ok(Window::new("window")
            .with_child("notes", notes.arc())?
            .with_child("other", TextArea::new().arc())?
            .arc()
            .into())
    }
}

const NOTES: &str = ".0.notes";
const OTHER: &str = ".0.other";
/// Path of the `Text` of a text area relative to the area.
const TEXT: &str = ".0.0";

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
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from(0)]);
    let scroll = children.get(&Key::from(0)).unwrap();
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
        .filter(|line| !line.contains(".0.2."))
        .collect();
    assert_eq!(
        paths,
        [
            "root Host",
            ".0 Window",
            ".0.notes TextArea",
            ".0.notes.0 ScrollArea",
            ".0.notes.0.0 Text",
            ".0.notes.0.2 ScrollBar",
            ".0.other TextArea",
            ".0.other.0 ScrollArea",
            ".0.other.0.0 Text",
            ".0.other.0.2 ScrollBar",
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
    let window = app.ui().find(&path(".0")).unwrap();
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
        .with_child("a", TextArea::new().arc())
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
         root: Window label=\"window\" bounds=0,0 100x24 children=[.a.0.0, .a.0.2]\n\
         .a.0.0: MultilineTextInput value=\"\" bounds=0,0 100x24 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=4,4 1x16\n\
         .a.0.2: ScrollBar bounds=4,4 0x0 actions=[SetValue]\n\
         focus=.a.0.0\n"
    );
}

// Scrolling.

/// Vertical scroll position of the scroll area of the text area at the path.
fn scroll_y(app: &App, at: &str) -> i32 {
    let scroll = path(&format!("{at}.0"));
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
    let window = app.ui().find(&path(".0")).unwrap();
    let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, distance));
    app.mouse_wheel(window, DeviceId::dummy(), delta, TouchPhase::Moved)
        .unwrap();
}

#[test]
fn text_takes_the_whole_scroll_area() {
    let app = test_app_with_font(Host::new());
    let scroll = app.ui().find(&path(&format!("{NOTES}.0"))).unwrap();
    let geometry = app.ui().geometry(scroll).unwrap().unwrap();
    // The area is 130 wide, with a padding of 3 and a border of 1.
    assert_eq!(geometry.origin, Point::new(4.ppx(), 4.ppx()));
    let size = geometry.size;
    assert_eq!(size.x(), 122.ppx());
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
    // The area is 130 wide, with a padding of 3 and a border of 1 that stay as they are.
    // The text is wrapped at a smaller width when the scroll bar is shown.
    let widths: Vec<i32> = widths.into_iter().collect();
    assert_eq!(widths.len(), 2, "{widths:?}");
    assert_eq!(widths[1], 122);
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
        .with_child("above", Block::new().with_style("height: 300px").arc())
        .unwrap()
        .with_child("notes", TextArea::new().arc())
        .unwrap();
    let outer = ScrollArea::new(content.arc())
        .with_style("size-policy-x: expanding; size-policy-y: expanding");
    let window = Window::new("window")
        .with_child("outer", outer.arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(window.arc()));
    let window = app.ui().find(&path(".0")).unwrap();
    let size = Size::new(200.ppx(), 150.ppx());
    app.resized(window, Some(size)).unwrap();
    app.process_events().unwrap();

    const OUTER: &str = ".0.outer";
    const INNER: &str = ".0.outer.0.notes";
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
