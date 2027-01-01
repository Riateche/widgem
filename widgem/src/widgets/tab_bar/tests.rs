use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        input::FocusReason,
        style::PseudoClasses,
        test_widgets::{
            accessibility_changes, accessibility_tree, built_children, click_at, mouse_button,
            move_mouse_to, test_app_with_font,
        },
        tree::WidgetId,
        widgets::{Button, Window},
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::ModifiersState,
    },
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the tab bar built by `Host`.
const BAR: &str = ".#0.bar";
/// Path of the button that `Host` builds after the tab bar.
const BUTTON: &str = ".#0.button";

const RED: u32 = 0xFF0000;
const GREEN: u32 = 0x00FF00;
const BLUE: u32 = 0x0000FF;
/// A value that no tab has.
const OTHER: u32 = 7;

/// How `Host` provides `current_tab` of its tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    /// The tab bar keeps the value.
    #[default]
    Unspecified,
    /// The host specifies `value` and handles the requests to change it.
    Specified,
    /// The host binds `value`.
    Bound,
}

/// Builds a window with a tab bar followed by a button, and records the events
/// of the tab bar:
///
/// ```text
/// 0  Red
/// 1  Green
/// 2  Blue
/// ```
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct Host {
    mode: Mode,
    /// Whether the requests to change a specified value are ignored.
    read_only: bool,
    disabled: bool,
    /// Whether the tab bar can receive the focus, if it's not the default.
    focusable: Option<bool>,
    tabs: Vec<(u32, &'static str)>,
    /// The value of `current_tab`, unless it's unspecified.
    value: Option<u32>,
    /// The values that `current_tab_changed` was emitted with.
    changed: Vec<Option<u32>>,
    /// The values that `current_tab_change_requested` was emitted with.
    requested: Vec<Option<u32>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            read_only: false,
            disabled: false,
            focusable: None,
            tabs: vec![(RED, "Red"), (GREEN, "Green"), (BLUE, "Blue")],
            value: None,
            changed: Vec::new(),
            requested: Vec::new(),
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn with_mode(mode: Mode, value: Option<u32>) -> Self {
        Self {
            mode,
            value,
            ..Self::default()
        }
    }

    fn with_tabs(tabs: &[(u32, &'static str)]) -> Self {
        Self {
            tabs: tabs.to_vec(),
            ..Self::default()
        }
    }

    fn tab_changed(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        self.changed.push(event.into_data());
        Ok(())
    }

    fn change_requested(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.requested.push(value);
        if !self.read_only {
            self.value = value;
        }
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut bar = TabBar::new()
            .with_data_tabs(self.tabs.iter().copied())
            .with_enabled(!self.disabled)
            .on_current_tab_changed(ctx, Self::tab_changed);
        if let Some(focusable) = self.focusable {
            bar = bar.with_focusable(focusable);
        }
        match self.mode {
            Mode::Unspecified => {}
            Mode::Specified => {
                bar = bar.on_current_tab_change_requested(ctx, Self::change_requested);
                if let Some(value) = self.value {
                    bar = bar.with_current_tab(value);
                }
            }
            Mode::Bound => bar = bar.bind_current_tab(ctx, bind!(self.value)),
        }
        let window = Window::new("test")
            .with_child(bar.with_key("bar").arc())?
            .with_child(Button::new("Button").with_key("button").arc())?;
        Ok(window.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn app_with(host: Host) -> App {
    test_app_with_font(host)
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

fn bar(app: &App) -> &TabBar<u32> {
    app.ui().widget_at(&path(BAR)).unwrap()
}

/// Path of the tab with this index.
fn tab_path(index: usize) -> String {
    format!("{BAR}.{index}")
}

fn tab(app: &App, index: usize) -> &Tab {
    app.ui().widget_at(&path(&tab_path(index))).unwrap()
}

/// Index of the current tab of the tab bar. Checks that it's the only selected `Tab`.
fn current(app: &App) -> usize {
    let current = bar(app).current_index().unwrap();
    for index in 0..bar(app).tabs().len() {
        assert_eq!(tab(app, index).is_selected(), index == current, "{index}");
    }
    current
}

fn click(app: &mut App, index: usize) {
    click_at(app, &path(&tab_path(index)));
}

fn pressed(key: NamedKey) -> KeyboardInput {
    KeyboardInput::named(key, ElementState::Pressed)
}

/// Sends a key event to the tab bar. Returns whether the tab bar has consumed it.
fn key(app: &mut App, input: KeyboardInput) -> bool {
    app.keyboard_input(&path(BAR), input).unwrap()
}

/// Makes the window active and gives the tab bar the keyboard focus.
fn focus(app: &mut App) {
    let (window, bar) = (id(app, WINDOW), id(app, BAR));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(bar, FocusReason::Keyboard).unwrap();
}

/// Indexes of the tabs that have the keyboard focus as delegates of the tab bar.
fn focused_tabs(app: &App) -> Vec<usize> {
    let count = bar(app).tabs().len();
    (0..count)
        .filter(|index| app.ui().is_focused(id(app, &tab_path(*index))).unwrap())
        .collect()
}

/// Requests an accessibility action for the node of the widget at `at`.
fn accessibility_action(app: &mut App, at: &str, action: accesskit::Action) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, at).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request).unwrap();
}

// Tabs.

#[test]
fn new_tab_bar_is_empty() {
    let bar = TabBar::<u32>::new();
    assert!(bar.tabs().is_empty());
    assert_eq!(bar.current_tab(), None);
    assert_eq!(bar.current_index(), None);
    assert!(!bar.tabs.is_specified());
    assert!(!bar.current_tab.is_specified());
    assert!(bar.is_focusable());
    assert_eq!(bar.key_event_delegate(), None);
    assert!(built_children(&bar).is_empty());
}

#[test]
fn values_of_tabs_are_their_indexes_by_default() {
    let bar = TabBar::new().with_tab("General").with_tab("Advanced");
    assert_eq!(
        bar.tabs(),
        &[(0, "General".to_owned()), (1, "Advanced".to_owned())]
    );
    let bar = bar.with_tabs(["Fonts", "Colors"]).with_tab("Keys");
    let tabs: Vec<(usize, &str)> = bar
        .tabs()
        .iter()
        .map(|(data, title)| (*data, title.as_str()))
        .collect();
    assert_eq!(
        tabs,
        [
            (0, "General"),
            (1, "Advanced"),
            (2, "Fonts"),
            (3, "Colors"),
            (4, "Keys")
        ]
    );
    assert_eq!(bar.with_current_tab(3).current_index(), Some(3));
}

#[test]
fn tabs_with_data_are_in_order_of_setters() {
    let bar = TabBar::new()
        .with_data_tab("red", "Red")
        .with_data_tabs([("green", String::from("Green")), ("blue", "Blue".into())])
        .with_data_tab("black", String::from("Black"));
    let titles: Vec<&str> = bar.tabs().iter().map(|(_, title)| title.as_str()).collect();
    assert_eq!(titles, ["Red", "Green", "Blue", "Black"]);
    let values: Vec<&str> = bar.tabs().iter().map(|(data, _)| *data).collect();
    assert_eq!(values, ["red", "green", "blue", "black"]);
    assert_eq!(bar.with_current_tab("blue").current_index(), Some(2));
}

#[test]
fn first_tab_is_current_without_matching_value() {
    let bar = || TabBar::new().with_data_tabs([(RED, "Red"), (GREEN, "Green"), (BLUE, "Blue")]);
    assert_eq!(bar().current_index(), Some(0));
    assert_eq!(bar().with_current_tab(GREEN).current_index(), Some(1));
    assert_eq!(bar().with_current_tab(BLUE).current_index(), Some(2));
    assert_eq!(bar().with_current_tab(OTHER).current_index(), Some(0));
    assert_eq!(bar().with_current_tab(OTHER).current_tab(), Some(&OTHER));
    assert_eq!(
        TabBar::<u32>::new().with_current_tab(RED).current_index(),
        None
    );
}

#[test]
fn first_of_tabs_with_same_value_is_current() {
    let bar = TabBar::new()
        .with_data_tabs([(RED, "Red"), (GREEN, "Green"), (GREEN, "Lime")])
        .with_current_tab(GREEN);
    assert_eq!(bar.current_index(), Some(1));
}

#[test]
fn tab_bar_builds_tab_for_each_tab() {
    let bar = TabBar::new()
        .with_data_tabs([(RED, "Red"), (GREEN, "Green"), (BLUE, "Blue")])
        .with_current_tab(GREEN);
    let children = built_children(&bar);
    assert_eq!(children.len(), 3);
    let expected = [
        ("Red", false, false),
        ("Green", true, false),
        ("Blue", false, true),
    ];
    for (index, (title, selected, after_current)) in expected.into_iter().enumerate() {
        let tab = children.get(&index.into()).unwrap();
        let tab = tab.downcast_ref::<Tab>().unwrap();
        assert_eq!(tab.title(), title);
        assert_eq!(tab.is_selected(), selected, "{title}");
        let style: &Style = tab.as_ref();
        assert_eq!(
            style.has_class(AFTER_CURRENT_CLASS),
            after_current,
            "{title}"
        );
    }
}

#[test]
fn tabs_follow_host() {
    let mut app = app_with(Host::with_mode(Mode::Specified, Some(BLUE)));
    assert_eq!(current(&app), 2);
    change_host(&mut app, |host| host.value = Some(RED));
    assert_eq!(current(&app), 0);
    // The current tab is found by its value.
    change_host(&mut app, |host| {
        host.tabs = vec![(GREEN, "Green"), (OTHER, "Other"), (RED, "Crimson")]
    });
    assert_eq!(current(&app), 2);
    assert_eq!(tab(&app, 2).title(), "Crimson");
    change_host(&mut app, |host| host.tabs.truncate(2));
    assert_eq!(current(&app), 0);
    assert!(app.ui().find(&path(&tab_path(2))).is_none());
    change_host(&mut app, |host| host.tabs.clear());
    assert_eq!(bar(&app).current_index(), None);
    assert!(app.ui().find(&path(&tab_path(0))).is_none());
}

// Current tab.

#[test]
fn unspecified_current_tab_is_changed_by_tab_bar() {
    let mut app = app_with(Host::default());
    assert_eq!(current(&app), 0);
    assert_eq!(bar(&app).current_tab(), None);
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    assert_eq!(bar(&app).current_tab(), Some(&GREEN));
    assert_eq!(host(&app).changed, [Some(GREEN)]);
    click(&mut app, 2);
    assert_eq!(current(&app), 2);
    assert_eq!(host(&app).changed, [Some(GREEN), Some(BLUE)]);
    assert!(host(&app).requested.is_empty());
}

#[test]
fn choosing_current_tab_does_nothing() {
    let mut app = app_with(Host::default());
    // The first tab is current, but its value is not the value of `current_tab`.
    click(&mut app, 0);
    assert_eq!(bar(&app).current_tab(), None);
    click(&mut app, 2);
    click(&mut app, 2);
    assert_eq!(host(&app).changed, [Some(BLUE)]);

    let mut app = app_with(Host::with_mode(Mode::Specified, Some(GREEN)));
    click(&mut app, 1);
    assert!(host(&app).requested.is_empty());
}

#[test]
fn specified_current_tab_is_changed_by_owner() {
    let mut app = app_with(Host::with_mode(Mode::Specified, Some(GREEN)));
    assert_eq!(current(&app), 1);
    click(&mut app, 2);
    assert_eq!(host(&app).requested, [Some(BLUE)]);
    assert_eq!(host(&app).value, Some(BLUE));
    assert_eq!(current(&app), 2);
    assert_eq!(host(&app).changed, [Some(BLUE)]);
}

#[test]
fn owner_can_keep_current_tab() {
    let mut app = app_with(Host {
        read_only: true,
        ..Host::with_mode(Mode::Specified, Some(GREEN))
    });
    click(&mut app, 2);
    assert_eq!(host(&app).requested, [Some(BLUE)]);
    assert_eq!(current(&app), 1);
    assert_eq!(bar(&app).current_tab(), Some(&GREEN));
    assert!(host(&app).changed.is_empty());
    assert!(key(&mut app, pressed(NamedKey::ArrowLeft)));
    assert_eq!(host(&app).requested, [Some(BLUE), Some(RED)]);
    assert_eq!(current(&app), 1);
}

#[test]
fn bound_current_tab_is_stored_in_owner() {
    let mut app = app_with(Host::with_mode(Mode::Bound, None));
    assert_eq!(current(&app), 0);
    click(&mut app, 2);
    assert_eq!(host(&app).value, Some(BLUE));
    assert_eq!(current(&app), 2);
    assert!(key(&mut app, pressed(NamedKey::Home)));
    assert_eq!(host(&app).value, Some(RED));
    assert_eq!(current(&app), 0);
    change_host(&mut app, |host| host.value = Some(GREEN));
    assert_eq!(current(&app), 1);
    assert_eq!(host(&app).changed, [Some(BLUE), Some(RED), Some(GREEN)]);
}

#[test]
fn tab_with_value_of_current_tab_cannot_be_chosen_again() {
    let tabs = [(RED, "Red"), (GREEN, "Green"), (GREEN, "Lime")];
    let mut app = app_with(Host::with_tabs(&tabs));
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    // The last tab has the same value, so the first of them stays current.
    click(&mut app, 2);
    assert_eq!(current(&app), 1);
    assert_eq!(host(&app).changed, [Some(GREEN)]);
}

// Mouse.

#[test]
fn tab_is_chosen_when_button_is_pressed() {
    let mut app = app_with(Host::default());
    move_mouse_to(&mut app, &path(&tab_path(1)));
    mouse_button(
        &mut app,
        &path(BAR),
        ElementState::Pressed,
        MouseButton::Left,
    );
    assert_eq!(current(&app), 1);
    // The pointer can leave the tab before the button is released.
    move_mouse_to(&mut app, &path(&tab_path(2)));
    mouse_button(
        &mut app,
        &path(BAR),
        ElementState::Released,
        MouseButton::Left,
    );
    assert_eq!(current(&app), 1);
    assert_eq!(host(&app).changed, [Some(GREEN)]);
}

#[test]
fn other_mouse_buttons_do_not_choose_tab() {
    let mut app = app_with(Host::default());
    move_mouse_to(&mut app, &path(&tab_path(1)));
    for button in [MouseButton::Right, MouseButton::Middle] {
        mouse_button(&mut app, &path(BAR), ElementState::Pressed, button);
        mouse_button(&mut app, &path(BAR), ElementState::Released, button);
    }
    assert_eq!(current(&app), 0);
    assert!(host(&app).changed.is_empty());
}

#[test]
fn disabled_tab_bar_ignores_user() {
    let mut app = app_with(Host {
        disabled: true,
        ..Host::default()
    });
    click(&mut app, 1);
    assert_eq!(current(&app), 0);
    assert!(!key(&mut app, pressed(NamedKey::ArrowRight)));
    assert_eq!(current(&app), 0);
    assert!(host(&app).changed.is_empty());
}

// Keyboard.

#[test]
fn arrow_keys_choose_adjacent_tab_without_wrapping() {
    let mut app = app_with(Host::default());
    assert!(key(&mut app, pressed(NamedKey::ArrowRight)));
    assert_eq!(current(&app), 1);
    assert!(key(&mut app, pressed(NamedKey::ArrowRight)));
    assert_eq!(current(&app), 2);
    // There is no tab after the last one, but the key is consumed.
    assert!(key(&mut app, pressed(NamedKey::ArrowRight)));
    assert_eq!(current(&app), 2);
    assert!(key(&mut app, pressed(NamedKey::ArrowLeft)));
    assert_eq!(current(&app), 1);
    assert!(key(&mut app, pressed(NamedKey::ArrowLeft)));
    assert_eq!(current(&app), 0);
    assert!(key(&mut app, pressed(NamedKey::ArrowLeft)));
    assert_eq!(current(&app), 0);
    assert_eq!(
        host(&app).changed,
        [Some(GREEN), Some(BLUE), Some(GREEN), Some(RED)]
    );
}

#[test]
fn home_and_end_choose_first_and_last_tab() {
    let mut app = app_with(Host::default());
    assert!(key(&mut app, pressed(NamedKey::End)));
    assert_eq!(current(&app), 2);
    assert!(key(&mut app, pressed(NamedKey::End)));
    assert_eq!(current(&app), 2);
    assert!(key(&mut app, pressed(NamedKey::Home)));
    assert_eq!(current(&app), 0);
    assert!(key(&mut app, pressed(NamedKey::Home)));
    assert_eq!(current(&app), 0);
    assert_eq!(host(&app).changed, [Some(BLUE), Some(RED)]);
}

#[test]
fn held_key_is_repeated() {
    let mut app = app_with(Host::default());
    assert!(key(&mut app, pressed(NamedKey::ArrowRight)));
    assert!(key(
        &mut app,
        pressed(NamedKey::ArrowRight).with_repeat(true)
    ));
    assert_eq!(current(&app), 2);
}

#[test]
fn other_keys_are_not_consumed() {
    let mut app = app_with(Host::default());
    for other in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::Enter,
        NamedKey::Space,
        NamedKey::Tab,
        NamedKey::Escape,
    ] {
        assert!(!key(&mut app, pressed(other)), "{other:?}");
    }
    // Releases of the keys are not consumed.
    for released in [NamedKey::ArrowRight, NamedKey::End] {
        let input = KeyboardInput::named(released, ElementState::Released);
        assert!(!key(&mut app, input), "{released:?}");
    }
    assert_eq!(current(&app), 0);
    assert!(host(&app).changed.is_empty());
}

#[test]
fn keys_with_modifiers_are_not_consumed() {
    let mut app = app_with(Host::default());
    for modifiers in [
        ModifiersState::SHIFT,
        ModifiersState::CONTROL,
        ModifiersState::ALT,
        ModifiersState::SUPER,
    ] {
        for named in [NamedKey::ArrowRight, NamedKey::End] {
            let input = pressed(named).with_modifiers(modifiers);
            assert!(!key(&mut app, input), "{modifiers:?} {named:?}");
        }
    }
    assert_eq!(current(&app), 0);
}

#[test]
fn empty_tab_bar_consumes_its_keys() {
    let mut app = app_with(Host::with_tabs(&[]));
    for named in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Home,
        NamedKey::End,
    ] {
        assert!(key(&mut app, pressed(named)), "{named:?}");
    }
    assert!(!key(&mut app, pressed(NamedKey::Enter)));
    assert!(host(&app).changed.is_empty());
}

// Focus.

#[test]
fn focused_tab_bar_receives_keys_of_window() {
    let mut app = app_with(Host::default());
    let (window, bar) = (id(&app, WINDOW), id(&app, BAR));
    focus(&mut app);
    assert_eq!(app.ui().focused_widget(window), Some(bar));
    app.window_keyboard_input(window, pressed(NamedKey::End))
        .unwrap();
    assert_eq!(current(&app), 2);
    app.window_keyboard_input(window, pressed(NamedKey::ArrowLeft))
        .unwrap();
    assert_eq!(current(&app), 1);
    assert_eq!(app.ui().focused_widget(window), Some(bar));
}

#[test]
fn click_on_tab_gives_tab_bar_focus() {
    let mut app = app_with(Host::default());
    let (window, bar, button) = (id(&app, WINDOW), id(&app, BAR), id(&app, BUTTON));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(button, FocusReason::Keyboard).unwrap();
    click(&mut app, 1);
    assert_eq!(app.ui().focused_widget(window), Some(bar));
    assert_eq!(current(&app), 1);
}

#[test]
fn tab_bar_that_is_not_focusable_is_only_used_with_mouse() {
    let mut app = app_with(Host {
        focusable: Some(false),
        ..Host::default()
    });
    assert!(!bar(&app).is_focusable());
    let (window, button) = (id(&app, WINDOW), id(&app, BUTTON));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(button, FocusReason::Keyboard).unwrap();
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    assert_eq!(app.ui().focused_widget(window), Some(button));
    assert_eq!(focused_tabs(&app), [] as [usize; 0]);
}

#[test]
fn tab_key_stops_at_tab_bar_once() {
    let mut app = app_with(Host::default());
    let (window, bar, button) = (id(&app, WINDOW), id(&app, BAR), id(&app, BUTTON));
    focus(&mut app);
    app.window_keyboard_input(window, pressed(NamedKey::Tab))
        .unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(button));
    app.window_keyboard_input(window, pressed(NamedKey::Tab))
        .unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(bar));
    assert_eq!(current(&app), 0);
}

#[test]
fn current_tab_is_delegate_of_tab_bar() {
    let mut app = app_with(Host::default());
    assert_eq!(bar(&app).key_event_delegate(), Some(path(".0")));
    focus(&mut app);
    assert!(app.ui().is_focused(id(&app, BAR)).unwrap());
    assert_eq!(focused_tabs(&app), [0]);
    // The focus follows the current tab.
    assert!(key(&mut app, pressed(NamedKey::End)));
    assert_eq!(bar(&app).key_event_delegate(), Some(path(".2")));
    assert_eq!(focused_tabs(&app), [2]);
    click(&mut app, 1);
    assert_eq!(focused_tabs(&app), [1]);

    let button = id(&app, BUTTON);
    app.set_focus(button, FocusReason::Keyboard).unwrap();
    assert_eq!(focused_tabs(&app), [] as [usize; 0]);
}

#[test]
fn tabs_have_checked_pseudoclass_of_current_tab() {
    let mut app = app_with(Host::default());
    click(&mut app, 2);
    let checked: Vec<bool> = (0..3)
        .map(|index| tab(&app, index).pseudoclasses() == PseudoClasses::CHECKED)
        .collect();
    assert_eq!(checked, [false, false, true]);
}

// Accessibility.

#[test]
fn tab_bar_is_list_of_tabs_for_accessibility() {
    let mut app = app_with(Host::default());
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, bar, red, green, blue, button, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(
        window.ends_with("children=[.#0.bar, .#0.button]"),
        "{window}"
    );
    assert!(
        bar.starts_with(".#0.bar: TabList bounds=")
            && bar.ends_with(" actions=[Focus] children=[.#0.bar.0, .#0.bar.1, .#0.bar.2]"),
        "{bar}"
    );
    assert!(
        red.starts_with(".#0.bar.0: Tab label=\"Red\" bounds=")
            && red.ends_with(" selected actions=[Focus, Click]"),
        "{red}"
    );
    assert!(
        green.starts_with(".#0.bar.1: Tab label=\"Green\" bounds=")
            && green.ends_with(" selectable actions=[Click]"),
        "{green}"
    );
    assert!(
        blue.starts_with(".#0.bar.2: Tab label=\"Blue\" bounds=")
            && blue.ends_with(" selectable actions=[Click]"),
        "{blue}"
    );
    assert!(button.starts_with(".#0.button: Button"), "{button}");
    // The tab bar has the focus: it's the first widget that can receive it.
    // The focus is reported on the current tab.
    assert_eq!(*focus, "focus=.#0.bar.0");
}

#[test]
fn accessibility_focus_is_on_current_tab() {
    let mut app = app_with(Host::default());
    focus(&mut app);
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    assert!(tree.ends_with("focus=.#0.bar.0\n"), "{tree}");
    assert!(key(&mut app, pressed(NamedKey::ArrowRight)));
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(".#0.bar.0: Tab label=\"Red\"") && changes.contains(" selectable "),
        "{changes}"
    );
    assert!(
        changes.contains(".#0.bar.1: Tab label=\"Green\""),
        "{changes}"
    );
    assert!(changes.ends_with("focus=.#0.bar.1\n"), "{changes}");

    let button = id(&app, BUTTON);
    app.set_focus(button, FocusReason::Keyboard).unwrap();
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.ends_with("focus=.#0.button\n"), "{changes}");
}

#[test]
fn accessibility_click_chooses_tab() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, &tab_path(2), accesskit::Action::Click);
    assert_eq!(current(&app), 2);
    assert_eq!(host(&app).changed, [Some(BLUE)]);
}

#[test]
fn accessibility_focus_of_current_tab_focuses_tab_bar() {
    let mut app = app_with(Host::default());
    let (window, bar) = (id(&app, WINDOW), id(&app, BAR));
    app.window_focus_changed(window, true).unwrap();
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, &tab_path(0), accesskit::Action::Focus);
    assert_eq!(app.ui().focused_widget(window), Some(bar));
    assert_eq!(focused_tabs(&app), [0]);
}

#[traced_test]
#[test]
fn tab_bar_has_no_accessibility_actions_of_its_own() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, BAR, accesskit::Action::Click);
    assert!(logs_contain("unsupported action of a tab bar: Click"));
    assert_eq!(current(&app), 0);
}
