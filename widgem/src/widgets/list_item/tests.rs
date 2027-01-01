use {
    super::*,
    crate::{
        app::App,
        input::KeyboardInput,
        key::KeyPath,
        style::PseudoClasses,
        test_widgets::{
            accessibility_changes, accessibility_tree, built_children, click_at, log_styles,
            test_app_with_font,
        },
        tree::WidgetId,
        widgets::Window,
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{event::ElementState, keyboard::NamedKey},
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the item built by `Host`.
const ITEM: &str = ".#0.item";
/// Path of the text of the item built by `Host`.
const TEXT: &str = ".#0.item.text";

/// Builds a window with an item and remembers its `selection_requested` events.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct Host {
    text: &'static str,
    selected: bool,
    current: bool,
    disabled: bool,
    requests: Vec<ItemSelectionRequest>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            text: "Apple",
            selected: false,
            current: false,
            disabled: false,
            requests: Vec::new(),
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn selection_requested(
        &mut self,
        event: Event<'_, ItemSelectionRequest>,
    ) -> anyhow::Result<()> {
        self.requests.push(event.into_data());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let item = ListItem::new(7_u32, self.text)
            .with_selected(self.selected)
            .with_current(self.current)
            .with_enabled(!self.disabled)
            .on_selection_requested(ctx, Self::selection_requested);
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

fn requests(app: &App) -> Vec<ItemSelectionRequest> {
    let host = app.ui().widget_at::<Host>(&path("root")).unwrap();
    host.requests.clone()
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

fn item(app: &App) -> &ListItem<u32> {
    app.ui().widget_at::<ListItem<u32>>(&path(ITEM)).unwrap()
}

/// Requests an accessibility action for the node of the item.
fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) -> anyhow::Result<()> {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, ITEM).as_u64()),
        data,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request)
}

#[test]
fn item_builds_text_in_single_line() {
    let item = ListItem::new(7, "Apple");
    assert_eq!(*item.data(), 7);
    assert_eq!(item.text(), "Apple");
    assert!(!item.is_selected());
    let children = built_children(&item);
    assert_eq!(children.len(), 1);
    let text = children.get(&"text".into()).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "Apple");
    assert!(!text.is_multiline());
    assert_eq!(text.wrap(), Wrap::None);
}

#[test]
fn shown_text_follows_text() {
    let mut app = test_app_with_font(Host::default());
    change_host(&mut app, |host| host.text = "Pear");
    assert_eq!(item(&app).text(), "Pear");
    assert_eq!(*item(&app).data(), 7);
    let text = app.ui().widget_at::<Text>(&path(TEXT)).unwrap();
    assert_eq!(text.text(), "Pear");
}

#[test]
fn selected_item_has_selected_pseudoclass() {
    let mut app = test_app_with_font(Host::default());
    assert_eq!(item(&app).pseudoclasses(), PseudoClasses::empty());
    let styles = log_styles(app.ui_mut());
    change_host(&mut app, |host| host.selected = true);
    assert!(item(&app).is_selected());
    assert_eq!(item(&app).pseudoclasses(), PseudoClasses::SELECTED);
    // The style is calculated again.
    assert!(styles.take().contains(&id(&app, ITEM)));
    change_host(&mut app, |host| host.selected = false);
    assert_eq!(item(&app).pseudoclasses(), PseudoClasses::empty());
    assert!(styles.take().contains(&id(&app, ITEM)));
}

#[test]
fn item_is_made_current_by_its_parent() {
    let mut app = test_app_with_font(Host::default());
    assert!(!item(&app).common().is_current());
    change_host(&mut app, |host| host.current = true);
    assert!(item(&app).common().is_current());
    // It's not a state of the item itself.
    assert_eq!(item(&app).pseudoclasses(), PseudoClasses::empty());
}

#[test]
fn item_ignores_mouse_and_keys_and_cannot_receive_focus() {
    assert!(!ListItem::new(7, "Apple").is_focusable());
    let mut app = test_app_with_font(Host {
        current: true,
        ..Host::default()
    });
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    click_at(&mut app, &path(ITEM));
    assert_eq!(app.ui().focused_widget(window), None);
    for key in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Enter,
        NamedKey::Space,
    ] {
        let input = KeyboardInput::named(key, ElementState::Pressed);
        assert!(!app.keyboard_input(&path(ITEM), input).unwrap(), "{key:?}");
    }
    assert!(requests(&app).is_empty());
    assert!(!item(&app).is_selected());
}

#[test]
fn item_is_one_accessibility_node() {
    let mut app = test_app_with_font(Host::default());
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, item, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(window.ends_with("children=[.#0.item]"), "{window}");
    // The text has no node.
    assert!(
        item.starts_with(".#0.item: ListBoxOption label=\"Apple\" bounds=")
            && item.ends_with(
                " selectable actions=[Click, Select, AddToSelection, RemoveFromSelection]"
            ),
        "{item}"
    );
    assert_eq!(*focus, "focus=.#0");
}

#[test]
fn accessibility_node_follows_item() {
    let mut app = test_app_with_font(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    change_host(&mut app, |host| host.selected = true);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" selected actions=[Click"), "{changes}");
    change_host(&mut app, |host| host.text = "Pear");
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(".#0.item: ListBoxOption label=\"Pear\""),
        "{changes}"
    );
    change_host(&mut app, |host| host.disabled = true);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" disabled "), "{changes}");
}

#[test]
fn accessibility_actions_emit_selection_requested() {
    let mut app = test_app_with_font(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    for action in [
        accesskit::Action::Click,
        accesskit::Action::Select,
        accesskit::Action::AddToSelection,
        accesskit::Action::RemoveFromSelection,
    ] {
        accessibility_action(&mut app, action, None).unwrap();
    }
    assert_eq!(
        requests(&app),
        [
            ItemSelectionRequest::Replace,
            ItemSelectionRequest::Replace,
            ItemSelectionRequest::Add,
            ItemSelectionRequest::Remove,
        ]
    );
    // The item doesn't select itself.
    assert!(!item(&app).is_selected());
}

#[traced_test]
#[test]
fn unsupported_accessibility_actions_are_rejected() {
    let mut app = test_app_with_font(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, accesskit::Action::Expand, None).unwrap();
    assert!(logs_contain(
        "unsupported action of an item of a list: Expand"
    ));
    let data = accesskit::ActionData::Value("x".into());
    accessibility_action(&mut app, accesskit::Action::Select, Some(data)).unwrap();
    assert!(logs_contain("unexpected data of Select"));
    assert!(requests(&app).is_empty());
}
