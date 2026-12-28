use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        key::KeyPath,
        style::{PseudoClasses, computed::ImageStyle},
        test_widgets::{
            KeyCode, UpdateForTests, accessibility_changes, accessibility_tree, built_children,
            click_at, key_input, mouse_button, move_mouse_to, test_app, window_of,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix},
        widget::{TypeMismatch, UpdateFlags, WidgetArc, WidgetBox},
        widget_ref::DynWidgetRef,
        widgets::{Block, Button, Window},
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::{self, ModifiersState, NamedKey},
    },
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".0";
/// Paths of the widgets built by `Host`. The radio buttons have the values 1, 2 and 3.
const BEFORE: &str = ".0.a_before";
const ONE: &str = ".0.b_one";
const TWO: &str = ".0.c_two";
const THREE: &str = ".0.d_three";
const GROUP: &str = ".0.e_group";
const AFTER: &str = ".0.f_after";
const BUTTONS: [&str; 3] = [ONE, TWO, THREE];

/// How `Host` provides `value` of its radio group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    /// The host binds `color` with `bind_some_value`.
    #[default]
    BoundSome,
    /// The host binds `value` with `bind_value`.
    Bound,
    /// The host specifies `color` and handles the requests to change it.
    Specified,
    /// The group keeps the value.
    Unspecified,
    /// Like `BoundSome`, but the group has no reference.
    NoRef,
}

/// Builds a window with a button, three radio buttons, their group and another button,
/// and records the events of the group and of the first radio button.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    mode: Mode,
    /// Whether the requests to change a specified value are ignored.
    read_only: bool,
    /// The value of the radio button that is disabled, if any.
    disabled: Option<u32>,
    /// Whether the radio buttons have no names.
    unnamed: bool,
    /// The value of the group, unless the mode is `Bound` or `Unspecified`.
    color: u32,
    /// The value of the group if the mode is `Bound`.
    value: Option<u32>,
    /// The values that `value_changed` of the group was emitted with.
    changed: Vec<Option<u32>>,
    /// The values that `value_change_requested` of the group was emitted with
    /// if the mode is `Specified`.
    requested: Vec<Option<u32>>,
    /// The values that `held_down_changed` of the first radio button was emitted with.
    held_down: Vec<bool>,
    /// The values that `is_checked_change_requested` of the first radio button
    /// was emitted with.
    check_requested: Vec<bool>,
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

    fn with_color(color: u32) -> Self {
        Self {
            color,
            ..Self::default()
        }
    }

    fn value_changed(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        self.changed.push(event.into_data());
        Ok(())
    }

    fn change_requested(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.requested.push(value);
        if !self.read_only {
            self.color = value.unwrap_or_default();
        }
        Ok(())
    }

    fn held_down_changed(&mut self, event: Event<'_, bool>) -> anyhow::Result<()> {
        self.held_down.push(event.into_data());
        Ok(())
    }

    fn check_requested(&mut self, event: Event<'_, bool>) -> anyhow::Result<()> {
        self.check_requested.push(event.into_data());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut group = RadioGroup::<u32>::new().on_value_changed(ctx, Self::value_changed);
        if self.mode != Mode::NoRef {
            group = group.with_ref(ctx.new_ref());
        }
        group = match self.mode {
            Mode::BoundSome | Mode::NoRef => group.bind_some_value(ctx, bind!(self.color)),
            Mode::Bound => group.bind_value(ctx, bind!(self.value)),
            Mode::Specified => group
                .with_value(self.color)
                .on_value_change_requested(ctx, Self::change_requested),
            Mode::Unspecified => group,
        };
        let button = |value: u32, name: &str| {
            let name = if self.unnamed { "" } else { name };
            RadioButton::new(&group, value, name).with_enabled(self.disabled != Some(value))
        };
        let one = button(1, "One")
            .on_held_down_changed(ctx, Self::held_down_changed)
            .on_checked_change_requested(ctx, Self::check_requested);
        let window = Window::new("test")
            .with_child("a_before", Button::new("Before").arc())?
            .with_child("b_one", one.arc())?
            .with_child("c_two", button(2, "Two").arc())?
            .with_child("d_three", button(3, "Three").arc())?
            .with_child("e_group", group.arc())?
            .with_child("f_after", Button::new("After").arc())?;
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

fn button<'a>(app: &'a App, at: &str) -> &'a RadioButton<u32> {
    app.ui().widget_at::<RadioButton<u32>>(&path(at)).unwrap()
}

/// Returns the values of the checked radio buttons.
fn checked(app: &App) -> Vec<u32> {
    let buttons = BUTTONS.iter().map(|at| button(app, at));
    let checked = buttons.filter(|button| button.is_checked());
    checked.map(|button| *button.value()).collect()
}

/// Returns the value of the persistent radio group.
fn group_value(app: &App) -> Option<u32> {
    let group = app.ui().widget_at::<RadioGroup<u32>>(&path(GROUP));
    group.unwrap().value().copied()
}

fn is_active(app: &App, at: &str) -> bool {
    let pseudoclasses = button(app, at).pseudoclasses();
    pseudoclasses.contains(PseudoClasses::ACTIVE)
}

/// Returns the file name of the image that the stylesheet has chosen for a radio button.
fn indicator(app: &App, at: &str) -> String {
    let at = format!("{at}.indicator");
    let style = app.ui().style_at::<ImageStyle>(&path(&at)).unwrap();
    style.content.as_ref().unwrap().path().to_owned()
}

/// Moves the mouse pointer to a position that is not over any widget.
fn move_out(app: &mut App) {
    let window = id(app, WINDOW);
    let pos = Point::new((-10).ppx(), (-10).ppx());
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn press(app: &mut App, at: &str) {
    mouse_button(app, &path(at), ElementState::Pressed, MouseButton::Left);
}

fn release(app: &mut App, at: &str) {
    mouse_button(app, &path(at), ElementState::Released, MouseButton::Left);
}

/// Sends a key event to a radio button. Returns whether it has consumed it.
fn key(app: &mut App, at: &str, key: KeyCode, state: ElementState) -> bool {
    app.keyboard_input(&path(at), key_input(key, state))
        .unwrap()
}

fn space(app: &mut App, at: &str, state: ElementState) {
    assert!(key(app, at, KeyCode::Space, state));
}

/// Makes the window active and gives a widget the keyboard focus,
/// as if the user has clicked it.
fn focus(app: &mut App, at: &str) {
    let (widget, window) = (id(app, at), id(app, WINDOW));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(widget, FocusReason::Mouse).unwrap();
}

/// Returns the path of the focused widget of the window.
fn focused(app: &App) -> String {
    let focused = app.ui().focused_widget(id(app, WINDOW)).unwrap();
    app.ui().path_of(focused).unwrap().to_string()
}

/// Sends a press of a key to the window, with or without Shift.
fn window_key(app: &mut App, key: NamedKey, modifiers: ModifiersState) {
    let input = KeyboardInput::named(key, ElementState::Pressed).with_modifiers(modifiers);
    let window = id(app, WINDOW);
    app.window_keyboard_input(window, input).unwrap();
}

fn tab(app: &mut App) {
    window_key(app, NamedKey::Tab, ModifiersState::empty());
}

fn shift_tab(app: &mut App) {
    window_key(app, NamedKey::Tab, ModifiersState::SHIFT);
}

fn arrow(app: &mut App, key: NamedKey) {
    window_key(app, key, ModifiersState::empty());
}

/// Returns the vertical position and the height of a widget in its parent.
fn extent_y(app: &App, at: &str) -> (i32, i32) {
    let geometry = app.ui().geometry(id(app, at)).unwrap().unwrap();
    let rect = geometry.rect();
    (rect.top().to_i32(), rect.size_y().to_i32())
}

// Properties.

fn group_with_value(value: u32) -> RadioGroup<u32> {
    RadioGroup::new()
        .with_ref(WidgetRef::new())
        .with_value(value)
}

#[test]
fn new_takes_state_from_group() {
    let group = group_with_value(2);
    let button = RadioButton::new(&group, 2, "Two");
    assert_eq!(button.group(), group.widget_ref().unwrap());
    assert_eq!(*button.value(), 2);
    assert_eq!(button.name(), "Two");
    assert!(button.is_checked());
    assert!(button.is_checked.is_specified());
    assert_eq!(button.pseudoclasses(), PseudoClasses::CHECKED);

    let button = RadioButton::new(&group, 1, "One");
    assert!(!button.is_checked());
    assert!(button.is_checked.is_specified());
    assert_eq!(button.pseudoclasses(), PseudoClasses::empty());
}

#[test]
fn new_puts_button_in_groups_of_its_radio_group() {
    let group = group_with_value(2);
    let button = RadioButton::new(&group, 2, "Two");
    let group_ref: DynWidgetRef = group.widget_ref().unwrap().into();
    assert_eq!(button.key_events.focus_group(), Some(group_ref.id()));
    assert_eq!(button.accessibility.radio_group(), Some(group_ref.id()));
}

#[test]
fn button_of_group_without_value_is_not_checked() {
    let group = RadioGroup::<u32>::new().with_ref(WidgetRef::new());
    assert!(!RadioButton::new(&group, 0, "Zero").is_checked());
}

#[test]
fn value_can_be_any_comparable_type() {
    let group = RadioGroup::<String>::new()
        .with_ref(WidgetRef::new())
        .with_value("b".to_owned());
    assert!(RadioButton::new(&group, "b".to_owned(), "B").is_checked());
    assert!(!RadioButton::new(&group, "a".to_owned(), "A").is_checked());
}

#[traced_test]
#[test]
fn button_of_group_without_reference_logs_warning() {
    let group = RadioGroup::<u32>::new().with_value(1);
    let button = RadioButton::new(&group, 1, "One");
    assert!(logs_contain("radio group has no reference"));
    // The state is still taken from the group.
    assert!(button.is_checked());
    assert_eq!(button.group(), WidgetRef::dangling());
    assert_eq!(button.key_events.focus_group(), None);
    assert_eq!(button.accessibility.radio_group(), None);
}

#[test]
fn update_takes_new_state_and_changes_style() {
    let (old_group, new_group) = (group_with_value(1), group_with_value(2));
    let mut button = RadioButton::new(&old_group, 2, "Two");
    let new = RadioButton::new(&new_group, 2, "Two");
    let flags = button.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified | UpdateFlags::style_modified));
    assert!(button.is_checked());
    assert_eq!(button.group(), new_group.widget_ref().unwrap());
    let flags = button.update_for_tests(&new).unwrap();
    assert!(!flags.intersects(UpdateFlags::data_modified | UpdateFlags::style_modified));
}

#[test]
fn update_overwrites_value_and_name() {
    let group = group_with_value(1);
    let mut button = RadioButton::new(&group, 2, "old");
    let flags = button
        .update_for_tests(&RadioButton::new(&group, 3, "new"))
        .unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!((*button.value(), button.name()), (3, "new"));
}

#[test]
fn update_rejects_other_type() {
    let group = group_with_value(1);
    let mut button = RadioButton::new(&group, 1, "One");
    assert_eq!(
        button.update_for_tests(&Button::new("One")),
        Err(TypeMismatch)
    );
    let other = RadioGroup::<i8>::new().with_ref(WidgetRef::new());
    assert_eq!(
        button.update_for_tests(&RadioButton::new(&other, 1, "One")),
        Err(TypeMismatch)
    );
    assert_eq!(button.name(), "One");
}

#[test]
fn clone_box() {
    let group = group_with_value(1);
    let copy = RadioButton::new(&group, 1, "One").clone_box();
    let copy = copy.downcast_ref::<RadioButton<u32>>().unwrap();
    assert_eq!(copy.name(), "One");
    assert!(copy.is_checked());
}

// Built widgets.

#[test]
fn builds_indicator_before_text() {
    let group = group_with_value(1);
    let children = built_children(&RadioButton::new(&group, 1, "One"));
    let keys: Vec<String> = children.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["indicator", "text"]);
    let children = built_children(&RadioButton::new(&group, 1, ""));
    let keys: Vec<String> = children.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["indicator"]);
}

#[test]
fn tag_does_not_include_value_type() {
    let group = group_with_value(1);
    assert_eq!(RadioButton::new(&group, 1, "One").tag(), "RadioButton");
    assert_eq!(group.tag(), "RadioGroup");
}

#[test]
fn radio_button_has_size_of_indicator_without_name() {
    let initial = Host {
        unnamed: true,
        ..Host::default()
    };
    let app = test_app(initial).unwrap();
    let size = app.ui().geometry(id(&app, ONE)).unwrap().unwrap().size;
    assert_eq!((size.x().to_i32(), size.y().to_i32()), (14, 14));
    assert!(app.ui().find(&path(".0.b_one.text")).is_none());
}

// Checking with the mouse.

#[test]
fn click_checks_button_and_updates_bound_place() {
    let mut app = test_app(Host::default()).unwrap();
    assert!(checked(&app).is_empty());
    move_mouse_to(&mut app, &path(TWO));
    press(&mut app, TWO);
    assert!(checked(&app).is_empty());
    release(&mut app, TWO);
    assert_eq!(checked(&app), [2]);
    assert_eq!(host(&app).color, 2);
    assert_eq!(group_value(&app), Some(2));
    assert_eq!(host(&app).changed, [Some(2)]);

    click_at(&mut app, &path(THREE));
    assert_eq!(checked(&app), [3]);
    assert_eq!(host(&app).changed, [Some(2), Some(3)]);
}

#[test]
fn click_on_any_part_checks() {
    let mut app = test_app(Host::default()).unwrap();
    click_at(&mut app, &path(".0.c_two.indicator"));
    assert_eq!(checked(&app), [2]);
    click_at(&mut app, &path(".0.d_three.text"));
    assert_eq!(checked(&app), [3]);
}

#[test]
fn click_on_checked_button_does_nothing() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    click_at(&mut app, &path(ONE));
    assert_eq!(checked(&app), [1]);
    assert!(host(&app).changed.is_empty());
    assert!(host(&app).check_requested.is_empty());
    // The button is still held down while it's pressed.
    assert_eq!(host(&app).held_down, [true, false]);
}

#[test]
fn button_requests_to_be_checked() {
    let mut app = test_app(Host::with_color(2)).unwrap();
    click_at(&mut app, &path(ONE));
    assert_eq!(host(&app).check_requested, [true]);
    assert_eq!(checked(&app), [1]);
}

#[test]
fn release_outside_does_not_check() {
    let mut app = test_app(Host::default()).unwrap();
    move_mouse_to(&mut app, &path(ONE));
    press(&mut app, ONE);
    assert!(is_active(&app, ONE));
    move_out(&mut app);
    assert!(!is_active(&app, ONE));
    release(&mut app, ONE);
    assert!(checked(&app).is_empty());
    assert_eq!(host(&app).held_down, [true, false]);
}

#[test]
fn returning_and_releasing_checks() {
    let mut app = test_app(Host::default()).unwrap();
    move_mouse_to(&mut app, &path(ONE));
    press(&mut app, ONE);
    move_out(&mut app);
    move_mouse_to(&mut app, &path(ONE));
    assert!(is_active(&app, ONE));
    release(&mut app, ONE);
    assert_eq!(checked(&app), [1]);
    assert_eq!(host(&app).held_down, [true, false, true, false]);
}

#[test]
fn other_mouse_buttons_do_not_check() {
    let mut app = test_app(Host::default()).unwrap();
    move_mouse_to(&mut app, &path(ONE));
    for button in [MouseButton::Right, MouseButton::Middle] {
        mouse_button(&mut app, &path(ONE), ElementState::Pressed, button);
        assert!(!is_active(&app, ONE));
        mouse_button(&mut app, &path(ONE), ElementState::Released, button);
    }
    assert!(checked(&app).is_empty());
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn disabled_button_ignores_mouse() {
    let initial = Host {
        disabled: Some(2),
        ..Host::default()
    };
    let mut app = test_app(initial).unwrap();
    click_at(&mut app, &path(TWO));
    assert!(checked(&app).is_empty());
    click_at(&mut app, &path(THREE));
    assert_eq!(checked(&app), [3]);
}

#[test]
fn checking_keeps_widgets() {
    let mut app = test_app(Host::default()).unwrap();
    let ids: Vec<WidgetId> = BUTTONS.iter().map(|at| id(&app, at)).collect();
    click_at(&mut app, &path(TWO));
    click_at(&mut app, &path(ONE));
    let new_ids: Vec<WidgetId> = BUTTONS.iter().map(|at| id(&app, at)).collect();
    assert_eq!(ids, new_ids);
}

// Checking with the keyboard.

#[test]
fn space_key_release_checks() {
    let mut app = test_app(Host::default()).unwrap();
    space(&mut app, ONE, ElementState::Pressed);
    assert!(checked(&app).is_empty());
    assert!(is_active(&app, ONE));
    // The events repeated by the OS while the key is held down are ignored.
    let repeat = key_input(KeyCode::Space, ElementState::Pressed).with_repeat(true);
    assert!(app.keyboard_input(&path(ONE), repeat).unwrap());
    space(&mut app, ONE, ElementState::Released);
    assert_eq!(checked(&app), [1]);
    assert_eq!(host(&app).held_down, [true, false]);

    // It stays checked.
    for state in [ElementState::Pressed, ElementState::Released] {
        space(&mut app, ONE, state);
    }
    assert_eq!(checked(&app), [1]);
    assert_eq!(host(&app).changed, [Some(1)]);
}

#[test]
fn space_key_is_recognized_by_physical_key() {
    let mut app = test_app(Host::default()).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        let input =
            key_input(KeyCode::Char('x'), state).with_physical_key(keyboard::KeyCode::Space);
        assert!(app.keyboard_input(&path(TWO), input).unwrap());
    }
    assert_eq!(checked(&app), [2]);
}

#[test]
fn enter_and_arrow_keys_are_not_consumed() {
    let mut app = test_app(Host::default()).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        assert!(!key(&mut app, ONE, KeyCode::Enter, state));
        for named in [NamedKey::ArrowDown, NamedKey::ArrowUp, NamedKey::Tab] {
            let input = KeyboardInput::named(named, state);
            assert!(!app.keyboard_input(&path(ONE), input).unwrap());
        }
    }
    assert!(checked(&app).is_empty());
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn losing_focus_releases_button_held_with_space_key() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app, ONE);
    space(&mut app, ONE, ElementState::Pressed);
    let before = id(&app, BEFORE);
    app.set_focus(before, FocusReason::Mouse).unwrap();
    assert!(!is_active(&app, ONE));
    space(&mut app, ONE, ElementState::Released);
    assert!(checked(&app).is_empty());
    assert_eq!(host(&app).held_down, [true, false]);
}

// The focus group.

#[test]
fn tab_only_stops_at_checked_button() {
    let mut app = test_app(Host::with_color(2)).unwrap();
    focus(&mut app, BEFORE);
    tab(&mut app);
    assert_eq!(focused(&app), TWO);
    assert_eq!(checked(&app), [2]);
    tab(&mut app);
    assert_eq!(focused(&app), AFTER);
    shift_tab(&mut app);
    assert_eq!(focused(&app), TWO);
    shift_tab(&mut app);
    assert_eq!(focused(&app), BEFORE);
    assert!(host(&app).changed.is_empty());
}

#[test]
fn tab_into_group_without_checked_button_only_moves_focus() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app, BEFORE);
    tab(&mut app);
    assert_eq!(focused(&app), ONE);
    assert!(checked(&app).is_empty());
    // Every button is a stop while none is checked.
    tab(&mut app);
    assert_eq!(focused(&app), TWO);
    tab(&mut app);
    assert_eq!(focused(&app), THREE);
    tab(&mut app);
    assert_eq!(focused(&app), AFTER);
    assert!(checked(&app).is_empty());
    // The value of the bound place, which is not the value of any button.
    assert_eq!(group_value(&app), Some(0));
    assert!(host(&app).changed.is_empty());
}

#[test]
fn arrow_key_checks_button_in_group_without_checked_button() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app, BEFORE);
    tab(&mut app);
    assert!(checked(&app).is_empty());
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!(focused(&app), TWO);
    assert_eq!(checked(&app), [2]);
    // Now it's the only stop of the group.
    tab(&mut app);
    assert_eq!(focused(&app), AFTER);
    shift_tab(&mut app);
    assert_eq!(focused(&app), TWO);
}

#[test]
fn shift_tab_into_group_without_checked_button_only_moves_focus() {
    let mut app = test_app(Host::default()).unwrap();
    focus(&mut app, AFTER);
    shift_tab(&mut app);
    assert_eq!(focused(&app), THREE);
    assert!(checked(&app).is_empty());
    shift_tab(&mut app);
    assert_eq!(focused(&app), TWO);
    assert!(checked(&app).is_empty());
}

#[test]
fn tab_skips_disabled_checked_button() {
    // The checked button cannot receive the focus, so every other button is a stop.
    let initial = Host {
        disabled: Some(2),
        read_only: true,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(Host {
        color: 2,
        ..initial
    })
    .unwrap();
    focus(&mut app, BEFORE);
    tab(&mut app);
    assert_eq!(focused(&app), ONE);
    tab(&mut app);
    assert_eq!(focused(&app), THREE);
    tab(&mut app);
    assert_eq!(focused(&app), AFTER);
    assert_eq!(checked(&app), [2]);
}

#[test]
fn arrow_keys_move_focus_and_check() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    focus(&mut app, ONE);
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!((focused(&app).as_str(), checked(&app)), (TWO, vec![2]));
    arrow(&mut app, NamedKey::ArrowRight);
    assert_eq!((focused(&app).as_str(), checked(&app)), (THREE, vec![3]));
    // The focus goes from the last button to the first one and back.
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!((focused(&app).as_str(), checked(&app)), (ONE, vec![1]));
    arrow(&mut app, NamedKey::ArrowUp);
    assert_eq!((focused(&app).as_str(), checked(&app)), (THREE, vec![3]));
    arrow(&mut app, NamedKey::ArrowLeft);
    assert_eq!((focused(&app).as_str(), checked(&app)), (TWO, vec![2]));
    assert_eq!(host(&app).color, 2);
    assert_eq!(
        host(&app).changed,
        [Some(2), Some(3), Some(1), Some(3), Some(2)]
    );
    // The buttons are not held down in the process.
    assert!(host(&app).held_down.is_empty());
}

#[test]
fn arrow_keys_skip_disabled_button() {
    let initial = Host {
        disabled: Some(2),
        ..Host::with_color(1)
    };
    let mut app = test_app(initial).unwrap();
    focus(&mut app, ONE);
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!((focused(&app).as_str(), checked(&app)), (THREE, vec![3]));
    arrow(&mut app, NamedKey::ArrowUp);
    assert_eq!((focused(&app).as_str(), checked(&app)), (ONE, vec![1]));
}

#[test]
fn arrow_keys_with_modifiers_do_nothing() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    focus(&mut app, ONE);
    for modifiers in [ModifiersState::SHIFT, ModifiersState::CONTROL] {
        window_key(&mut app, NamedKey::ArrowDown, modifiers);
    }
    assert_eq!((focused(&app).as_str(), checked(&app)), (ONE, vec![1]));
}

#[test]
fn arrow_keys_do_nothing_outside_of_group() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    focus(&mut app, BEFORE);
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!(focused(&app), BEFORE);
    focus(&mut app, AFTER);
    arrow(&mut app, NamedKey::ArrowUp);
    assert_eq!(focused(&app), AFTER);
    assert_eq!(checked(&app), [1]);
}

#[test]
fn focus_from_mouse_does_not_check() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    focus(&mut app, TWO);
    assert_eq!(focused(&app), TWO);
    assert_eq!(checked(&app), [1]);
    let three = id(&app, THREE);
    app.set_focus(three, FocusReason::Accessibility).unwrap();
    assert_eq!(checked(&app), [1]);
}

#[test]
fn arrow_key_moves_focus_when_host_ignores_request() {
    let initial = Host {
        read_only: true,
        color: 1,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(initial).unwrap();
    focus(&mut app, ONE);
    arrow(&mut app, NamedKey::ArrowDown);
    assert_eq!((focused(&app).as_str(), checked(&app)), (TWO, vec![1]));
    assert_eq!(host(&app).requested, [Some(2)]);
    // The focused button is not a stop of the Tab key, but the focus leaves it as usual.
    tab(&mut app);
    assert_eq!(focused(&app), AFTER);
    shift_tab(&mut app);
    assert_eq!(focused(&app), ONE);
}

// Value of the group.

#[test]
fn bound_option_follows_buttons_and_host() {
    let mut app = test_app(Host::with_mode(Mode::Bound)).unwrap();
    assert!(checked(&app).is_empty());
    click_at(&mut app, &path(TWO));
    assert_eq!(host(&app).value, Some(2));
    assert_eq!(checked(&app), [2]);
    change_host(&mut app, |host| host.value = Some(3));
    assert_eq!(checked(&app), [3]);
    change_host(&mut app, |host| host.value = None);
    assert!(checked(&app).is_empty());
    // A value that no button has.
    change_host(&mut app, |host| host.value = Some(7));
    assert!(checked(&app).is_empty());
    assert_eq!(host(&app).changed, [Some(2), Some(3), None, Some(7)]);
}

#[test]
fn bound_place_follows_buttons_and_host() {
    let mut app = test_app(Host::with_color(3)).unwrap();
    assert_eq!(checked(&app), [3]);
    click_at(&mut app, &path(ONE));
    assert_eq!(host(&app).color, 1);
    change_host(&mut app, |host| host.color = 2);
    assert_eq!(checked(&app), [2]);
    assert_eq!(group_value(&app), Some(2));
}

#[test]
fn specified_value_changes_when_host_accepts_request() {
    let initial = Host {
        color: 1,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(initial).unwrap();
    click_at(&mut app, &path(TWO));
    assert_eq!(host(&app).requested, [Some(2)]);
    assert_eq!(checked(&app), [2]);
    assert_eq!(host(&app).changed, [Some(2)]);
}

#[test]
fn specified_value_does_not_change_when_host_ignores_request() {
    let initial = Host {
        read_only: true,
        color: 1,
        ..Host::with_mode(Mode::Specified)
    };
    let mut app = test_app(initial).unwrap();
    click_at(&mut app, &path(TWO));
    assert_eq!(checked(&app), [1]);
    assert_eq!(group_value(&app), Some(1));
    assert!(host(&app).changed.is_empty());
    assert_eq!(host(&app).requested, [Some(2)]);
    // The host was built again without accepting the request, so it can be repeated.
    click_at(&mut app, &path(TWO));
    assert_eq!(host(&app).requested, [Some(2), Some(2)]);
    assert_eq!(checked(&app), [1]);
}

#[test]
fn buttons_do_not_follow_unspecified_value() {
    let mut app = test_app(Host::with_mode(Mode::Unspecified)).unwrap();
    click_at(&mut app, &path(TWO));
    // The group keeps the value, but the buttons are only checked when they are built.
    assert_eq!(group_value(&app), Some(2));
    assert_eq!(host(&app).changed, [Some(2)]);
    assert!(checked(&app).is_empty());
    click_at(&mut app, &path(THREE));
    assert_eq!(group_value(&app), Some(3));
    assert_eq!(host(&app).changed, [Some(2), Some(3)]);
}

#[traced_test]
#[test]
fn buttons_of_group_without_reference_do_nothing() {
    let mut app = test_app(Host::with_mode(Mode::NoRef)).unwrap();
    assert!(logs_contain("radio group has no reference"));
    click_at(&mut app, &path(TWO));
    assert!(checked(&app).is_empty());
    assert_eq!(host(&app).color, 0);
    assert!(host(&app).held_down.is_empty());
    click_at(&mut app, &path(ONE));
    assert_eq!(host(&app).held_down, [true, false]);
    assert_eq!(host(&app).check_requested, [true]);
}

// Layout.

#[test]
fn group_takes_no_space() {
    let app = test_app(Host::default()).unwrap();
    let group = app.ui().geometry(id(&app, GROUP)).unwrap();
    assert!(group.is_none_or(|geometry| geometry.rect().is_empty()));
    // The gap before the widget after the group is the same as between the other widgets.
    let (two, three, after) = (
        extent_y(&app, TWO),
        extent_y(&app, THREE),
        extent_y(&app, AFTER),
    );
    let gap = three.0 - (two.0 + two.1);
    assert!(gap > 0);
    assert_eq!(after.0 - (three.0 + three.1), gap);
}

// Style.

#[test]
fn theme_chooses_indicator_by_state() {
    let mut app = test_app(Host::default()).unwrap();
    assert_eq!(indicator(&app, ONE), "radio_button.svg");
    move_mouse_to(&mut app, &path(ONE));
    // The pointer over the radio button doesn't change it.
    assert_eq!(indicator(&app, ONE), "radio_button.svg");
    press(&mut app, ONE);
    // The window is not active, so the focus is not shown.
    assert_eq!(indicator(&app, ONE), "radio_button_active.svg");
    move_out(&mut app);
    assert_eq!(indicator(&app, ONE), "radio_button.svg");
    move_mouse_to(&mut app, &path(ONE));
    release(&mut app, ONE);
    assert_eq!(indicator(&app, ONE), "radio_button_checked.svg");
    press(&mut app, ONE);
    assert_eq!(indicator(&app, ONE), "radio_button_checked_active.svg");
    release(&mut app, ONE);
    assert_eq!(indicator(&app, ONE), "radio_button_checked.svg");
    assert_eq!(indicator(&app, TWO), "radio_button.svg");
}

#[test]
fn theme_shows_focus_in_active_window() {
    let mut app = test_app(Host::with_color(1)).unwrap();
    focus(&mut app, TWO);
    assert_eq!(indicator(&app, ONE), "radio_button_checked.svg");
    assert_eq!(indicator(&app, TWO), "radio_button_focus.svg");
    space(&mut app, TWO, ElementState::Pressed);
    assert_eq!(indicator(&app, TWO), "radio_button_focus_active.svg");
    space(&mut app, TWO, ElementState::Released);
    assert_eq!(indicator(&app, TWO), "radio_button_checked_focus.svg");
    space(&mut app, TWO, ElementState::Pressed);
    assert_eq!(
        indicator(&app, TWO),
        "radio_button_checked_focus_active.svg"
    );
    space(&mut app, TWO, ElementState::Released);
    assert_eq!(indicator(&app, ONE), "radio_button.svg");

    let window = id(&app, WINDOW);
    app.window_focus_changed(window, false).unwrap();
    assert_eq!(indicator(&app, TWO), "radio_button_checked.svg");
}

#[test]
fn theme_shows_disabled_button() {
    let initial = Host {
        disabled: Some(2),
        ..Host::default()
    };
    let mut app = test_app(initial).unwrap();
    assert_eq!(indicator(&app, TWO), "radio_button_disabled.svg");
    change_host(&mut app, |host| host.color = 2);
    assert_eq!(indicator(&app, TWO), "radio_button_checked_disabled.svg");
    change_host(&mut app, |host| host.disabled = None);
    assert_eq!(indicator(&app, TWO), "radio_button_checked.svg");
}

// Accessibility.

/// Requests an accessibility action for a node of the window.
fn accessibility_action(
    app: &mut App,
    node: accesskit::NodeId,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: node,
        data,
    };
    let window = window_of(app, &path(ONE));
    app.accessibility_action(window, request).unwrap();
}

fn node_of(app: &App, at: &str) -> accesskit::NodeId {
    accesskit::NodeId(id(app, at).as_u64())
}

/// Returns the line of the accessibility tree that starts with `prefix`.
fn line<'a>(tree: &'a str, prefix: &str) -> &'a str {
    let line = tree.lines().find(|line| line.starts_with(prefix));
    line.unwrap_or_else(|| panic!("no `{prefix}` in:\n{tree}"))
}

#[test]
fn radio_buttons_report_their_group() {
    let mut app = test_app(Host::with_color(2)).unwrap();
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let group = "radio_group=[.0.b_one, .0.c_two, .0.d_three]";
    // The text and the image have no nodes.
    let one = line(&tree, ".0.b_one:");
    assert!(
        one.starts_with(".0.b_one: RadioButton label=\"One\" bounds=")
            && one.ends_with(&format!(
                " toggled=False {group} position=1/3 actions=[Focus, Click]"
            )),
        "{one}"
    );
    let two = line(&tree, ".0.c_two:");
    assert!(
        two.ends_with(&format!(
            " toggled=True {group} position=2/3 actions=[Focus, Click]"
        )),
        "{two}"
    );
    let three = line(&tree, ".0.d_three:");
    assert!(three.contains(" position=3/3 "), "{three}");
    assert!(!tree.contains(".0.e_group"), "{tree}");
    assert!(!tree.contains(".indicator"), "{tree}");
}

#[test]
fn group_node_is_inserted_into_the_node_that_contains_the_buttons() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    assert_eq!(lines[0], "tree root=.0");
    // Only the buttons are inside the node of the group.
    assert_eq!(
        lines[1],
        ".0: Window label=\"test\" children=[.0.a_before, group+1, .0.f_after]"
    );
    // The node of the group follows the node that contains it.
    assert_eq!(
        lines[2],
        "group+1: RadioGroup children=[.0.b_one, .0.c_two, .0.d_three]"
    );
    assert_eq!(lines.len(), 9, "{tree}");
}

#[test]
fn group_node_keeps_its_id() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(WINDOW));
    click_at(&mut app, &path(TWO));
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" toggled=True "), "{changes}");
    // Neither the node of the group nor the node of the window has changed.
    assert!(!changes.contains("RadioGroup"), "{changes}");
    assert!(!changes.contains("Window"), "{changes}");

    // Buttons of a group without a reference are not in a group.
    change_host(&mut app, |host| host.mode = Mode::NoRef);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(!changes.contains("RadioGroup"), "{changes}");
    assert!(!changes.contains("radio_group="), "{changes}");
    assert_eq!(
        line(&changes, ".0:"),
        ".0: Window label=\"test\" \
         children=[.0.a_before, .0.b_one, .0.c_two, .0.d_three, .0.f_after]"
    );
    // The group has another node when it gets a node again.
    change_host(&mut app, |host| host.mode = Mode::BoundSome);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains("children=[.0.a_before, group+2, .0.f_after]"),
        "{changes}"
    );
    assert!(changes.contains("group+2: RadioGroup"), "{changes}");
}

#[test]
fn accessibility_node_follows_enabled_state() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(WINDOW));
    change_host(&mut app, |host| host.disabled = Some(2));
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    let two = line(&changes, ".0.c_two:");
    // A disabled button is still a part of the group.
    assert!(
        two.contains(" disabled ") && two.contains(" position=2/3"),
        "{two}"
    );
}

#[test]
fn accessibility_click_checks() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(WINDOW));
    let two = node_of(&app, TWO);
    accessibility_action(&mut app, two, accesskit::Action::Click, None);
    assert_eq!(checked(&app), [2]);
    accessibility_action(&mut app, two, accesskit::Action::Click, None);
    assert_eq!(checked(&app), [2]);
    let one = node_of(&app, ONE);
    accessibility_action(&mut app, one, accesskit::Action::Click, None);
    assert_eq!(checked(&app), [1]);
    assert_eq!(host(&app).changed, [Some(2), Some(1)]);
    // The radio button is not held down in the process.
    assert!(host(&app).held_down.is_empty());
}

#[traced_test]
#[test]
fn accessibility_action_that_is_not_a_click_is_rejected() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(WINDOW));
    let one = node_of(&app, ONE);
    accessibility_action(&mut app, one, accesskit::Action::Expand, None);
    assert!(logs_contain("unsupported action of a radio button: Expand"));
    let data = accesskit::ActionData::Value("text".into());
    accessibility_action(&mut app, one, accesskit::Action::Click, Some(data));
    assert!(logs_contain("unexpected data of Click"));
    assert!(checked(&app).is_empty());
}

#[traced_test]
#[test]
fn accessibility_action_for_group_node_is_ignored() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    assert!(tree.contains("group+1: RadioGroup"), "{tree}");
    let group = accesskit::NodeId((1 << 62) | 1);
    for action in [accesskit::Action::Click, accesskit::Action::Focus] {
        accessibility_action(&mut app, group, action, None);
    }
    assert!(logs_contain("accessibility action for an unknown node"));
    assert!(checked(&app).is_empty());
}

/// A widget with an accessibility node that builds `content`.
#[derive(Debug, Clone)]
struct Panel {
    content: WidgetArc,
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Panel {
    fn new(content: WidgetArc) -> Self {
        Self {
            content,
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
        }
    }
}

impl Build for Panel {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.content.clone().into())
    }
}

impl Widget for Panel {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let new = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.content = new.content.clone();
        let flags = self.accessibility.update(&new.accessibility);
        Ok(flags | self.common.update(&new.common) | UpdateFlags::data_modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_accessibility(&self) -> Option<&dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn as_widget_with_accessibility_mut(&mut self) -> Option<&mut dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<Accessibility> for Panel {
    fn as_ref(&self) -> &Accessibility {
        &self.accessibility
    }
}

impl AsMut<Accessibility> for Panel {
    fn as_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }
}

impl WidgetWithAccessibility for Panel {
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(Some(accesskit::Node::new(accesskit::Role::Group).into()))
    }

    fn action_request(&mut self, _event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        Ok(())
    }
}

/// How `Groups` arranges the radio buttons of its two groups, `a` and `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Arrangement {
    /// Each group is in its own panel.
    #[default]
    Separate,
    /// All buttons are in one panel, one group after another.
    Together,
    /// All buttons are in one panel, and a button of `b` is between the buttons of `a`.
    Interleaved,
    /// A button of `a` is outside of the panels; another one and the only button
    /// of `b` are in their own panels.
    Scattered,
    /// Two buttons of `a` are in a panel; the third one is in another panel
    /// with a button of `b`.
    Blocked,
}

/// Builds a window with the radio buttons of two groups in panels.
#[derive(Debug, Clone, Default, Widget)]
struct Groups {
    arrangement: Arrangement,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Groups {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let a = RadioGroup::<u32>::new().with_ref(ctx.new_ref());
        let b = RadioGroup::<u32>::new().with_ref(ctx.new_ref());
        let a1 = RadioButton::new(&a, 1, "A1").arc();
        let a2 = RadioButton::new(&a, 2, "A2").arc();
        let b1 = RadioButton::new(&b, 1, "B1").arc();
        let b2 = RadioButton::new(&b, 2, "B2").arc();
        let a3 = RadioButton::new(&a, 3, "A3").arc();
        let panel = |block: Block| Panel::new(block.arc()).arc();
        let mut window = Window::new("test")
            .with_child("x", a.arc())?
            .with_child("y", b.arc())?;
        match self.arrangement {
            Arrangement::Separate => {
                let first = Block::new().with_child("a1", a1)?.with_child("a2", a2)?;
                let second = Block::new().with_child("b1", b1)?.with_child("b2", b2)?;
                window = window
                    .with_child("p", panel(first))?
                    .with_child("q", panel(second))?;
            }
            Arrangement::Together => {
                let block = Block::new()
                    .with_child("a1", a1)?
                    .with_child("a2", a2)?
                    .with_child("b1", b1)?
                    .with_child("b2", b2)?;
                window = window.with_child("p", panel(block))?;
            }
            Arrangement::Interleaved => {
                let block = Block::new()
                    .with_child("c1", a1)?
                    .with_child("c2", b1)?
                    .with_child("c3", a2)?
                    .with_child("c4", b2)?;
                window = window.with_child("p", panel(block))?;
            }
            Arrangement::Scattered => {
                window = window
                    .with_child("a1", a1)?
                    .with_child("p", panel(Block::new().with_child("a2", a2)?))?
                    .with_child("q", panel(Block::new().with_child("b1", b1)?))?;
            }
            Arrangement::Blocked => {
                let first = Block::new().with_child("a1", a1)?.with_child("a2", a2)?;
                let second = Block::new().with_child("a3", a3)?.with_child("b1", b1)?;
                window = window
                    .with_child("p", panel(first))?
                    .with_child("q", panel(second))?;
            }
        }
        Ok(window.arc().into())
    }
}

fn groups_tree(arrangement: Arrangement) -> String {
    let mut app = test_app(Groups {
        arrangement,
        ..Groups::default()
    })
    .unwrap();
    accessibility_tree(&mut app, &path(WINDOW))
}

#[test]
fn each_group_has_a_node_in_its_own_container() {
    let tree = groups_tree(Arrangement::Separate);
    assert_eq!(
        line(&tree, ".0:"),
        ".0: Window label=\"test\" children=[.0.p, .0.q]"
    );
    let p = line(&tree, ".0.p:");
    assert!(
        p.starts_with(".0.p: Group ") && p.ends_with(" children=[group+1]"),
        "{p}"
    );
    let q = line(&tree, ".0.q:");
    assert!(q.ends_with(" children=[group+2]"), "{q}");
    assert_eq!(
        line(&tree, "group+1:"),
        "group+1: RadioGroup children=[.0.p.0.a1, .0.p.0.a2]"
    );
    assert_eq!(
        line(&tree, "group+2:"),
        "group+2: RadioGroup children=[.0.q.0.b1, .0.q.0.b2]"
    );
    let b2 = line(&tree, ".0.q.0.b2:");
    assert!(
        b2.contains(" radio_group=[.0.q.0.b1, .0.q.0.b2] position=2/2 "),
        "{b2}"
    );
}

#[test]
fn groups_in_one_container_have_nodes_around_their_buttons() {
    let tree = groups_tree(Arrangement::Together);
    let p = line(&tree, ".0.p:");
    assert!(p.ends_with(" children=[group+1, group+2]"), "{p}");
    assert_eq!(
        line(&tree, "group+1:"),
        "group+1: RadioGroup children=[.0.p.0.a1, .0.p.0.a2]"
    );
    assert_eq!(
        line(&tree, "group+2:"),
        "group+2: RadioGroup children=[.0.p.0.b1, .0.p.0.b2]"
    );
}

#[test]
fn group_has_no_node_if_another_radio_button_is_between_its_buttons() {
    let tree = groups_tree(Arrangement::Interleaved);
    let p = line(&tree, ".0.p:");
    // The buttons of each group have a button of the other group between them.
    assert!(!tree.contains("RadioGroup"), "{tree}");
    assert!(
        p.ends_with(" children=[.0.p.0.c1, .0.p.0.c2, .0.p.0.c3, .0.p.0.c4]"),
        "{p}"
    );
    // The buttons still know their groups.
    let a2 = line(&tree, ".0.p.0.c3:");
    assert!(
        a2.contains(" radio_group=[.0.p.0.c1, .0.p.0.c3] position=2/2 "),
        "{a2}"
    );
    let b1 = line(&tree, ".0.p.0.c2:");
    assert!(
        b1.contains(" radio_group=[.0.p.0.c2, .0.p.0.c4] position=1/2 "),
        "{b1}"
    );
}

#[test]
fn group_has_no_node_if_a_node_with_another_radio_button_is_in_the_way() {
    let tree = groups_tree(Arrangement::Blocked);
    // A node around the buttons of `a` would be around both panels,
    // and the second one has a button of `b`.
    assert_eq!(
        line(&tree, ".0:"),
        ".0: Window label=\"test\" children=[.0.p, .0.q]"
    );
    let p = line(&tree, ".0.p:");
    assert!(p.ends_with(" children=[.0.p.0.a1, .0.p.0.a2]"), "{p}");
    let a3 = line(&tree, ".0.q.0.a3:");
    assert!(
        a3.contains(" radio_group=[.0.p.0.a1, .0.p.0.a2, .0.q.0.a3] position=3/3 "),
        "{a3}"
    );
    // The group `b` has a node around its only button.
    let q = line(&tree, ".0.q:");
    assert!(q.ends_with(" children=[.0.q.0.a3, group+1]"), "{q}");
    assert_eq!(
        line(&tree, "group+1:"),
        "group+1: RadioGroup children=[.0.q.0.b1]"
    );
    assert_eq!(tree.matches("RadioGroup").count(), 1, "{tree}");
}

#[test]
fn group_node_is_in_the_closest_container_of_all_buttons() {
    let tree = groups_tree(Arrangement::Scattered);
    // The node of `a` is around its button and the panel with its other button.
    assert_eq!(
        line(&tree, ".0:"),
        ".0: Window label=\"test\" children=[group+1, .0.q]"
    );
    assert_eq!(
        line(&tree, "group+1:"),
        "group+1: RadioGroup children=[.0.a1, .0.p]"
    );
    let p = line(&tree, ".0.p:");
    assert!(p.ends_with(" children=[.0.p.0.a2]"), "{p}");
    let a2 = line(&tree, ".0.p.0.a2:");
    assert!(
        a2.contains(" radio_group=[.0.a1, .0.p.0.a2] position=2/2 "),
        "{a2}"
    );
    // A group of one button has a node too.
    let q = line(&tree, ".0.q:");
    assert!(q.ends_with(" children=[group+2]"), "{q}");
    assert_eq!(
        line(&tree, "group+2:"),
        "group+2: RadioGroup children=[.0.q.0.b1]"
    );
    let b1 = line(&tree, ".0.q.0.b1:");
    assert!(
        b1.contains(" radio_group=[.0.q.0.b1] position=1/1 "),
        "{b1}"
    );
}
