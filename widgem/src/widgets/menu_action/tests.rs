use {
    super::*,
    crate::{
        app::App,
        event::Handler,
        key::KeyPath,
        menu::MenuItem,
        test_widgets::{
            KeyCode, accessibility_changes, accessibility_tree, built_children, key_input,
            mouse_button, move_mouse_to, test_app, window_of,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix},
        widgets::{Button, Window},
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{event::DeviceId, keyboard::ModifiersState},
};

/// Path of the item built by `Host`.
const ITEM: &str = ".#0.item";

/// Builds a window with a `MenuAction` and lists the events that it has emitted.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    /// Whether the item is current.
    current: bool,
    disabled: bool,
    /// Whether a button is built before the item, so that it has the focus at start.
    with_button: bool,
    log: Vec<&'static str>,
    /// The texts that `text_typed` was emitted with.
    typed: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn report(name: &'static str) -> impl Handler<Self, ()> {
        move |this: &mut Self, _| {
            this.log.push(name);
            Ok(())
        }
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let item = MenuAction::new("Open")
            .on_triggered(ctx, Self::report("triggered"))
            .on_current_requested(ctx, Self::report("current"))
            .on_previous_item_requested(ctx, Self::report("previous"))
            .on_next_item_requested(ctx, Self::report("next"))
            .on_close_requested(ctx, Self::report("close"))
            .on_text_typed(ctx, |this: &mut Self, event: Event<'_, String>| {
                this.typed.push(event.into_data());
                Ok(())
            })
            .with_current(self.current)
            .with_enabled(!self.disabled);
        let mut window = Window::new("test");
        if self.with_button {
            window = window.with_child(Button::new("first").with_key("button").arc())?;
        }
        Ok(window.with_child(item.with_key("item").arc())?.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    host.downcast_mut().unwrap()
}

/// Changes the host and builds it again.
fn change(app: &mut App, change: impl FnOnce(&mut Host)) {
    change(host_mut(app));
    let root = app.ui().root();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
}

/// What the item has emitted since the previous call.
fn reports(app: &mut App) -> Vec<&'static str> {
    std::mem::take(&mut host_mut(app).log)
}

fn pressed(key: NamedKey) -> KeyboardInput {
    KeyboardInput::named(key, ElementState::Pressed)
}

/// Sends the input to the item. Returns whether the item has consumed it
/// and what it has emitted.
fn send(app: &mut App, input: KeyboardInput) -> (bool, Vec<&'static str>) {
    let is_consumed = app.keyboard_input(&path(ITEM), input).unwrap();
    (is_consumed, reports(app))
}

fn move_to_item(app: &mut App) {
    move_mouse_to(app, &path(ITEM));
}

/// Moves the mouse pointer to a position that is not over any widget.
fn move_out(app: &mut App) {
    let window = window_of(app, &path(ITEM));
    let pos = Point::new((-10).ppx(), (-10).ppx());
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn mouse(app: &mut App, state: ElementState, button: MouseButton) {
    mouse_button(app, &path(ITEM), state, button);
}

fn grabber(app: &App) -> Option<WidgetId> {
    app.ui().mouse_grabber(window_of(app, &path(ITEM)))
}

fn current_app() -> App {
    let host = Host {
        current: true,
        ..Host::default()
    };
    test_app(host).unwrap()
}

#[test]
fn item_shows_text() {
    let item = MenuAction::new("Open");
    assert_eq!(item.text(), "Open");
    let children = built_children(&item);
    let keys: Vec<String> = children.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["text"]);

    let app = test_app(Host::default()).unwrap();
    let text = app.ui().widget_at::<Text>(&path(".#0.item.text")).unwrap();
    assert_eq!(text.text(), "Open");
}

#[test]
fn item_is_menu_item() {
    let item = MenuAction::new("Open").boxed();
    assert_eq!(item.as_menu_item().unwrap().search_text(), Some("Open"));
    let mut item = MenuAction::new("").boxed();
    assert_eq!(item.as_menu_item().unwrap().search_text(), Some(""));
    assert!(item.as_menu_item_mut().is_some());
}

// Keyboard.

#[test]
fn item_has_focus() {
    let app = test_app(Host::default()).unwrap();
    let window = id(&app, ".#0");
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ITEM)));
}

#[test]
fn keys_emit_events() {
    let shift_tab = pressed(NamedKey::Tab).with_modifiers(ModifiersState::SHIFT);
    let cases = [
        (pressed(NamedKey::Enter), "triggered"),
        (pressed(NamedKey::Space), "triggered"),
        (pressed(NamedKey::ArrowUp), "previous"),
        (shift_tab, "previous"),
        (pressed(NamedKey::ArrowDown), "next"),
        (pressed(NamedKey::Tab), "next"),
        (pressed(NamedKey::Escape), "close"),
    ];
    let mut app = test_app(Host::default()).unwrap();
    for (input, event) in cases {
        let description = format!("{input:?}");
        assert_eq!(send(&mut app, input), (true, vec![event]), "{description}");
    }
}

/// The texts that the item has reported as typed since the previous call.
fn typed(app: &mut App) -> Vec<String> {
    std::mem::take(&mut host_mut(app).typed)
}

#[test]
fn keys_that_type_text_report_it() {
    let mut app = test_app(Host::default()).unwrap();
    let ignored = (false, Vec::new());
    let consumed = (true, Vec::new());
    let char_key = |char: char| key_input(KeyCode::Char(char), ElementState::Pressed);
    assert_eq!(send(&mut app, char_key('o')), consumed);
    assert_eq!(send(&mut app, char_key('P')), consumed);
    assert_eq!(send(&mut app, char_key('1')), consumed);
    assert_eq!(typed(&mut app), ["o", "P", "1"]);

    // With Shift.
    let shifted = char_key('E').with_modifiers(ModifiersState::SHIFT);
    assert_eq!(send(&mut app, shifted), consumed);
    assert_eq!(typed(&mut app), ["E"]);

    // The Space key triggers the item.
    let space = key_input(KeyCode::Space, ElementState::Pressed);
    assert_eq!(send(&mut app, space), (true, vec!["triggered"]));
    // Releases and shortcuts are left alone.
    let release = key_input(KeyCode::Char('o'), ElementState::Released);
    assert_eq!(send(&mut app, release), ignored);
    for modifiers in [
        ModifiersState::CONTROL,
        ModifiersState::ALT,
        ModifiersState::SUPER,
    ] {
        let input = char_key('o').with_modifiers(modifiers);
        assert_eq!(send(&mut app, input), ignored, "{modifiers:?}");
    }
    assert_eq!(typed(&mut app), [""; 0]);
}

#[test]
fn other_keys_and_releases_are_not_consumed() {
    let mut app = test_app(Host::default()).unwrap();
    let ignored = (false, Vec::new());
    for key in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Home,
        NamedKey::Backspace,
    ] {
        assert_eq!(send(&mut app, pressed(key)), ignored, "{key:?}");
    }
    for key in [
        NamedKey::Enter,
        NamedKey::Space,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Tab,
        NamedKey::Escape,
    ] {
        let input = KeyboardInput::named(key, ElementState::Released);
        assert_eq!(send(&mut app, input), ignored, "{key:?}");
    }
}

#[test]
fn keys_of_window_go_to_item() {
    let mut app = test_app(Host::default()).unwrap();
    let window = id(&app, ".#0");
    app.window_keyboard_input(window, pressed(NamedKey::Enter))
        .unwrap();
    assert_eq!(reports(&mut app), ["triggered"]);
}

#[test]
fn inactive_window_requests_closing() {
    let mut app = test_app(Host::default()).unwrap();
    let window = id(&app, ".#0");
    app.window_focus_changed(window, true).unwrap();
    assert!(reports(&mut app).is_empty());
    app.window_focus_changed(window, false).unwrap();
    assert_eq!(reports(&mut app), ["close"]);
}

#[test]
fn item_focused_by_user_requests_current() {
    let host = |current| Host {
        current,
        with_button: true,
        ..Host::default()
    };
    for reason in [
        FocusReason::Mouse,
        FocusReason::Keyboard,
        FocusReason::Accessibility,
    ] {
        let mut app = test_app(host(false)).unwrap();
        let window = id(&app, ".#0");
        assert_eq!(
            app.ui().focused_widget(window),
            Some(id(&app, ".#0.button"))
        );
        app.set_focus(id(&app, ITEM), reason).unwrap();
        assert_eq!(app.ui().focused_widget(window), Some(id(&app, ITEM)));
        assert_eq!(reports(&mut app), ["current"], "{reason:?}");
    }
}

#[test]
fn current_item_focused_by_user_requests_nothing() {
    let host = Host {
        with_button: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    // The focus follows the current item.
    change(&mut app, |host| host.current = true);
    let window = id(&app, ".#0");
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ITEM)));
    assert!(reports(&mut app).is_empty());

    app.set_focus(id(&app, ".#0.button"), FocusReason::Mouse)
        .unwrap();
    app.set_focus(id(&app, ITEM), FocusReason::Accessibility)
        .unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ITEM)));
    assert!(reports(&mut app).is_empty());
}

#[test]
fn item_focused_by_system_does_not_request_current() {
    // The first widget of a window receives the focus.
    let mut app = test_app(Host::default()).unwrap();
    assert_eq!(
        app.ui().focused_widget(id(&app, ".#0")),
        Some(id(&app, ITEM))
    );
    assert!(reports(&mut app).is_empty());
}

// Mouse.

#[test]
fn pointer_over_item_that_is_not_current_requests_current() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_item(&mut app);
    assert_eq!(reports(&mut app), ["current"]);
    // It's asked for until the item is made current.
    move_out(&mut app);
    move_to_item(&mut app);
    assert_eq!(reports(&mut app), ["current"]);

    change(&mut app, |host| host.current = true);
    move_out(&mut app);
    move_to_item(&mut app);
    assert!(reports(&mut app).is_empty());

    change(&mut app, |host| host.current = false);
    move_out(&mut app);
    move_to_item(&mut app);
    assert_eq!(reports(&mut app), ["current"]);
}

#[test]
fn pointer_outside_item_requests_nothing() {
    let mut app = test_app(Host::default()).unwrap();
    move_out(&mut app);
    assert!(reports(&mut app).is_empty());
}

#[test]
fn item_does_not_consume_pointer_movements() {
    let mut app = current_app();
    move_to_item(&mut app);
    // The window receives them as well.
    assert!(app.ui().is_hovered(id(&app, ITEM)).unwrap());
    assert!(app.ui().is_hovered(id(&app, ".#0")).unwrap());
}

#[test]
fn click_triggers_item() {
    let mut app = current_app();
    move_to_item(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Left);
    // The item leaves the press to the menu, which grabs the mouse.
    assert_eq!(grabber(&app), None);
    assert!(reports(&mut app).is_empty());
    mouse(&mut app, ElementState::Released, MouseButton::Left);
    assert_eq!(reports(&mut app), ["triggered"]);
}

#[test]
fn release_outside_item_does_not_trigger() {
    let mut app = current_app();
    move_to_item(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Left);
    move_out(&mut app);
    mouse(&mut app, ElementState::Released, MouseButton::Left);
    assert!(reports(&mut app).is_empty());
}

#[test]
fn other_mouse_buttons_are_ignored() {
    let mut app = current_app();
    move_to_item(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Right);
    assert_eq!(grabber(&app), None);
    mouse(&mut app, ElementState::Released, MouseButton::Right);
    assert!(reports(&mut app).is_empty());
}

#[test]
fn disabled_item_ignores_input() {
    let host = Host {
        disabled: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    let window = id(&app, ".#0");
    assert_eq!(app.ui().focused_widget(window), None);
    move_to_item(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Left);
    mouse(&mut app, ElementState::Released, MouseButton::Left);
    app.window_keyboard_input(window, pressed(NamedKey::Enter))
        .unwrap();
    assert!(reports(&mut app).is_empty());
}

// Accessibility.

fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, ITEM).as_u64()),
        data,
    };
    let window = window_of(app, &path(ITEM));
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn item_is_one_accessibility_node() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(".#0"));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, item, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(window.ends_with("children=[.#0.item]"), "{window}");
    // The text has no node.
    assert!(
        item.starts_with(".#0.item: MenuItem label=\"Open\" bounds=")
            && item.ends_with(" selectable actions=[Focus, Click, Select, RemoveFromSelection]"),
        "{item}"
    );
    assert_eq!(*focus, "focus=.#0.item");
}

#[test]
fn accessibility_node_follows_enabled_state() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    change(&mut app, |host| host.disabled = true);
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(
        changes.contains(".#0.item: MenuItem label=\"Open\"") && changes.contains(" disabled "),
        "{changes}"
    );
}

#[test]
fn accessibility_click_triggers_current_item() {
    let mut app = current_app();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert_eq!(reports(&mut app), ["triggered"]);
}

#[test]
fn accessibility_click_triggers_item_that_is_not_current() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert_eq!(reports(&mut app), ["triggered"]);
}

#[test]
fn accessibility_node_is_selected_while_item_is_current() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(tree.contains(" selectable "), "{tree}");
    change(&mut app, |host| host.current = true);
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(changes.contains(" selected "), "{changes}");
    change(&mut app, |host| host.current = false);
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(changes.contains(" selectable "), "{changes}");
}

#[test]
fn accessibility_select_requests_current() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Select, None);
    assert_eq!(reports(&mut app), ["current"]);
    // The current item is already selected.
    change(&mut app, |host| host.current = true);
    accessibility_action(&mut app, accesskit::Action::Select, None);
    assert!(reports(&mut app).is_empty());
}

#[test]
fn accessibility_deselect_is_ignored() {
    let mut app = current_app();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::RemoveFromSelection, None);
    assert!(reports(&mut app).is_empty());
}

#[traced_test]
#[test]
fn accessibility_action_that_is_not_a_click_is_rejected() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Expand, None);
    assert!(logs_contain("unsupported action of a menu item: Expand"));
    let data = accesskit::ActionData::Value("text".into());
    accessibility_action(&mut app, accesskit::Action::Click, Some(data));
    assert!(logs_contain("unexpected data of Click"));
    assert!(reports(&mut app).is_empty());
}

// Style.

#[test]
fn theme_highlights_current_item() {
    let mut app = test_app(Host::default()).unwrap();
    let color = |app: &App| {
        let style = app.ui().inherited_style(id(app, ITEM)).unwrap();
        format!("{:?}", style.color)
    };
    let plain = color(&app);
    change(&mut app, |host| host.current = true);
    assert_ne!(color(&app), plain);
    change(&mut app, |host| host.current = false);
    assert_eq!(color(&app), plain);
}
