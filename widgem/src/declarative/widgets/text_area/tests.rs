use {
    super::*,
    crate::{
        declarative::{
            app::App,
            input::KeyboardInput,
            key::{Key, KeyPath},
            style::Theme,
            test_widgets::{
                KeyCode, UpdateForTests, accessibility_tree, built_children, key_input,
                shortcut_press, test_app_builder, test_app_with_font, test_font_path,
            },
            widget::{TypeMismatch, UpdateFlags},
            widgets::Window,
        },
        shortcut::standard_shortcuts,
    },
    derive_more::Debug,
    winit::{event::ElementState, keyboard::NamedKey},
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
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("text")]);
    let text = children.get(&Key::from("text")).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "a\nb");
    assert!(text.is_editable());
    assert!(text.is_multiline());
    // The area receives the focus, and the text handles the keys.
    assert!(!text.is_focusable());
    assert!(area.is_focusable());
    assert_eq!(area.key_event_delegate(), Some(path(".text")));
}

#[test]
fn tree_shape() {
    let app = test_app_with_font(Host::new());
    let dump = app.ui().dump();
    let paths: Vec<_> = dump
        .lines()
        .map(|line| line.split(" {").next().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "root Host",
            ".0 Window",
            ".0.notes TextArea",
            ".0.notes.text Text",
            ".0.other TextArea",
            ".0.other.text Text",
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
    let text = app.ui().widget_at::<Text>(&path(".0.notes.text"));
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
    assert_eq!(widget.accessibility_delegate(), Some(path(".text")));
    assert!(widget.as_widget_with_accessibility().is_some());
    assert!(widget.as_widget_with_accessibility_mut().is_some());
    assert!(widget.accessibility.is_enabled());
}

#[test]
fn node_of_text_has_bounds_of_widget() {
    let mut app = padded_app();
    let tree = accessibility_tree(&mut app, &path("root"));
    // The runs have the position of the text.
    assert_eq!(
        tree,
        "tree root=root\n\
         root: Window label=\"window\" bounds=0,0 100x24 children=[.a.text]\n\
         .a.text: MultilineTextInput value=\"\" bounds=0,0 100x24 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=4,4 1x16\n\
         focus=.a.text\n"
    );
}
