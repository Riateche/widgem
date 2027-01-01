use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        event::event_queue,
        input::FocusReason,
        key::{Key, KeyPath},
        style::{PseudoClasses, ResourceOrigin, StyleSheet, WidgetWithStyle, computed::ImageStyle},
        test_widgets::{
            KeyCode, UpdateForTests, accessibility_changes, accessibility_tree, built_children,
            click_at, key_input, log_builds, log_events, mouse_button, move_mouse_to, test_app,
            test_app_builder, window_of,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix},
        widget::{TypeMismatch, UpdateFlags, WidgetCommon},
        widgets::{Button, Window},
    },
    derive_more::Debug,
    std::sync::Arc,
    tracing_test::traced_test,
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::{self, NamedKey},
    },
};

/// Path of the checkbox built by `Host`.
const CHECKBOX: &str = ".#0.checkbox";
/// Path of the image of the checkbox built by `Host`.
const INDICATOR: &str = ".#0.checkbox.indicator";
/// Path of the text of the checkbox built by `Host`.
const TEXT: &str = ".#0.checkbox.text";

/// How `Host` provides `is_checked` of its checkbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    /// The checkbox keeps the value.
    #[default]
    Unspecified,
    /// The host specifies `value` and handles the requests to change it.
    Specified,
    /// The host binds `value`.
    Bound,
}

/// Builds a window with a checkbox and records the events of the checkbox.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    mode: Mode,
    /// Whether the requests to change a specified value are ignored.
    read_only: bool,
    disabled: bool,
    /// Whether the checkbox has no name.
    unnamed: bool,
    /// The value of `is_checked`, unless it's unspecified.
    value: bool,
    /// The values that `is_checked_changed` was emitted with.
    changed: Vec<bool>,
    /// The values that `is_checked_change_requested` was emitted with.
    requested: Vec<bool>,
    /// The values that `held_down_changed` was emitted with.
    held_down: Vec<bool>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn with_mode(mode: Mode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    fn checked_changed(&mut self, event: Event<'_, bool>) -> anyhow::Result<()> {
        self.changed.push(event.into_data());
        Ok(())
    }

    fn change_requested(&mut self, event: Event<'_, bool>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.requested.push(value);
        if !self.read_only {
            self.value = value;
        }
        Ok(())
    }

    fn held_down_changed(&mut self, event: Event<'_, bool>) -> anyhow::Result<()> {
        self.held_down.push(event.into_data());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let name = if self.unnamed { "" } else { "Option" };
        let mut checkbox = Checkbox::new(name)
            .with_enabled(!self.disabled)
            .on_checked_changed(ctx, Self::checked_changed)
            .on_held_down_changed(ctx, Self::held_down_changed);
        match self.mode {
            Mode::Unspecified => {}
            Mode::Specified => {
                checkbox = checkbox
                    .with_checked(self.value)
                    .on_checked_change_requested(ctx, Self::change_requested);
            }
            Mode::Bound => checkbox = checkbox.bind_checked(ctx, bind!(self.value)),
        }
        let window = Window::new("test").with_child(checkbox.with_key("checkbox").arc())?;
        Ok(window.arc().into())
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

/// Changes the host and builds it again.
fn change_host(app: &mut App, change: impl FnOnce(&mut Host)) {
    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    change(host.downcast_mut::<Host>().unwrap());
    tree.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

fn checkbox(app: &App) -> &Checkbox {
    app.ui().widget_at::<Checkbox>(&path(CHECKBOX)).unwrap()
}

fn is_checked(app: &App) -> bool {
    checkbox(app).is_checked()
}

fn pseudoclasses(app: &App) -> PseudoClasses {
    checkbox(app).pseudoclasses()
}

fn is_active(app: &App) -> bool {
    pseudoclasses(app).contains(PseudoClasses::ACTIVE)
}

/// Returns the file name of the image that the stylesheet has chosen for the checkbox.
fn indicator(app: &App) -> String {
    let style = app.ui().style_at::<ImageStyle>(&path(INDICATOR)).unwrap();
    style.content.as_ref().unwrap().path().to_owned()
}

/// Moves the mouse pointer to the centre of the checkbox.
fn move_to_checkbox(app: &mut App) {
    move_mouse_to(app, &path(CHECKBOX));
}

/// Moves the mouse pointer to a position that is not over any widget.
fn move_out(app: &mut App) {
    let window = window_of(app, &path(CHECKBOX));
    let pos = Point::new((-10).ppx(), (-10).ppx());
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn mouse(app: &mut App, state: ElementState, button: MouseButton) {
    mouse_button(app, &path(CHECKBOX), state, button);
}

fn press(app: &mut App) {
    mouse(app, ElementState::Pressed, MouseButton::Left);
}

fn release(app: &mut App) {
    mouse(app, ElementState::Released, MouseButton::Left);
}

fn grabber(app: &App) -> Option<WidgetId> {
    app.ui().mouse_grabber(window_of(app, &path(CHECKBOX)))
}

/// Sends a key event to the checkbox. Returns whether the checkbox has consumed it.
fn key(app: &mut App, key: KeyCode, state: ElementState) -> bool {
    app.keyboard_input(&path(CHECKBOX), key_input(key, state))
        .unwrap()
}

fn space(app: &mut App, state: ElementState) {
    assert!(key(app, KeyCode::Space, state));
}

/// Makes the window active and gives the checkbox the keyboard focus.
fn focus(app: &mut App) {
    let (checkbox, window) = (id(app, CHECKBOX), window_of(app, &path(CHECKBOX)));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(checkbox, FocusReason::Keyboard).unwrap();
}

// Properties.

#[test]
fn new_uses_defaults() {
    let checkbox = Checkbox::new("Option");
    assert_eq!(checkbox.name(), "Option");
    assert!(!checkbox.is_checked());
    assert_eq!(checkbox.pseudoclasses(), PseudoClasses::empty());
}

#[test]
fn builders() {
    let checkbox = Checkbox::new("Option").with_checked(true);
    assert!(checkbox.is_checked());
    assert_eq!(checkbox.pseudoclasses(), PseudoClasses::CHECKED);
    assert!(!Checkbox::new("Option").with_checked(false).is_checked());
}

#[test]
fn update_overwrites_name() {
    let mut checkbox = Checkbox::new("old");
    let flags = checkbox.update_for_tests(&Checkbox::new("new")).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert!(!flags.contains(UpdateFlags::style_modified));
    assert_eq!(checkbox.name(), "new");
    let flags = checkbox.update_for_tests(&Checkbox::new("new")).unwrap();
    assert!(!flags.contains(UpdateFlags::data_modified));
}

#[test]
fn update_takes_specified_value_and_resets_it_later() {
    let mut checkbox = Checkbox::new("Option");
    let new = Checkbox::new("Option").with_checked(true);
    // The style depends on the value.
    let flags = checkbox.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified | UpdateFlags::style_modified));
    assert!(checkbox.is_checked());
    let flags = checkbox.update_for_tests(&new).unwrap();
    assert!(!flags.intersects(UpdateFlags::data_modified | UpdateFlags::style_modified));

    let flags = checkbox.update_for_tests(&Checkbox::new("Option")).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified | UpdateFlags::style_modified));
    assert!(!checkbox.is_checked());
}

#[test]
fn update_that_only_specifies_the_same_value_does_not_change_style() {
    let mut checkbox = Checkbox::new("Option");
    let new = Checkbox::new("Option").with_checked(false);
    let flags = checkbox.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert!(!flags.contains(UpdateFlags::style_modified));
}

#[test]
fn update_rejects_other_type() {
    let mut checkbox = Checkbox::new("Option");
    assert_eq!(
        checkbox.update_for_tests(&Button::new("Option")),
        Err(TypeMismatch)
    );
    assert_eq!(checkbox.name(), "Option");
}

#[test]
fn update_replaces_handlers_without_modification() {
    let (sender, queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut checkbox = Checkbox::new("Option");
    let new = Checkbox::new("Option").on_held_down_changed(&ctx, Host::held_down_changed);
    let flags = checkbox.update_for_tests(&new).unwrap();
    assert!(!flags.contains(UpdateFlags::data_modified));
    checkbox.held_down_changed.emit(true);
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    let flags = checkbox.update_for_tests(&Checkbox::new("Option")).unwrap();
    assert!(!flags.contains(UpdateFlags::data_modified));
    checkbox.held_down_changed.emit(true);
    assert!(queue.is_empty());
}

#[test]
fn clone_box() {
    let copy = Checkbox::new("Option").with_checked(true).clone_box();
    let copy = copy.downcast_ref::<Checkbox>().unwrap();
    assert_eq!(copy.name(), "Option");
    assert!(copy.is_checked());
}

// Built widgets.

#[test]
fn builds_indicator_before_text() {
    let children = built_children(&Checkbox::new("Option"));
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("indicator"), &Key::from("text")]
    );
    // The image is specified by the stylesheet.
    let indicator = children.get(&Key::from("indicator")).unwrap();
    assert_eq!(indicator.downcast_ref::<Image>().unwrap().pixmap(), None);
    let text = children.get(&Key::from("text")).unwrap();
    assert_eq!(text.downcast_ref::<Text>().unwrap().text(), "Option");
    // The appearance comes from the theme.
    for (_key, child) in children.iter() {
        let style = child.as_widget_with_style().unwrap().as_ref();
        assert!(style.declarations().is_empty());
    }
}

#[test]
fn builds_the_same_widgets_when_checked() {
    let children = built_children(&Checkbox::new("Option").with_checked(true));
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("indicator"), &Key::from("text")]
    );
}

#[test]
fn text_is_not_built_without_name() {
    let children = built_children(&Checkbox::new(""));
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("indicator")]
    );
}

#[test]
fn tree_shape() {
    let app = test_app(Host::default()).unwrap();
    let dump = app.ui().dump();
    let lines: Vec<&str> = dump
        .lines()
        .filter(|line| line.starts_with(CHECKBOX))
        .collect();
    assert_eq!(
        lines,
        [
            concat!(
                ".#0.checkbox Checkbox { name: Specified(\"Option\"), is_checked: Unspecified(false), ",
                "is_active: false, press: PressState { is_pressed: false, is_pressed_by_key: false, ",
                "was_pressed_but_moved_out: false }, .. }",
            ),
            ".#0.checkbox.indicator Image { pixmap: Unspecified(None), is_prescaled: Unspecified(false), .. }",
            ".#0.checkbox.text Text { text: Specified(\"Option\"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }",
        ]
    );
}

#[test]
fn name_can_be_removed_and_added() {
    let mut app = test_app(Host::default()).unwrap();
    let len = app.ui().len();
    change_host(&mut app, |host| host.unnamed = true);
    assert!(app.ui().find(&path(TEXT)).is_none());
    assert_eq!(app.ui().len(), len - 1);
    // The checkbox still works.
    click_at(&mut app, &path(INDICATOR));
    assert!(is_checked(&app));
    change_host(&mut app, |host| host.unnamed = false);
    assert_eq!(app.ui().len(), len);
    assert!(is_checked(&app));
}

// Toggling with the mouse.

#[test]
fn left_mouse_button_release_toggles() {
    let mut app = test_app(Host::default()).unwrap();
    let (host_id, checkbox) = (id(&app, "root"), id(&app, CHECKBOX));
    move_to_checkbox(&mut app);
    press(&mut app);
    assert!(!is_checked(&app));
    assert_eq!(grabber(&app), Some(checkbox));
    let events = log_events(app.ui_mut());
    release(&mut app);
    assert!(is_checked(&app));
    assert_eq!(grabber(&app), None);
    // The host handles `held_down_changed` and `is_checked_changed`.
    assert_eq!(events.take(), [host_id, host_id]);
    assert_eq!(host(&app).changed, [true]);

    click_at(&mut app, &path(CHECKBOX));
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);
    assert!(host(&app).requested.is_empty());
}

#[test]
fn click_on_any_part_toggles() {
    // The children of the checkbox don't consume the events.
    let mut app = test_app(Host::default()).unwrap();
    click_at(&mut app, &path(INDICATOR));
    assert!(is_checked(&app));
    click_at(&mut app, &path(TEXT));
    assert!(!is_checked(&app));
    click_at(&mut app, &path(CHECKBOX));
    assert!(is_checked(&app));
}

#[test]
fn release_outside_does_not_toggle() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    press(&mut app);
    assert!(is_active(&app));
    // The checkbox grabs the mouse, so it knows that the pointer has left it.
    move_out(&mut app);
    assert!(!is_active(&app));
    release(&mut app);
    assert!(!is_checked(&app));
    assert!(!is_active(&app));
    assert!(host(&app).changed.is_empty());
    // Returning after the release doesn't press it.
    move_to_checkbox(&mut app);
    assert!(!is_active(&app));
}

#[test]
fn returning_and_releasing_toggles() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    press(&mut app);
    move_out(&mut app);
    move_to_checkbox(&mut app);
    assert!(is_active(&app));
    assert!(!is_checked(&app));
    release(&mut app);
    assert!(is_checked(&app));
}

#[test]
fn other_mouse_buttons_do_not_toggle() {
    let mut app = test_app(Host::default()).unwrap();
    let checkbox = id(&app, CHECKBOX);
    move_to_checkbox(&mut app);
    for other in [MouseButton::Right, MouseButton::Middle] {
        mouse(&mut app, ElementState::Pressed, other);
        // The checkbox consumes the input and ignores it.
        assert_eq!(grabber(&app), Some(checkbox));
        assert!(!is_active(&app));
        mouse(&mut app, ElementState::Released, other);
        assert_eq!(grabber(&app), None);
    }
    // A release without a press.
    release(&mut app);
    assert!(!is_checked(&app));
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn disabled_checkbox_ignores_mouse() {
    let host = Host {
        disabled: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    move_to_checkbox(&mut app);
    press(&mut app);
    assert!(!is_active(&app));
    assert_eq!(grabber(&app), None);
    release(&mut app);
    assert!(!is_checked(&app));
    assert!(self::host(&app).held_down.is_empty());
}

#[test]
fn toggling_keeps_widgets() {
    let mut app = test_app(Host::default()).unwrap();
    let (host_id, text) = (id(&app, "root"), id(&app, TEXT));
    let len = app.ui().len();
    let builds = log_builds(app.ui_mut());
    click_at(&mut app, &path(CHECKBOX));
    assert!(builds.take().contains(&host_id));
    assert_eq!(id(&app, TEXT), text);
    assert_eq!(app.ui().len(), len);
    assert!(is_checked(&app));
}

// Toggling with the keyboard.

#[test]
fn space_key_release_toggles() {
    let mut app = test_app(Host::default()).unwrap();
    space(&mut app, ElementState::Pressed);
    assert!(!is_checked(&app));
    // The events repeated by the OS while the key is held down are ignored.
    let repeat = key_input(KeyCode::Space, ElementState::Pressed).with_repeat(true);
    assert!(app.keyboard_input(&path(CHECKBOX), repeat).unwrap());
    assert!(!is_checked(&app));
    space(&mut app, ElementState::Released);
    assert!(is_checked(&app));
    assert_eq!(host(&app).changed, [true]);

    for state in [ElementState::Pressed, ElementState::Released] {
        space(&mut app, state);
    }
    assert!(!is_checked(&app));
}

#[test]
fn space_key_is_recognized_by_physical_key() {
    let mut app = test_app(Host::default()).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        let input =
            key_input(KeyCode::Char('x'), state).with_physical_key(keyboard::KeyCode::Space);
        assert!(app.keyboard_input(&path(CHECKBOX), input).unwrap());
    }
    assert!(is_checked(&app));
}

#[test]
fn enter_key_is_not_consumed() {
    let mut app = test_app(Host::default()).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        assert!(!key(&mut app, KeyCode::Enter, state));
        let numpad = KeyboardInput::named(NamedKey::Enter, state)
            .with_physical_key(keyboard::KeyCode::NumpadEnter);
        assert!(!app.keyboard_input(&path(CHECKBOX), numpad).unwrap());
    }
    assert!(!is_checked(&app));
    assert!(!is_active(&app));
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn other_keyboard_input_does_not_toggle() {
    let mut app = test_app(Host::default()).unwrap();
    // A release without a press.
    space(&mut app, ElementState::Released);
    for other in [KeyCode::Char(' '), KeyCode::Char('a'), KeyCode::Backspace] {
        for state in [ElementState::Pressed, ElementState::Released] {
            assert!(!key(&mut app, other, state));
        }
    }
    assert!(!is_checked(&app));
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn space_key_and_mouse_do_not_toggle_twice() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    // The key is ignored while the mouse holds the checkbox.
    press(&mut app);
    for state in [ElementState::Pressed, ElementState::Released] {
        space(&mut app, state);
    }
    assert!(is_active(&app));
    assert!(!is_checked(&app));
    release(&mut app);
    assert!(is_checked(&app));

    // The mouse takes over the checkbox that the key holds.
    space(&mut app, ElementState::Pressed);
    press(&mut app);
    space(&mut app, ElementState::Released);
    assert!(is_active(&app));
    assert!(is_checked(&app));
    release(&mut app);
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);
    assert_eq!(host(&app).held_down, [true, false, true, false]);
}

#[test]
fn losing_focus_releases_checkbox_held_with_space_key() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app);
    space(&mut app, ElementState::Pressed);
    assert!(is_active(&app));
    let window = window_of(&app, &path(CHECKBOX));
    app.window_focus_changed(window, false).unwrap();
    assert!(!is_active(&app));
    assert_eq!(host(&app).held_down, [true, false]);
    // The release doesn't toggle any more.
    space(&mut app, ElementState::Released);
    assert!(!is_checked(&app));
    assert!(host(&app).changed.is_empty());
}

// The `held_down_changed` event.

#[test]
fn held_down_changed_follows_mouse_button() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    assert!(host(&app).held_down.is_empty());
    press(&mut app);
    assert_eq!(host(&app).held_down, [true]);
    release(&mut app);
    assert_eq!(host(&app).held_down, [true, false]);
}

#[test]
fn held_down_changed_follows_space_key() {
    let mut app = test_app(Host::default()).unwrap();
    space(&mut app, ElementState::Pressed);
    assert_eq!(host(&app).held_down, [true]);
    let repeat = key_input(KeyCode::Space, ElementState::Pressed).with_repeat(true);
    app.keyboard_input(&path(CHECKBOX), repeat).unwrap();
    assert_eq!(host(&app).held_down, [true]);
    space(&mut app, ElementState::Released);
    assert_eq!(host(&app).held_down, [true, false]);
}

#[test]
fn held_down_changed_is_emitted_when_pointer_leaves_and_returns() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    press(&mut app);
    move_out(&mut app);
    assert_eq!(host(&app).held_down, [true, false]);
    move_to_checkbox(&mut app);
    assert_eq!(host(&app).held_down, [true, false, true]);
    move_out(&mut app);
    assert_eq!(host(&app).held_down, [true, false, true, false]);
    // The checkbox is not held down already.
    release(&mut app);
    assert_eq!(host(&app).held_down, [true, false, true, false]);
    assert!(!is_checked(&app));
}

#[test]
fn held_down_changed_is_emitted_when_held_checkbox_is_disabled() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_checkbox(&mut app);
    press(&mut app);
    change_host(&mut app, |host| host.disabled = true);
    assert!(!is_active(&app));
    assert_eq!(grabber(&app), None);
    assert_eq!(host(&app).held_down, [true, false]);

    // The checkbox isn't pressed when it's enabled again.
    change_host(&mut app, |host| host.disabled = false);
    release(&mut app);
    assert!(!is_active(&app));
    assert!(!is_checked(&app));
    // It can be toggled as usual.
    press(&mut app);
    release(&mut app);
    assert!(is_checked(&app));
    assert_eq!(host(&app).held_down, [true, false, true, false]);
}

#[test]
fn held_down_changed_is_emitted_when_window_loses_focus() {
    let mut app = test_app(Host::default()).unwrap();
    let window = window_of(&app, &path(CHECKBOX));
    move_to_checkbox(&mut app);
    press(&mut app);
    app.window_focus_changed(window, false).unwrap();
    assert!(!is_active(&app));
    assert_eq!(host(&app).held_down, [true, false]);
    release(&mut app);
    assert!(!is_checked(&app));
}

#[test]
fn events_without_handlers_do_nothing() {
    let window = Window::new("test")
        .with_child(Checkbox::new("Option").with_key("checkbox").arc())
        .unwrap();
    let mut app = test_app(window).unwrap();
    let events = log_events(app.ui_mut());
    click_at(&mut app, &path(".checkbox"));
    assert_eq!(events.take(), []);
    let checkbox = app.ui().widget_at::<Checkbox>(&path(".checkbox")).unwrap();
    assert!(checkbox.is_checked());
}

// The `is_checked` property.

#[test]
fn unspecified_value_is_kept_when_checkbox_is_built_again() {
    let mut app = test_app(Host::default()).unwrap();
    click_at(&mut app, &path(CHECKBOX));
    assert!(is_checked(&app));
    change_host(&mut app, |host| host.read_only = true);
    assert!(is_checked(&app));
    assert_eq!(host(&app).changed, [true]);
}

#[test]
fn specified_value_changes_when_host_accepts_request() {
    let mut app = test_app(Host::with_mode(Mode::Specified)).unwrap();
    click_at(&mut app, &path(CHECKBOX));
    assert_eq!(host(&app).requested, [true]);
    assert!(host(&app).value);
    assert!(is_checked(&app));
    assert_eq!(host(&app).changed, [true]);

    click_at(&mut app, &path(CHECKBOX));
    assert_eq!(host(&app).requested, [true, false]);
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);
}

#[test]
fn specified_value_does_not_change_when_host_ignores_request() {
    let host = Host {
        read_only: true,
        value: true,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(host).unwrap();
    assert!(is_checked(&app));
    click_at(&mut app, &path(CHECKBOX));
    assert!(is_checked(&app));
    assert_eq!(self::host(&app).requested, [false]);
    assert!(self::host(&app).changed.is_empty());
    // The same request is made again.
    click_at(&mut app, &path(CHECKBOX));
    assert_eq!(self::host(&app).requested, [false, false]);
    assert!(is_checked(&app));
}

#[test]
fn host_changes_specified_value() {
    let mut app = test_app(Host::with_mode(Mode::Specified)).unwrap();
    change_host(&mut app, |host| host.value = true);
    assert!(is_checked(&app));
    assert_eq!(host(&app).changed, [true]);
    assert!(host(&app).requested.is_empty());
    change_host(&mut app, |host| host.value = false);
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);
}

#[test]
fn bound_value_follows_checkbox_and_host() {
    let mut app = test_app(Host::with_mode(Mode::Bound)).unwrap();
    click_at(&mut app, &path(CHECKBOX));
    assert!(host(&app).value);
    assert!(is_checked(&app));
    for state in [ElementState::Pressed, ElementState::Released] {
        space(&mut app, state);
    }
    assert!(!host(&app).value);
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);

    change_host(&mut app, |host| host.value = true);
    assert!(is_checked(&app));
    assert_eq!(host(&app).changed, [true, false, true]);
}

#[test]
fn value_is_reset_when_it_is_no_longer_specified() {
    let host = Host {
        value: true,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(host).unwrap();
    assert!(is_checked(&app));
    change_host(&mut app, |host| host.mode = Mode::Unspecified);
    assert!(!is_checked(&app));
    assert_eq!(self::host(&app).changed, [false]);
    // The checkbox keeps the value now.
    click_at(&mut app, &path(CHECKBOX));
    assert!(is_checked(&app));
    assert!(self::host(&app).requested.is_empty());
}

// Style.

#[test]
fn style_builders() {
    let checkbox = Checkbox::new("Option")
        .with_class("primary")
        .with_style("color: #ff0000");
    let properties = checkbox.as_widget_with_style().unwrap().as_ref();
    assert!(properties.has_class("primary"));
    assert_eq!(properties.inline(), "color: #ff0000");
    assert_eq!(checkbox.tag(), "Checkbox");
}

#[test]
fn is_active_while_held_down() {
    let mut app = test_app(Host::default()).unwrap();
    assert_eq!(pseudoclasses(&app), PseudoClasses::empty());
    move_to_checkbox(&mut app);
    press(&mut app);
    assert_eq!(pseudoclasses(&app), PseudoClasses::ACTIVE);
    release(&mut app);
    assert_eq!(pseudoclasses(&app), PseudoClasses::CHECKED);

    space(&mut app, ElementState::Pressed);
    assert_eq!(
        pseudoclasses(&app),
        PseudoClasses::ACTIVE | PseudoClasses::CHECKED
    );
    space(&mut app, ElementState::Released);
    assert_eq!(pseudoclasses(&app), PseudoClasses::empty());
}

#[test]
fn active_state_survives_building_of_parent() {
    let mut app = test_app(Host::default()).unwrap();
    // The host handles `held_down_changed` and builds the checkbox again.
    move_to_checkbox(&mut app);
    press(&mut app);
    assert_eq!(host(&app).held_down, [true]);
    assert!(is_active(&app));
    release(&mut app);
    assert!(is_checked(&app));
}

#[test]
fn theme_chooses_indicator_by_state() {
    let mut app = test_app(Host::default()).unwrap();
    assert_eq!(indicator(&app), "checkbox.svg");
    move_to_checkbox(&mut app);
    // The pointer over the checkbox doesn't change it.
    assert_eq!(indicator(&app), "checkbox.svg");
    press(&mut app);
    // The window is not active, so the focus is not shown.
    assert_eq!(indicator(&app), "checkbox_active.svg");
    move_out(&mut app);
    assert_eq!(indicator(&app), "checkbox.svg");
    move_to_checkbox(&mut app);
    release(&mut app);
    assert_eq!(indicator(&app), "checkbox_checked.svg");
    press(&mut app);
    assert_eq!(indicator(&app), "checkbox_checked_active.svg");
    release(&mut app);
    assert_eq!(indicator(&app), "checkbox.svg");
}

#[test]
fn theme_shows_focus_in_active_window() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app);
    assert_eq!(indicator(&app), "checkbox_focus.svg");
    space(&mut app, ElementState::Pressed);
    assert_eq!(indicator(&app), "checkbox_focus_active.svg");
    space(&mut app, ElementState::Released);
    assert_eq!(indicator(&app), "checkbox_checked_focus.svg");
    space(&mut app, ElementState::Pressed);
    assert_eq!(indicator(&app), "checkbox_checked_focus_active.svg");
    space(&mut app, ElementState::Released);
    assert_eq!(indicator(&app), "checkbox_focus.svg");

    let window = window_of(&app, &path(CHECKBOX));
    app.window_focus_changed(window, false).unwrap();
    assert_eq!(indicator(&app), "checkbox.svg");
}

#[test]
fn theme_shows_disabled_checkbox() {
    let host = Host {
        disabled: true,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(host).unwrap();
    assert_eq!(indicator(&app), "checkbox_disabled.svg");
    change_host(&mut app, |host| host.value = true);
    assert_eq!(indicator(&app), "checkbox_checked_disabled.svg");
    change_host(&mut app, |host| host.disabled = false);
    assert_eq!(indicator(&app), "checkbox_checked.svg");
}

#[test]
fn style_follows_value_changed_by_host() {
    // The value changes when the checkbox is updated, not in its event handler.
    let mut app = test_app(Host::with_mode(Mode::Specified)).unwrap();
    assert_eq!(indicator(&app), "checkbox.svg");
    change_host(&mut app, |host| host.value = true);
    assert_eq!(indicator(&app), "checkbox_checked.svg");
    change_host(&mut app, |host| host.value = false);
    assert_eq!(indicator(&app), "checkbox.svg");
}

#[test]
fn checkbox_has_size_of_indicator_without_name() {
    let window = Window::new("test")
        .with_child(Checkbox::new("").with_key("checkbox").arc())
        .unwrap();
    let app = test_app(window).unwrap();
    let size = app
        .ui()
        .geometry(id(&app, ".checkbox"))
        .unwrap()
        .unwrap()
        .size;
    assert_eq!((size.x().to_i32(), size.y().to_i32()), (14, 14));
}

#[test]
fn stylesheet_can_replace_indicator() {
    let image = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="6"/>"#;
    let origin = ResourceOrigin::bundle([("on.svg", &image[..])]);
    let css = "Checkbox:checked Image { content: url('on.svg') }";
    let sheet = StyleSheet::parse(css).unwrap().with_origin(origin);
    let mut app = test_app_builder(Host::default())
        .with_style_sheet(Arc::new(sheet))
        .build()
        .unwrap();
    assert_eq!(indicator(&app), "checkbox.svg");
    click_at(&mut app, &path(CHECKBOX));
    assert_eq!(indicator(&app), "on.svg");
}

// Accessibility.

/// Requests an accessibility action for the node of the checkbox.
fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, CHECKBOX).as_u64()),
        data,
    };
    let window = window_of(app, &path(CHECKBOX));
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn checkbox_is_one_accessibility_node() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(".#0"));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, checkbox, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(
        window.starts_with(".#0: Window label=\"test\"")
            && window.ends_with("children=[.#0.checkbox]"),
        "{window}"
    );
    // The text and the image have no nodes.
    assert!(
        checkbox.starts_with(".#0.checkbox: CheckBox label=\"Option\" bounds=")
            && checkbox.ends_with(" toggled=False actions=[Focus, Click]"),
        "{checkbox}"
    );
    assert_eq!(*focus, "focus=.#0.checkbox");
}

#[test]
fn accessibility_node_follows_value() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    click_at(&mut app, &path(CHECKBOX));
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(
        changes.contains(".#0.checkbox: CheckBox label=\"Option\"")
            && changes.contains(" toggled=True "),
        "{changes}"
    );
}

#[test]
fn accessibility_node_follows_value_changed_by_host() {
    let mut app = test_app(Host::with_mode(Mode::Specified)).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    change_host(&mut app, |host| host.value = true);
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(changes.contains(" toggled=True "), "{changes}");
}

#[test]
fn accessibility_node_follows_enabled_state() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    change_host(&mut app, |host| host.disabled = true);
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(
        changes.contains(".#0.checkbox: CheckBox label=\"Option\"")
            && changes.contains(" disabled "),
        "{changes}"
    );
}

#[test]
fn accessibility_click_toggles() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert!(is_checked(&app));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert!(!is_checked(&app));
    assert_eq!(host(&app).changed, [true, false]);
    // The checkbox is not held down in the process.
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn accessibility_click_requests_change_of_specified_value() {
    let host = Host {
        read_only: true,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(host).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert_eq!(self::host(&app).requested, [true]);
    assert!(!is_checked(&app));
}

#[traced_test]
#[test]
fn accessibility_action_that_is_not_a_click_is_rejected() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Expand, None);
    assert!(logs_contain("unsupported action of a checkbox: Expand"));
    let data = accesskit::ActionData::Value("text".into());
    accessibility_action(&mut app, accesskit::Action::Click, Some(data));
    assert!(logs_contain("unexpected data of Click"));
    assert!(!is_checked(&app));
}

#[test]
fn accessibility_click_does_not_toggle_disabled_checkbox() {
    let host = Host {
        disabled: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert!(!is_checked(&app));
}
