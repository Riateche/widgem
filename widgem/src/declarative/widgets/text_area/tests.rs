use {
    super::*,
    crate::{
        declarative::{
            app::App,
            input::{Action, KeyCode, KeyboardInput},
            key::{Key, KeyPath},
            test_widgets::{UpdateForTests, rendered_children, shortcut_press, test_app_with_font},
            widget::{TypeMismatch, UpdateFlags},
            widgets::Window,
        },
        shortcut::standard_shortcuts,
    },
    winit::{event::ElementState, keyboard::NamedKey},
};

/// Renders a window with a text area whose value is specified (as `notes`)
/// and with another one, and records the values reported by `value_edited`.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    #[hidden]
    notes: String,
    #[hidden]
    edits: Vec<String>,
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

impl Render for Host {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let notes = TextArea::new()
            .with_value(&self.notes)
            .on_value_edited(ctx, Self::notes_edited);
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
    app.tree().widget_at::<Host>(&path("root")).unwrap()
}

fn value<'a>(app: &'a App, at: &str) -> &'a str {
    app.tree().widget_at::<TextArea>(&path(at)).unwrap().value()
}

/// Sends a key press to the widget at the path. Returns whether it's consumed.
fn press(app: &mut App, at: &str, input: KeyboardInput) -> bool {
    app.keyboard_input(&path(at), input).unwrap()
}

fn type_text(app: &mut App, at: &str, text: &str) {
    for char in text.chars() {
        let key = KeyboardInput::new(KeyCode::Char(char), Action::Down);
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
    area.value.set_if_unspecified("typed".into());
    assert!(area.update_for_tests(&TextArea::new()).unwrap().is_empty());
    assert_eq!(area.value(), "typed");
    assert_eq!(area.update_for_tests(&Text::new("a")), Err(TypeMismatch));
}

#[test]
fn renders_editable_multiline_text() {
    let area = TextArea::new().with_value("a\nb");
    let children = rendered_children(&area);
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
    let dump = app.tree().dump();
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
    let text = app.tree().widget_at::<Text>(&path(".0.notes.text"));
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
    let window = app.tree().find(&path(".0")).unwrap();
    let focused = |app: &App| {
        let focused = app.tree().focused_widget(window).unwrap();
        app.tree().path_of(focused).unwrap().to_string()
    };
    assert_eq!(focused(&app), NOTES);
    assert!(app.tree().is_ime_allowed(window));
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    assert!(!press(&mut app, NOTES, tab.clone()));
    app.window_keyboard_input(window, tab).unwrap();
    assert_eq!(focused(&app), OTHER);
    assert_eq!(value(&app, NOTES), "");

    // The focused area receives the keys of the window.
    app.window_keyboard_input(window, enter()).unwrap();
    assert_eq!(value(&app, OTHER), "\n");
}
