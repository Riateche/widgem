use {
    super::*,
    crate::{
        declarative::{
            app::App,
            input::KeyboardInput,
            key::KeyPath,
            style::{CommonStyle, InheritedStyle, TextStyle, values::Background},
            test_widgets::{
                KeyCode, click_at, key_input, log_builds, log_events, mouse_button, move_mouse_to,
                test_app_builder, test_app_with_font,
            },
            tree::WidgetId,
        },
        types::{LpxSuffix, PpxSuffix},
    },
    tiny_skia::Color,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{ModifiersState, NamedKey},
    },
};

const FORM: &str = ".0.form";
const NAME: &str = ".0.form.0.name";
const COMMENT: &str = ".0.form.0.comment";
const SUBMIT: &str = ".0.form.0.submit";
const RESET: &str = ".0.form.0.reset";
const GREETING: &str = ".0.form.0.greeting";
const STATUS: &str = ".0.form.0.status";

fn new_app() -> App {
    test_app_with_font(MyApp::new())
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn exists(app: &App, at: &str) -> bool {
    app.ui().find(&path(at)).is_some()
}

/// Returns the path and the type of each widget, one per line.
fn outline(app: &App) -> Vec<String> {
    let dump = app.ui().dump();
    let lines = dump.lines();
    lines
        .map(|line| {
            let end = line.find(" {").unwrap_or(line.len());
            line[..end].to_owned()
        })
        .collect()
}

fn form(app: &App) -> &MyForm {
    app.ui().widget_at(&path(FORM)).unwrap()
}

fn title(app: &App) -> &str {
    app.ui().widget_at::<Window>(&path(".0")).unwrap().title()
}

/// Text of the `Text` widget at the path.
fn text<'a>(app: &'a App, at: &str) -> &'a str {
    app.ui().widget_at::<Text>(&path(at)).unwrap().text()
}

/// Text displayed by the text input at the path.
fn input_text<'a>(app: &'a App, input: &str) -> &'a str {
    text(app, &format!("{input}.0"))
}

/// Presses a key in the text input at the path.
fn press(app: &mut App, input: &str, key: KeyCode) {
    app.keyboard_input(&path(input), key_input(key, ElementState::Pressed))
        .unwrap();
}

/// Presses a key in the button at the path.
fn press_in_button(app: &mut App, button: &str, key: KeyCode) {
    app.keyboard_input(&path(button), key_input(key, ElementState::Pressed))
        .unwrap();
}

/// Releases a key in the button at the path.
fn release_in_button(app: &mut App, button: &str, key: KeyCode) {
    app.keyboard_input(&path(button), key_input(key, ElementState::Released))
        .unwrap();
}

fn type_text(app: &mut App, input: &str, text: &str) {
    for char in text.chars() {
        press(app, input, KeyCode::Char(char));
    }
}

/// Clicks the left mouse button over the button at the path.
fn click(app: &mut App, button: &str) {
    click_at(app, &path(button));
}

#[test]
fn initial_tree() {
    let app = new_app();
    assert_eq!(
        outline(&app),
        [
            "root MyApp",
            ".0 Window",
            ".0.form MyForm",
            ".0.form.0 Block",
            ".0.form.0.comment TextInput",
            ".0.form.0.comment.0 Text",
            ".0.form.0.name TextInput",
            ".0.form.0.name.0 Text",
            ".0.form.0.status Text",
            ".0.form.0.submit Button",
            ".0.form.0.submit.icon Image",
            ".0.form.0.submit.text Text",
        ]
    );
    assert_eq!(title(&app), "My app");
    assert_eq!(input_text(&app, NAME), "");
    assert_eq!(input_text(&app, COMMENT), "");
    assert_eq!(text(&app, STATUS), "Submitted 0 times");
    assert_eq!(text(&app, ".0.form.0.submit.text"), "Submit");
}

#[test]
fn typing_name_updates_form_and_displayed_text() {
    let mut app = new_app();
    let (form_id, name) = (id(&app, FORM), id(&app, NAME));
    type_text(&mut app, NAME, "A");
    let events = log_events(app.ui_mut());
    let builds = log_builds(app.ui_mut());

    type_text(&mut app, NAME, "n");
    assert_eq!(form(&app).name(), "An");
    assert_eq!(input_text(&app, NAME), "An");
    // The text reports the edit to the input, and the input reports it to the form,
    // which gives the new value to the input.
    assert_eq!(events.take(), [name, form_id]);
    // The handler runs first. Then only the widgets whose content is different
    // are built, once.
    let built = [
        FORM.to_string(),
        format!("{FORM}.0"),
        format!("{FORM}.0.greeting"),
        NAME.to_string(),
        format!("{NAME}.0"),
    ];
    assert_eq!(builds.take(), built.map(|at| id(&app, &at)));
    // The widgets are the same persistent widgets.
    assert_eq!(id(&app, FORM), form_id);
    assert_eq!(id(&app, NAME), name);

    press(&mut app, NAME, KeyCode::Space);
    type_text(&mut app, NAME, "B");
    press(&mut app, NAME, KeyCode::Backspace);
    assert_eq!(form(&app).name(), "An ");
    assert_eq!(input_text(&app, NAME), "An ");
}

#[test]
fn greeting_is_displayed_while_name_is_not_empty() {
    let mut app = new_app();
    assert!(!exists(&app, GREETING));
    assert_eq!(app.ui().len(), 12);

    type_text(&mut app, NAME, "A");
    assert_eq!(text(&app, GREETING), "Hello, A!");
    assert_eq!(app.ui().len(), 13);
    let greeting = id(&app, GREETING);

    type_text(&mut app, NAME, "n");
    assert_eq!(text(&app, GREETING), "Hello, An!");
    assert_eq!(id(&app, GREETING), greeting);

    press(&mut app, NAME, KeyCode::Backspace);
    press(&mut app, NAME, KeyCode::Backspace);
    assert!(!exists(&app, GREETING));
    assert!(!app.ui().contains(greeting));
    assert_eq!(app.ui().len(), 12);
}

#[test]
fn typing_comment_changes_only_the_input() {
    let mut app = new_app();
    let events = log_events(app.ui_mut());
    let builds = log_builds(app.ui_mut());

    type_text(&mut app, COMMENT, "hi");
    assert_eq!(input_text(&app, COMMENT), "hi");
    let input = app.ui().widget_at::<TextInput>(&path(COMMENT)).unwrap();
    assert_eq!(input.value(), "hi");
    // Only the handler of the input is called, and nobody else is built.
    // The input is built once more when its text asks it to show the cursor.
    let comment = id(&app, COMMENT);
    assert_eq!(events.take(), [comment, comment]);
    let built = [comment, id(&app, &format!("{COMMENT}.0")), comment];
    assert_eq!(builds.take(), [built, built].concat());
    assert_eq!(form(&app).name(), "");
    assert_eq!(input_text(&app, NAME), "");
}

#[test]
fn comment_survives_build_of_form() {
    let mut app = new_app();
    let comment = id(&app, COMMENT);
    type_text(&mut app, COMMENT, "hi");

    type_text(&mut app, NAME, "Ann");
    click(&mut app, SUBMIT);
    click(&mut app, RESET);
    assert_eq!(input_text(&app, COMMENT), "hi");
    assert_eq!(id(&app, COMMENT), comment);

    type_text(&mut app, COMMENT, "!");
    assert_eq!(input_text(&app, COMMENT), "hi!");
}

#[test]
fn click_on_submit_calls_handlers_once() {
    let mut app = new_app();
    let (root, form_id) = (id(&app, "root"), id(&app, FORM));
    type_text(&mut app, NAME, "Ann");
    let events = log_events(app.ui_mut());

    click(&mut app, SUBMIT);
    // The form that handles `triggered`, then the application that handles `submitted`.
    assert_eq!(events.take(), [form_id, root]);
    assert_eq!(form(&app).submit_count(), 1);
    assert_eq!(text(&app, STATUS), "Submitted 1 times");
    assert_eq!(title(&app), "My app: Ann");
    // The form keeps its state when the application is built again.
    assert_eq!(id(&app, FORM), form_id);
    assert_eq!(form(&app).name(), "Ann");

    click(&mut app, SUBMIT);
    assert_eq!(form(&app).submit_count(), 2);
    assert_eq!(text(&app, STATUS), "Submitted 2 times");
}

#[test]
fn space_and_enter_keys_on_submit_submit() {
    let mut app = new_app();
    // The Space key triggers the button when it's released.
    press_in_button(&mut app, SUBMIT, KeyCode::Space);
    assert_eq!(form(&app).submit_count(), 0);
    release_in_button(&mut app, SUBMIT, KeyCode::Space);
    assert_eq!(form(&app).submit_count(), 1);
    assert_eq!(title(&app), "My app: ");

    // The Enter key triggers it when it's pressed.
    press_in_button(&mut app, SUBMIT, KeyCode::Enter);
    assert_eq!(form(&app).submit_count(), 2);
    release_in_button(&mut app, SUBMIT, KeyCode::Enter);
    assert_eq!(form(&app).submit_count(), 2);

    // A release of the mouse button without a press does nothing.
    move_mouse_to(&mut app, &path(SUBMIT));
    let release = ElementState::Released;
    mouse_button(&mut app, &path(SUBMIT), release, MouseButton::Left);
    assert_eq!(form(&app).submit_count(), 2);
}

#[test]
fn reset_button_appears_after_submit_and_disappears_after_reset() {
    let mut app = new_app();
    assert!(!exists(&app, RESET));
    type_text(&mut app, NAME, "Ann");
    assert_eq!(app.ui().len(), 13);

    click(&mut app, SUBMIT);
    assert_eq!(text(&app, ".0.form.0.reset.text"), "Reset");
    // The button, its icon and its text.
    assert_eq!(app.ui().len(), 16);
    let reset = id(&app, RESET);
    let reset_text = id(&app, ".0.form.0.reset.text");
    click(&mut app, SUBMIT);
    assert_eq!(id(&app, RESET), reset);

    click(&mut app, RESET);
    assert_eq!(form(&app).name(), "");
    assert_eq!(form(&app).submit_count(), 0);
    assert_eq!(input_text(&app, NAME), "");
    assert_eq!(text(&app, STATUS), "Submitted 0 times");
    assert!(!exists(&app, RESET));
    assert!(!exists(&app, GREETING));
    assert!(!app.ui().contains(reset));
    assert!(!app.ui().contains(reset_text));
    assert_eq!(app.ui().len(), 12);
    // The application was not told about the reset.
    assert_eq!(title(&app), "My app: Ann");
}

#[test]
fn name_can_be_typed_again_after_reset() {
    let mut app = new_app();
    let name = id(&app, NAME);
    type_text(&mut app, NAME, "Ann");
    click(&mut app, SUBMIT);
    click(&mut app, RESET);

    type_text(&mut app, NAME, "Bo");
    assert_eq!(id(&app, NAME), name);
    assert_eq!(input_text(&app, NAME), "Bo");
    assert_eq!(text(&app, GREETING), "Hello, Bo!");
    click(&mut app, SUBMIT);
    assert_eq!(title(&app), "My app: Bo");
    assert_eq!(form(&app).submit_count(), 1);
}

#[test]
fn input_sent_to_other_widgets_is_rejected_or_ignored() {
    let mut app = new_app();
    let events = log_events(app.ui_mut());
    let key = key_input(KeyCode::Char('a'), ElementState::Pressed);
    // Composite widgets and containers do not take keyboard input.
    for at in ["root", ".0", FORM, ".0.form.0"] {
        assert!(app.keyboard_input(&path(at), key.clone()).is_err(), "{at}");
    }
    // A text that is not editable ignores it.
    assert!(!app.keyboard_input(&path(STATUS), key.clone()).unwrap());
    assert_eq!(events.take(), []);
    // The submit button only reacts to its keys: the handler of the form
    // ignores this one.
    let rules = app.system().style_sheets().rules().len();
    assert!(!app.keyboard_input(&path(SUBMIT), key).unwrap());
    assert_eq!(events.take(), [id(&app, FORM)]);
    assert_eq!(app.system().style_sheets().rules().len(), rules);
    assert_eq!(form(&app).submit_count(), 0);
    assert_eq!(form(&app).name(), "");
}

fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::from_rgba8(red, green, blue, 255)
}

fn inherited<'a>(app: &'a App, at: &str) -> &'a InheritedStyle {
    app.ui().inherited_style(id(app, at)).unwrap()
}

fn common_style<'a>(app: &'a App, at: &str) -> &'a CommonStyle {
    app.ui().common_style(id(app, at)).unwrap()
}

fn window_background(app: &App) -> Option<Background> {
    common_style(app, ".0").background.clone()
}

#[test]
fn styles_come_from_theme_added_css_and_handlers() {
    let mut app = test_app_builder(MyApp::new())
        .with_css(
            "MyForm > Block { padding: 5px }
             Text { color: #0000ff }
             Button { font-size: 26px }
             Button Text { color: #008000 }
             Button:active Text { color: #ff0000 }",
        )
        .unwrap()
        .build()
        .unwrap();
    let submit_text = ".0.form.0.submit.text";
    let white = rgb(255, 255, 255);
    let black = rgb(0, 0, 0);

    // Built-in theme.
    assert_eq!(window_background(&app), Some(Background::Color(white)));
    assert_eq!(inherited(&app, FORM).color, black);
    assert_eq!(inherited(&app, FORM).font_size, 13.0.lpx());
    let line_height = |at: &str| inherited(&app, at).line_height().to_physical(1.0);
    assert_eq!(line_height(STATUS), 18.ppx());
    // The line height follows the font size.
    assert_eq!(line_height(submit_text), 36.ppx());
    let button = common_style(&app, SUBMIT);
    assert_eq!(button.padding.top, 4.ppx());
    assert_eq!(button.min_padding.top, 0.ppx());
    assert_eq!(button.border.width, 1.ppx());
    assert_eq!(button.border.color, rgb(0xc4, 0xc4, 0xc4));
    assert!(matches!(
        button.background,
        Some(Background::LinearGradient(_))
    ));
    let input = app.ui().item_style(id(&app, NAME)).unwrap();
    assert_eq!(input.width, Some(130.ppx()));
    assert_eq!(input.min_width, Some(26.ppx()));
    let selection = app.ui().style_at::<TextStyle>(&path(STATUS)).unwrap();
    assert_eq!(selection.selection_color, Some(white));

    // Stylesheet added to the application.
    assert_eq!(common_style(&app, ".0.form.0").padding.left, 5.ppx());
    assert_eq!(common_style(&app, ".0.form.0").gap.row, 7.ppx());
    assert_eq!(inherited(&app, STATUS).color, rgb(0, 0, 255));
    assert_eq!(inherited(&app, submit_text).color, rgb(0, 128, 0));

    // The pressed button.
    let button = MouseButton::Left;
    move_mouse_to(&mut app, &path(SUBMIT));
    mouse_button(&mut app, &path(SUBMIT), ElementState::Pressed, button);
    assert_eq!(
        common_style(&app, SUBMIT).background,
        Some(Background::Color(rgb(0xdb, 0xdb, 0xdb)))
    );
    assert_eq!(inherited(&app, submit_text).color, rgb(255, 0, 0));
    mouse_button(&mut app, &path(SUBMIT), ElementState::Released, button);
    assert!(matches!(
        common_style(&app, SUBMIT).background,
        Some(Background::LinearGradient(_))
    ));
    assert_eq!(inherited(&app, submit_text).color, rgb(0, 128, 0));
    assert_eq!(text(&app, STATUS), "Submitted 1 times");

    // A handler adds a stylesheet that redefines variables of the theme.
    let sheets_before = app.system().style_sheets().rules().len();
    let key = key_input(KeyCode::Char('d'), ElementState::Pressed);
    app.keyboard_input(&path(SUBMIT), key.clone()).unwrap();
    assert_eq!(
        window_background(&app),
        Some(Background::Color(rgb(0x20, 0x20, 0x20)))
    );
    assert_eq!(inherited(&app, FORM).color, white);
    // Rules that don't use the variables are not affected.
    assert_eq!(inherited(&app, STATUS).color, rgb(0, 0, 255));
    assert_eq!(common_style(&app, ".0.form.0").padding.left, 5.ppx());
    // Widgets created later get the new styles too.
    assert!(exists(&app, RESET));
    assert_eq!(inherited(&app, RESET).color, white);

    // The stylesheet is added only once.
    app.keyboard_input(&path(SUBMIT), key).unwrap();
    assert_eq!(app.system().style_sheets().rules().len(), sheets_before + 1);
}

/// Path of the widget that has the keyboard focus of the window.
fn focused(app: &App) -> Option<String> {
    let focused = app.ui().focused_widget(id(app, ".0"))?;
    Some(app.ui().path_of(focused).unwrap().to_string())
}

/// Sends a key press to the window: the focused widget receives it.
fn press_in_window(app: &mut App, input: KeyboardInput) {
    let window = id(app, ".0");
    app.window_keyboard_input(window, input).unwrap();
}

fn tab() -> KeyboardInput {
    KeyboardInput::named(NamedKey::Tab, ElementState::Pressed)
}

#[test]
fn form_can_be_used_with_keyboard_only() {
    let mut app = new_app();
    let key = |key| key_input(key, ElementState::Pressed);
    let space_release = || key_input(KeyCode::Space, ElementState::Released);
    // The first input is focused at start: the children of the form are ordered by key.
    assert_eq!(focused(&app).as_deref(), Some(COMMENT));
    press_in_window(&mut app, key(KeyCode::Char('h')));
    assert_eq!(input_text(&app, COMMENT), "h");

    // The input doesn't consume Tab, so the focus moves on.
    press_in_window(&mut app, tab());
    assert_eq!(focused(&app).as_deref(), Some(NAME));
    assert_eq!(input_text(&app, COMMENT), "h");
    press_in_window(&mut app, key(KeyCode::Char('A')));
    assert_eq!(form(&app).name(), "A");
    assert_eq!(text(&app, GREETING), "Hello, A!");

    // Texts cannot be focused.
    press_in_window(&mut app, tab());
    assert_eq!(focused(&app).as_deref(), Some(SUBMIT));
    press_in_window(&mut app, key(KeyCode::Space));
    press_in_window(&mut app, space_release());
    assert_eq!(form(&app).submit_count(), 1);
    assert_eq!(title(&app), "My app: A");
    // The reset button that has appeared doesn't take the focus.
    assert!(exists(&app, RESET));
    assert_eq!(focused(&app).as_deref(), Some(SUBMIT));

    // The first widget follows the last one, and Shift+Tab goes back.
    press_in_window(&mut app, tab());
    assert_eq!(focused(&app).as_deref(), Some(COMMENT));
    press_in_window(&mut app, tab().with_modifiers(ModifiersState::SHIFT));
    assert_eq!(focused(&app).as_deref(), Some(SUBMIT));
    press_in_window(&mut app, tab().with_modifiers(ModifiersState::SHIFT));
    assert_eq!(focused(&app).as_deref(), Some(RESET));

    // The reset button disappears when it's triggered, so the first widget is focused.
    press_in_window(&mut app, key(KeyCode::Space));
    press_in_window(&mut app, space_release());
    assert!(!exists(&app, RESET));
    assert_eq!(form(&app).name(), "");
    assert_eq!(focused(&app).as_deref(), Some(COMMENT));
    assert_eq!(input_text(&app, COMMENT), "h");
}
