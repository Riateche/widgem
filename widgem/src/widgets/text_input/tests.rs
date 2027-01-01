use {
    super::*,
    crate::{
        app::App,
        event::event_queue,
        input::KeyboardInput,
        key::{Key, KeyPath},
        property::Property,
        shortcut::standard_shortcuts,
        style::{Theme, WidgetWithStyle},
        test_widgets::{
            KeyCode, Proxy, UpdateForTests, accessibility_tree, built_children, click_at,
            deliver_mouse_input, key_input, log_builds, log_events, mouse_input_event,
            shortcut_press, test_app_builder, test_app_with_font, test_font_path,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix, Size},
        widget::{TypeMismatch, UpdateFlags, WidgetArc, WidgetBox, WidgetCommon, update_field},
        widgets::{Block, Button, ScrollArea, Window},
    },
    derive_more::Debug,
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::NamedKey,
    },
};

/// Builds a text input and records the values it reports: the requested ones
/// if the value of the input is specified, the new ones otherwise.
#[derive(Debug, Clone, Default)]
struct Host {
    /// Whether the value of the input is specified (as `name`).
    controlled: bool,
    /// Whether edits of a controlled input are accepted.
    read_only: bool,
    name: String,
    edits: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn controlled(name: &str) -> Self {
        Self {
            controlled: true,
            name: name.into(),
            ..Self::default()
        }
    }

    fn name_edited(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.edits.push(value.clone());
        if !self.read_only {
            self.name = value;
        }
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut input = TextInput::new();
        if self.controlled {
            input = input
                .with_value(&self.name)
                .on_value_change_requested(ctx, Self::name_edited);
        } else {
            input = input.on_value_changed(ctx, Self::name_edited);
        }
        Ok(input.arc().into())
    }
}

impl Widget for Host {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            controlled,
            read_only,
            name: _,
            edits: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.controlled, controlled);
        flags |= update_field(&mut self.read_only, read_only);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn host(app: &App) -> &Host {
    app.ui().widget_at::<Host>(&path("root")).unwrap()
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.ui().root();
    let widget = app.ui_mut().widget_mut(root).unwrap();
    widget.downcast_mut().unwrap()
}

/// Value of the text input.
fn value(app: &App) -> &str {
    app.ui()
        .widget_at::<TextInput>(&path(".#0"))
        .unwrap()
        .value()
}

/// Text displayed by the text input.
fn displayed(app: &App) -> &str {
    app.ui().widget_at::<Text>(&path(".#0.#0")).unwrap().text()
}

fn press(app: &mut App, key: KeyCode) {
    app.keyboard_input(&path(".#0"), key_input(key, ElementState::Pressed))
        .unwrap();
}

fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

// Properties.

#[test]
fn new_has_empty_value() {
    assert_eq!(TextInput::new().value(), "");
}

#[test]
fn with_value() {
    assert_eq!(TextInput::new().with_value("abc").value(), "abc");
}

#[test]
fn update_takes_specified_value() {
    let mut input = TextInput::new().with_value("old");
    assert!(
        input
            .update_for_tests(&TextInput::new().with_value("new"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "new");
    assert!(
        !input
            .update_for_tests(&TextInput::new().with_value("new"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn update_retains_unspecified_value() {
    let mut input = TextInput::new();
    input.value.set_or_emit("typed".into());
    assert!(
        !input
            .update_for_tests(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "typed");
}

#[test]
fn update_resets_value_that_is_no_longer_specified() {
    let mut input = TextInput::new().with_value("old");
    assert!(
        input
            .update_for_tests(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "");
    assert!(!input.value.is_specified());
}

#[test]
fn update_rejects_other_type() {
    let mut input = TextInput::new().with_value("old");
    assert_eq!(
        input.update_for_tests(&Text::new().with_text("new")),
        Err(TypeMismatch)
    );
    assert_eq!(input.value(), "old");
}

#[test]
fn update_replaces_handlers_without_modification() {
    let (sender, queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut input = TextInput::new();
    let new = TextInput::new().on_value_changed(&ctx, Host::name_edited);
    assert!(
        !input
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    input.value.set_or_emit("a".into());
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    assert!(
        !input
            .update_for_tests(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    input.value.set_or_emit("b".into());
    assert!(queue.is_empty());
}

#[test]
fn clone_box() {
    let copy = TextInput::new().with_value("abc").clone_box();
    assert_eq!(copy.downcast_ref::<TextInput>().unwrap().value(), "abc");
}

// Built widgets.

#[test]
fn builds_editable_single_line_text() {
    let input = TextInput::new().with_value("abc");
    let children = built_children(&input);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::auto(0)]);
    let text = children.get(&Key::auto(0)).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "abc");
    assert!(text.is_editable());
    assert!(!text.is_multiline());
    // The input receives the focus, and the text handles the keys.
    assert!(!text.is_focusable());
    assert!(input.is_focusable());
    assert_eq!(input.key_event_delegate(), Some(path(".#0")));
    assert!(input.as_widget_with_mouse_events().is_none());
}

#[test]
fn tree_shape() {
    let app = test_app_with_font(Host::controlled("abc"));
    let paths: Vec<_> = app
        .ui()
        .dump()
        .lines()
        .map(|line| line.split(" {").next().unwrap().to_owned())
        .collect();
    assert_eq!(paths, ["root Host", ".#0 TextInput", ".#0.#0 Text"]);
    assert_eq!(displayed(&app), "abc");
}

// Editing an input without a specified value.

#[test]
fn typing_updates_unspecified_value() {
    let mut app = test_app_with_font(Host::default());
    type_text(&mut app, "ab");
    press(&mut app, KeyCode::Space);
    type_text(&mut app, "c");
    assert_eq!(value(&app), "ab c");
    assert_eq!(displayed(&app), "ab c");
    assert_eq!(host(&app).edits, ["a", "ab", "ab ", "ab c"]);
}

#[test]
fn backspace_removes_last_character() {
    let mut app = test_app_with_font(Host::default());
    type_text(&mut app, "aé");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(value(&app), "a");
    assert_eq!(displayed(&app), "a");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(value(&app), "");
    assert_eq!(host(&app).edits, ["a", "aé", "a", ""]);
}

#[test]
fn input_that_does_not_change_value_emits_nothing() {
    let mut app = test_app_with_font(Host::default());
    let events = log_events(app.ui_mut());
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Enter);
    let release = key_input(KeyCode::Char('a'), ElementState::Released);
    app.keyboard_input(&path(".#0"), release).unwrap();
    // No handler is called.
    assert_eq!(events.take(), []);
    assert_eq!(value(&app), "");
    assert!(host(&app).edits.is_empty());
}

#[test]
fn mouse_input_is_ignored() {
    let mut app = test_app_with_font(Host::default());
    let events = log_events(app.ui_mut());
    let click = mouse_input_event(ElementState::Pressed);
    deliver_mouse_input(&mut app, &path(".#0.#0"), click).unwrap();
    assert_eq!(events.take(), []);
}

#[test]
fn unspecified_value_survives_build_of_parent() {
    let mut app = test_app_with_font(Host::default());
    type_text(&mut app, "ab");
    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "ab");
    assert_eq!(displayed(&app), "ab");
}

#[test]
fn typing_without_handler_updates_unspecified_value() {
    let mut app = test_app_with_font(TextInput::new());
    let key = key_input(KeyCode::Char('a'), ElementState::Pressed);
    app.keyboard_input(&path("root"), key).unwrap();
    let input = app.ui().widget_at::<TextInput>(&path("root")).unwrap();
    assert_eq!(input.value(), "a");
    let text = app.ui().widget_at::<Text>(&path(".#0")).unwrap();
    assert_eq!(text.text(), "a");
}

// Editing an input with a specified value.

#[test]
fn specified_value_follows_handler() {
    let mut app = test_app_with_font(Host::controlled("ab"));
    // The cursor is at the start of the value that the input was created with.
    let end = shortcut_press(&standard_shortcuts().move_to_end_of_line);
    assert!(app.keyboard_input(&path(".#0"), end).unwrap());
    let (host_id, input) = (id(&app, "root"), id(&app, ".#0"));
    let events = log_events(app.ui_mut());
    let builds = log_builds(app.ui_mut());

    type_text(&mut app, "c");
    // The text handles the key itself; the input handles the event of the text,
    // then the host handles the event of the input.
    assert_eq!(events.take(), [input, host_id]);
    // The handler runs before anything is built, so each widget is built once,
    // with the new value.
    assert_eq!(builds.take(), [host_id, input, id(&app, ".#0.#0")]);
    assert_eq!(host(&app).name, "abc");
    assert_eq!(value(&app), "abc");
    assert_eq!(displayed(&app), "abc");

    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(host(&app).edits, ["abc", "ab", "a"]);
    assert_eq!(displayed(&app), "a");
}

#[test]
fn specified_value_stays_if_handler_does_not_change_it() {
    let mut app = test_app_with_font(Host::controlled("ab"));
    // The cursor is at the start of the value that the input was created with.
    let end = shortcut_press(&standard_shortcuts().move_to_end_of_line);
    assert!(app.keyboard_input(&path(".#0"), end).unwrap());
    host_mut(&mut app).read_only = true;
    type_text(&mut app, "cd");
    press(&mut app, KeyCode::Backspace);
    // Each edit is reported relative to the value that stayed.
    assert_eq!(host(&app).edits, ["abc", "abd", "a"]);
    assert_eq!(value(&app), "ab");
    assert_eq!(displayed(&app), "ab");
}

#[test]
fn value_specified_by_parent_replaces_typed_value() {
    let mut app = test_app_with_font(Host::default());
    type_text(&mut app, "typed");
    let root = app.ui().root();
    let host = host_mut(&mut app);
    host.controlled = true;
    host.name = "given".into();
    let (tree, system) = app.ui_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "given");
    assert_eq!(displayed(&app), "given");

    // Without a specified value the input starts from the default again.
    host_mut(&mut app).controlled = false;
    let (tree, system) = app.ui_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "");
    assert_eq!(displayed(&app), "");
    type_text(&mut app, "a");
    assert_eq!(value(&app), "a");
}

#[test]
fn cursor_stays_in_place_when_host_accepts_edit() {
    let mut app = test_app_with_font(Host::controlled("ad"));
    // The cursor is at the start of the value that the input was created with.
    let end = shortcut_press(&standard_shortcuts().move_to_end_of_line);
    assert!(app.keyboard_input(&path(".#0"), end).unwrap());
    let left = shortcut_press(&standard_shortcuts().move_to_previous_char);
    assert!(app.keyboard_input(&path(".#0"), left).unwrap());
    // Each key is inserted after the previous one, not at the end
    // of the new value.
    type_text(&mut app, "bc");
    assert_eq!(host(&app).name, "abcd");
    assert_eq!(displayed(&app), "abcd");
}

#[test]
fn enter_and_tab_are_not_consumed() {
    let mut app = test_app_with_font(Host::default());
    type_text(&mut app, "a");
    let enter = key_input(KeyCode::Enter, ElementState::Pressed);
    assert!(!app.keyboard_input(&path(".#0"), enter).unwrap());
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    assert!(!app.keyboard_input(&path(".#0"), tab).unwrap());
    assert_eq!(value(&app), "a");
    assert_eq!(host(&app).edits, ["a"]);
}

// Focus.

/// Builds a window with the text inputs `a` and `b`.
#[derive(Debug, Clone, Default, Widget)]
struct TwoInputs {
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for TwoInputs {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Window::new("window")
            .with_child(TextInput::new().with_key("a").arc())?
            .with_child(TextInput::new().with_key("b").arc())?
            .arc()
            .into())
    }
}

/// Paths of the widgets that have the `:focus` pseudo-class.
fn with_focus(app: &App) -> Vec<&'static str> {
    let paths = [".#0", ".#0.a", ".#0.a.#0", ".#0.b", ".#0.b.#0"];
    let is_focused = |at: &&str| app.ui().is_focused(id(app, at)).unwrap();
    paths.into_iter().filter(is_focused).collect()
}

fn input_value<'a>(app: &'a App, at: &str) -> &'a str {
    app.ui().widget_at::<TextInput>(&path(at)).unwrap().value()
}

#[test]
fn input_is_focused_with_its_text_by_click_and_tab() {
    let mut app = test_app_with_font(TwoInputs::new());
    let window = id(&app, ".#0");
    // The first input is focused at start. The text is its delegate.
    assert_eq!(app.ui().focusable_widgets(window).count(), 2);
    assert_eq!(with_focus(&app), [".#0.a", ".#0.a.#0"]);
    assert!(app.ui().is_ime_allowed(window));

    // A click on the text of an input focuses the input.
    click_at(&mut app, &path(".#0.b.#0"));
    assert_eq!(with_focus(&app), [".#0.b", ".#0.b.#0"]);
    let key = key_input(KeyCode::Char('x'), ElementState::Pressed);
    app.window_keyboard_input(window, key).unwrap();
    assert_eq!(input_value(&app, ".#0.b"), "x");
    assert_eq!(input_value(&app, ".#0.a"), "");

    // The input doesn't consume Tab.
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    app.window_keyboard_input(window, tab).unwrap();
    assert_eq!(with_focus(&app), [".#0.a", ".#0.a.#0"]);
    assert_eq!(input_value(&app, ".#0.b"), "x");
    click_at(&mut app, &path(".#0.b"));
    assert_eq!(with_focus(&app), [".#0.b", ".#0.b.#0"]);
}

#[test]
fn disabled_input_cannot_be_focused_or_edited_by_window_input() {
    let input = TextInput::new().with_enabled(false);
    let window = Window::new("window")
        .with_child(input.with_key("a").arc())
        .unwrap();
    let mut app = test_app_with_font(window);
    let root = app.ui().root();
    assert_eq!(app.ui().focused_widget(root), None);
    let key = key_input(KeyCode::Char('x'), ElementState::Pressed);
    app.window_keyboard_input(root, key).unwrap();
    assert_eq!(input_value(&app, ".a"), "");
    assert!(!app.ui().is_ime_allowed(root));
}

#[test]
fn press_on_text_puts_cursor_at_pointer_and_pointer_enters_input() {
    let window = Window::new("window")
        .with_child(TextInput::new().with_key("input").arc())
        .unwrap();
    let mut app = test_app_with_font(window);
    let (input, text) = (path(".input"), path(".input.#0"));
    let input_id = app.ui().find(&input).unwrap();
    assert_eq!(app.ui().focused_widget(app.ui().root()), Some(input_id));
    for char in "abc".chars() {
        let key = key_input(KeyCode::Char(char), ElementState::Pressed);
        assert!(app.keyboard_input(&input, key).unwrap());
    }

    // The pointer is at the start of the text.
    let text_id = app.ui().find(&text).unwrap();
    let rect = app.ui().rect_in_window(text_id).unwrap().unwrap();
    let pos = Point::new(rect.left(), rect.top() + rect.size_y() / 2);
    let window = app.ui().root();
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
    // The text doesn't consume the movement.
    assert!(app.ui().is_hovered(input_id).unwrap());
    for state in [ElementState::Pressed, ElementState::Released] {
        app.mouse_input(window, DeviceId::dummy(), state, MouseButton::Left)
            .unwrap();
    }
    assert_eq!(app.ui().focused_widget(window), Some(input_id));
    let key = key_input(KeyCode::Char('x'), ElementState::Pressed);
    assert!(app.keyboard_input(&input, key).unwrap());
    let input_widget = app.ui().widget(input_id).unwrap();
    assert_eq!(
        input_widget.downcast_ref::<TextInput>().unwrap().value(),
        "xabc"
    );
}

// Accessibility.

/// Creates an application without a theme whose root widget is a window
/// with an empty `TextInput` at `.a` that has a padding.
fn padded_app() -> App {
    let window = Window::new("window")
        .with_child(TextInput::new().with_key("a").arc())
        .unwrap();
    test_app_builder(window)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css("TextInput { width: 100px; padding: 4px }")
        .unwrap()
        .build()
        .unwrap()
}

#[test]
fn accessibility_delegate_is_text() {
    let mut widget = TextInput::new();
    assert_eq!(widget.accessibility_delegate(), Some(path(".#0")));
    assert!(widget.as_widget_with_accessibility().is_some());
    assert!(widget.as_widget_with_accessibility_mut().is_some());
    assert!(widget.accessibility.is_enabled());
}

#[test]
fn node_of_text_has_bounds_of_widget() {
    let mut app = padded_app();
    let tree = accessibility_tree(&mut app, &path("root"));
    // The runs have the position of the text, which takes the area inside the padding.
    assert_eq!(
        tree,
        "tree root=root\n\
         root: Window label=\"window\" children=[.a.#0]\n\
         .a.#0: TextInput value=\"\" bounds=0,0 100x24 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=4,4 92x16\n\
         focus=.a.#0\n"
    );
}

// Two owners of the same input.

/// Specifies the value of an input that it receives from its owner.
/// Only accepts digits.
#[derive(Debug, Clone, Widget)]
struct DigitsOnly {
    #[property(required)]
    input: Property<Input>,
    digits: String,
    #[debug(skip)]
    common: WidgetCommon,
}

/// `TextInput` that is never equal to another one.
#[derive(Debug, Clone)]
struct Input(TextInput);

impl PartialEq for Input {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

impl Build for DigitsOnly {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let input = self.input().0.clone();
        Ok(input
            .with_value(&self.digits)
            .on_value_change_requested(ctx, |this: &mut Self, event| {
                this.digits = event.into_data();
                this.digits.retain(|char| char.is_ascii_digit());
                Ok(())
            })
            .arc()
            .into())
    }
}

/// Creates the input of `DigitsOnly` and observes its value.
#[derive(Debug, Clone, Default, Widget)]
struct Observer {
    values: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Observer {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let input = TextInput::new().on_value_changed(ctx, |this: &mut Self, event| {
            this.values.push(event.into_data());
            Ok(())
        });
        Ok(DigitsOnly::new(Input(input)).arc().into())
    }
}

#[test]
fn observer_only_receives_values_accepted_by_owner() {
    let mut app = test_app_with_font(Observer::new());
    // `a` is rejected twice: the input remains usable, and the text is restored each time.
    for (char, expected) in [
        ('1', "1"),
        ('a', "1"),
        ('a', "1"),
        ('2', "12"),
        ('b', "12"),
        ('3', "123"),
    ] {
        app.keyboard_input(
            &path(".#0.#0"),
            key_input(KeyCode::Char(char), ElementState::Pressed),
        )
        .unwrap();
        let input = app.ui().widget_at::<TextInput>(&path(".#0.#0")).unwrap();
        assert_eq!(input.value(), expected, "{char}");
    }
    let observer = app.ui().widget_at::<Observer>(&path("root")).unwrap();
    assert_eq!(observer.values, ["1", "12", "123"]);
}

// Scrolling.

const LONG: &str = "A value that is much longer than the input";

/// Creates a window with a `TextInput` at `.input` that has the built-in theme:
/// it's 130 wide, and its text is shown in the area from 4 to 126.
fn scrolled_app() -> App {
    let window = Window::new("window")
        .with_child(TextInput::new().with_key("input").arc())
        .unwrap();
    test_app_with_font(window)
}

/// The left and the right edges of the text of the input and of its shown part,
/// in the coordinates of the input.
fn text_span(app: &App) -> ((i32, i32), (i32, i32)) {
    let geometry = app.ui().geometry(id(app, ".input.#0")).unwrap().unwrap();
    let span = |rect: Rect| (rect.left().to_i32(), rect.right().to_i32());
    (span(geometry.rect()), span(geometry.clip))
}

/// Sends a key to the input, which must consume it.
fn press_in(app: &mut App, input: KeyboardInput) {
    assert!(app.keyboard_input(&path(".input"), input).unwrap());
}

fn type_in(app: &mut App, text: &str) {
    for char in text.chars() {
        let key = if char == ' ' {
            KeyCode::Space
        } else {
            KeyCode::Char(char)
        };
        press_in(app, key_input(key, ElementState::Pressed));
    }
}

#[test]
fn long_text_is_cut_off_and_scrolled_to_cursor() {
    let mut app = scrolled_app();
    // A short text takes the area inside the padding and the border.
    type_in(&mut app, "ab");
    assert_eq!(text_span(&app), ((4, 126), (4, 126)));

    type_in(&mut app, LONG);
    let ((left, right), shown) = text_span(&app);
    assert_eq!(shown, (4, 126));
    assert!(left < 4, "{left}");
    // The cursor is next to the last character, which can end before the last pixel
    // of the text.
    assert!((126..=127).contains(&right), "{right}");

    // The cursor stays in the shown part, so the text is not moved.
    let shortcuts = standard_shortcuts();
    press_in(&mut app, shortcut_press(&shortcuts.move_to_previous_char));
    assert_eq!(text_span(&app).0, (left, right));

    press_in(&mut app, shortcut_press(&shortcuts.move_to_start_of_line));
    assert_eq!(text_span(&app), ((4, 4 + right - left), (4, 126)));
    press_in(&mut app, shortcut_press(&shortcuts.move_to_end_of_line));
    assert_eq!(text_span(&app).0, (left, right));
}

#[test]
fn text_is_moved_back_when_it_gets_shorter() {
    let mut app = scrolled_app();
    type_in(&mut app, LONG);
    assert!(text_span(&app).0.0 < 4);
    press_in(&mut app, shortcut_press(&standard_shortcuts().select_all));
    type_in(&mut app, "x");
    assert_eq!(text_span(&app), ((4, 126), (4, 126)));
}

#[test]
fn text_is_moved_back_when_input_gets_wider() {
    let mut app = scrolled_app();
    type_in(&mut app, LONG);
    assert!(text_span(&app).0.0 < 4);
    app.system_mut()
        .add_css("TextInput { width: 600px }")
        .unwrap();
    app.process_events().unwrap();
    assert_eq!(text_span(&app), ((4, 596), (4, 596)));
}

#[test]
fn press_next_to_short_text_puts_cursor_at_its_end() {
    let mut app = scrolled_app();
    type_in(&mut app, "abc");
    press_in(
        &mut app,
        shortcut_press(&standard_shortcuts().move_to_start_of_line),
    );
    let window = app.ui().root();
    let rect = app.ui().rect_in_window(id(&app, ".input")).unwrap();
    let rect = rect.unwrap();
    let pos = Point::new(
        rect.right() - PhysicalPixels::from_i32(10),
        rect.top() + rect.size_y() / 2,
    );
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        app.mouse_input(window, DeviceId::dummy(), state, MouseButton::Left)
            .unwrap();
    }
    type_in(&mut app, "x");
    let input = app.ui().widget_at::<TextInput>(&path(".input")).unwrap();
    assert_eq!(input.value(), "abcx");
}

#[test]
fn press_in_padding_is_handled_by_text() {
    let mut app = scrolled_app();
    type_in(&mut app, "abc");
    let window = app.ui().root();
    let rect = app.ui().rect_in_window(id(&app, ".input")).unwrap();
    let rect = rect.unwrap();
    let text = app.ui().geometry(id(&app, ".input.#0")).unwrap().unwrap();
    // The text is inside the border and the paddings of the input, and the area
    // where it receives mouse events is the whole input.
    assert!(text.clip.top() > PhysicalPixels::ZERO);
    assert_eq!(
        text.mouse_area,
        Some(Rect::from_pos_size(Point::default(), rect.size()))
    );

    // Above the text, in the top border of the input.
    let pos = Point::new(rect.right() - PhysicalPixels::from_i32(10), rect.top());
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
    app.mouse_input(
        window,
        DeviceId::dummy(),
        ElementState::Pressed,
        MouseButton::Left,
    )
    .unwrap();
    // The text has consumed the press.
    assert_eq!(app.ui().mouse_grabber(window), Some(id(&app, ".input.#0")));
    app.mouse_input(
        window,
        DeviceId::dummy(),
        ElementState::Released,
        MouseButton::Left,
    )
    .unwrap();
    // The cursor is at the start of the text: the pointer was above the first line.
    type_in(&mut app, "x");
    let input = app.ui().widget_at::<TextInput>(&path(".input")).unwrap();
    assert_eq!(input.value(), "xabc");
}

#[test]
fn selected_text_follows_text() {
    let mut app = scrolled_app();
    let selected = |app: &App| {
        let input = app.ui().widget_at::<TextInput>(&path(".input")).unwrap();
        input.selected_text().map(str::to_owned)
    };
    assert_eq!(selected(&app), None);
    type_in(&mut app, "abc");
    assert_eq!(selected(&app), None);
    press_in(&mut app, shortcut_press(&standard_shortcuts().select_all));
    assert_eq!(selected(&app).as_deref(), Some("abc"));
    // The edit replaces the selected text.
    type_in(&mut app, "x");
    assert_eq!(selected(&app), None);
}

/// A window with a button that takes the focus and with a text input that has
/// the specified value, below the shown part of a scroll area.
fn page(value: &str) -> WidgetArc {
    let content = Block::vertical()
        .with_child(
            Block::new()
                .with_style("height: 300px")
                .with_key("above")
                .arc(),
        )
        .unwrap()
        .with_child(TextInput::new().with_value(value).with_key("input").arc())
        .unwrap();
    let outer = ScrollArea::new(content.arc())
        .with_style("size-policy-x: expanding; size-policy-y: expanding");
    Window::new("window")
        .with_child(Button::new("first").with_key("first").arc())
        .unwrap()
        .with_child(outer.with_key("outer").arc())
        .unwrap()
        .arc()
}

#[test]
fn value_set_by_owner_is_scrolled_to_its_end_in_input_without_focus() {
    const INPUT: &str = ".#0.outer.0.input";
    let mut app = test_app_with_font(Proxy::new(page("")));
    let window = id(&app, ".#0");
    app.resized(window, Some(Size::new(200.ppx(), 150.ppx())))
        .unwrap();
    app.process_events().unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ".#0.first")));
    let scroll_x = |app: &App| {
        let input = app.ui().widget_at::<TextInput>(&path(INPUT)).unwrap();
        input.scroll_x
    };
    let outer_scroll = |app: &App| {
        let outer = app.ui().widget_at::<ScrollArea>(&path(".#0.outer"));
        outer.unwrap().scroll_y()
    };
    assert_eq!((scroll_x(&app), outer_scroll(&app)), (0, 0));

    let root = app.ui().root();
    let proxy = app.ui_mut().widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = page(LONG);
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
    // The cursor is at the end of the new value, and the input shows it.
    assert!(scroll_x(&app) > 0);
    let text = app.ui().geometry(id(&app, &format!("{INPUT}.#0")));
    let text = text.unwrap().unwrap().rect();
    let input = app.ui().geometry(id(&app, INPUT)).unwrap().unwrap().size;
    // The text ends at the padding and the border of the input. The position
    // of the cursor is rounded down and the width of the text is rounded up,
    // so the text can be a pixel longer.
    let end = input.x() - 4.ppx();
    assert!(
        text.right() >= end && text.right() <= end + 1.ppx(),
        "{text:?}"
    );
    // The scroll area doesn't move to the input: the user has not done anything with it.
    assert_eq!(outer_scroll(&app), 0);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ".#0.first")));
}
