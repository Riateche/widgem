use {
    super::*,
    crate::{
        app::App,
        input::KeyboardInput,
        key::KeyPath,
        style::PseudoClasses,
        test_widgets::{
            accessibility_changes, accessibility_tree, built_children, mouse_button, move_mouse_to,
            test_app_with_font,
        },
        tree::WidgetId,
        widgets::Window,
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::keyboard::NamedKey,
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the tab built by `Host`.
const TAB: &str = ".#0.tab";
/// Path of the text of the tab built by `Host`.
const TEXT: &str = ".#0.tab.text";

/// Builds a window with a tab and counts its `pressed` events.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct Host {
    title: &'static str,
    selected: bool,
    disabled: bool,
    /// How many times `pressed` was emitted.
    pressed: u32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            title: "General",
            selected: false,
            disabled: false,
            pressed: 0,
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn tab_pressed(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.pressed += 1;
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let tab = Tab::new(self.title)
            .with_selected(self.selected)
            .with_enabled(!self.disabled)
            .on_pressed(ctx, Self::tab_pressed);
        let window = Window::new("test").with_child(tab.with_key("tab").arc())?;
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

fn pressed(app: &App) -> u32 {
    let host = app.ui().widget_at::<Host>(&path("root")).unwrap();
    host.pressed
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

fn tab(app: &App) -> &Tab {
    app.ui().widget_at::<Tab>(&path(TAB)).unwrap()
}

fn shown_text(app: &App) -> String {
    let text = app.ui().widget_at::<Text>(&path(TEXT)).unwrap();
    text.text().to_owned()
}

/// Presses or releases a mouse button over the tab.
fn button(app: &mut App, state: ElementState, button: MouseButton) {
    move_mouse_to(app, &path(TAB));
    mouse_button(app, &path(TAB), state, button);
}

/// Requests an accessibility action for the node of the tab.
fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) -> anyhow::Result<()> {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, TAB).as_u64()),
        data,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request)
}

#[test]
fn tab_builds_text_with_title_in_single_line() {
    let tab = Tab::new("General");
    assert_eq!(tab.title(), "General");
    assert!(!tab.is_selected());
    let children = built_children(&tab);
    assert_eq!(children.len(), 1);
    let text = children.get(&"text".into()).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "General");
    assert!(!text.is_multiline());
    assert_eq!(text.wrap(), Wrap::None);
}

#[test]
fn text_follows_title() {
    let mut app = app_with(Host::default());
    assert_eq!(shown_text(&app), "General");
    change_host(&mut app, |host| host.title = "Advanced");
    assert_eq!(tab(&app).title(), "Advanced");
    assert_eq!(shown_text(&app), "Advanced");
}

#[test]
fn selected_tab_is_checked() {
    let mut app = app_with(Host::default());
    assert!(!tab(&app).is_selected());
    assert_eq!(tab(&app).pseudoclasses(), PseudoClasses::empty());
    change_host(&mut app, |host| host.selected = true);
    assert!(tab(&app).is_selected());
    assert_eq!(tab(&app).pseudoclasses(), PseudoClasses::CHECKED);
    change_host(&mut app, |host| host.selected = false);
    assert_eq!(tab(&app).pseudoclasses(), PseudoClasses::empty());
}

#[test]
fn press_of_left_button_emits_pressed() {
    let mut app = app_with(Host::default());
    button(&mut app, ElementState::Pressed, MouseButton::Left);
    assert_eq!(pressed(&app), 1);
    // The release does nothing.
    button(&mut app, ElementState::Released, MouseButton::Left);
    assert_eq!(pressed(&app), 1);
    // The tab doesn't select itself.
    assert!(!tab(&app).is_selected());

    button(&mut app, ElementState::Pressed, MouseButton::Left);
    assert_eq!(pressed(&app), 2);
    button(&mut app, ElementState::Released, MouseButton::Left);
}

#[test]
fn other_buttons_do_nothing() {
    let mut app = app_with(Host::default());
    for other in [MouseButton::Right, MouseButton::Middle] {
        button(&mut app, ElementState::Pressed, other);
        button(&mut app, ElementState::Released, other);
    }
    assert_eq!(pressed(&app), 0);
}

#[test]
fn selected_tab_emits_pressed_too() {
    let mut app = app_with(Host {
        selected: true,
        ..Host::default()
    });
    button(&mut app, ElementState::Pressed, MouseButton::Left);
    assert_eq!(pressed(&app), 1);
}

#[test]
fn disabled_tab_is_not_pressed() {
    let mut app = app_with(Host {
        disabled: true,
        ..Host::default()
    });
    button(&mut app, ElementState::Pressed, MouseButton::Left);
    button(&mut app, ElementState::Released, MouseButton::Left);
    assert_eq!(pressed(&app), 0);
}

#[test]
fn tab_cannot_receive_focus_and_handles_no_keys() {
    assert!(!Tab::new("General").is_focusable());
    assert!(Tab::new("General").with_focusable(true).is_focusable());

    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    button(&mut app, ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.ui().focused_widget(window), None);
    for key in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Enter,
        NamedKey::Space,
    ] {
        let input = KeyboardInput::named(key, ElementState::Pressed);
        assert!(!app.keyboard_input(&path(TAB), input).unwrap(), "{key:?}");
    }
    assert_eq!(pressed(&app), 1);
}

#[test]
fn tab_is_one_accessibility_node() {
    let mut app = app_with(Host::default());
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, tab, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(window.ends_with("children=[.#0.tab]"), "{window}");
    // The text has no node.
    assert!(
        tab.starts_with(".#0.tab: Tab label=\"General\" bounds=")
            && tab.ends_with(" selectable actions=[Click]"),
        "{tab}"
    );
    assert_eq!(*focus, "focus=.#0");
}

#[test]
fn accessibility_node_follows_tab() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    change_host(&mut app, |host| host.selected = true);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" selected actions=[Click]"), "{changes}");
    change_host(&mut app, |host| host.title = "Advanced");
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(".#0.tab: Tab label=\"Advanced\""),
        "{changes}"
    );
    change_host(&mut app, |host| host.disabled = true);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" disabled "), "{changes}");
}

#[test]
fn accessibility_click_emits_pressed() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, accesskit::Action::Click, None).unwrap();
    assert_eq!(pressed(&app), 1);
    assert!(!tab(&app).is_selected());
}

#[traced_test]
#[test]
fn unsupported_accessibility_actions_are_rejected() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, accesskit::Action::Expand, None).unwrap();
    assert!(logs_contain("unsupported action of a tab: Expand"));
    let data = accesskit::ActionData::Value("x".into());
    accessibility_action(&mut app, accesskit::Action::Click, Some(data)).unwrap();
    assert!(logs_contain("unexpected data of Click"));
    assert_eq!(pressed(&app), 0);
}
