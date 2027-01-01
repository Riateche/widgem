use {
    super::*,
    crate::{
        app::App,
        key::KeyPath,
        test_widgets::{
            accessibility_tree, built_children, mouse_button, move_mouse_to, test_app_with_font,
        },
        tree::WidgetId,
        widgets::Window,
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::NamedKey,
    },
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the item built by `Host`.
const ITEM: &str = ".#0.item";

/// Builds a window with an item and remembers the events of the item.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    in_popup: bool,
    current: bool,
    log: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn in_popup() -> Self {
        Self {
            in_popup: true,
            ..Self::default()
        }
    }

    /// Returns a handler that remembers an event with this name.
    fn log<E: std::fmt::Debug + 'static>(
        name: &'static str,
    ) -> impl Fn(&mut Self, Event<'_, E>) -> anyhow::Result<()> + Send + Sync + 'static {
        move |this: &mut Self, event: Event<'_, E>| {
            this.log.push(format!("{name} {:?}", event.data()));
            Ok(())
        }
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut item = DropdownItem::new(7_u32, "Apple")
            .with_in_popup(self.in_popup)
            .with_current(self.current)
            .on_triggered(ctx, Self::log("triggered"));
        let events: &mut MenuItemEvents = item.as_mut();
        events
            .current_requested
            .add_handler(ctx, Self::log("current"));
        events
            .next_item_requested
            .add_handler(ctx, Self::log("next"));
        events.text_typed.add_handler(ctx, Self::log("typed"));
        let window = Window::new("test").with_child(item.with_key("item").arc())?;
        Ok(window.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn log(app: &App) -> Vec<String> {
    let host = app.ui().widget_at::<Host>(&path("root")).unwrap();
    host.log.clone()
}

fn click(app: &mut App) {
    move_mouse_to(app, &path(ITEM));
    for state in [ElementState::Pressed, ElementState::Released] {
        mouse_button(app, &path(ITEM), state, MouseButton::Left);
    }
}

/// Sends a press of the key to the item. Returns whether the item has consumed it.
fn key(app: &mut App, key: NamedKey) -> bool {
    let input = KeyboardInput::named(key, ElementState::Pressed);
    app.keyboard_input(&path(ITEM), input).unwrap()
}

/// Requests an accessibility action for the node of the item.
fn accessibility_action(app: &mut App, action: accesskit::Action) -> anyhow::Result<()> {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, ITEM).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request)
}

#[test]
fn item_has_value_and_text() {
    let item = DropdownItem::new(7, "Apple");
    assert_eq!(*item.value(), 7);
    assert_eq!(item.text(), "Apple");
    assert!(!item.is_in_popup());
    assert_eq!(item.search_text(), Some("Apple"));
}

#[test]
fn item_outside_popup_builds_text_in_single_line() {
    let item = DropdownItem::new(7, "Apple");
    let children = built_children(&item);
    assert_eq!(children.len(), 1);
    let text = children.get(&"text".into()).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "Apple");
    assert!(!text.is_multiline());
    assert_eq!(text.wrap(), Wrap::None);

    let children = built_children(&item.with_in_popup(true));
    let text = children.get(&"text".into()).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "Apple");
    assert!(text.is_multiline());
}

#[test]
fn item_outside_popup_ignores_input() {
    assert!(!DropdownItem::new(7, "Apple").is_focusable());
    let mut app = test_app_with_font(Host::default());
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    click(&mut app);
    assert_eq!(app.ui().focused_widget(window), None);
    for named in [NamedKey::Enter, NamedKey::ArrowDown, NamedKey::Escape] {
        assert!(!key(&mut app, named), "{named:?}");
    }
    assert!(log(&app).is_empty());
}

#[test]
fn item_in_popup_is_menu_item() {
    assert!(
        DropdownItem::new(7, "Apple")
            .with_in_popup(true)
            .is_focusable()
    );
    let mut app = test_app_with_font(Host::in_popup());
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    click(&mut app);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ITEM)));
    assert_eq!(log(&app), ["current ()", "triggered ()"]);
    assert!(key(&mut app, NamedKey::Enter));
    assert!(key(&mut app, NamedKey::ArrowDown));
    assert_eq!(
        log(&app),
        ["current ()", "triggered ()", "triggered ()", "next ()"]
    );
}

#[test]
fn item_outside_popup_has_no_accessibility_node() {
    let mut app = test_app_with_font(Host::default());
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    assert!(!tree.contains("Apple"), "{tree}");
    assert!(!tree.contains(ITEM), "{tree}");
}

#[traced_test]
#[test]
fn item_in_popup_is_accessibility_menu_item() {
    let mut app = test_app_with_font(Host {
        current: true,
        ..Host::in_popup()
    });
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let line = tree.lines().find(|line| line.starts_with(ITEM)).unwrap();
    assert!(
        line.starts_with(".#0.item: MenuItem label=\"Apple\" bounds=")
            && line.contains(" selected "),
        "{line}"
    );
    accessibility_action(&mut app, accesskit::Action::Click).unwrap();
    assert_eq!(log(&app), ["triggered ()"]);
    accessibility_action(&mut app, accesskit::Action::Expand).unwrap();
    assert!(logs_contain("unsupported action of a menu item: Expand"));
}
