use {
    super::*,
    crate::{
        accessibility::{Accessibility, WidgetWithAccessibility},
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        input::{FocusEvent, FocusReason, KeyEvents, WidgetWithKeyEvents},
        key::{Key, KeyPath},
        style::{Style, Theme, WidgetWithStyle},
        test_widgets::{accessibility_changes, accessibility_tree, keyed, test_app_builder},
        types::PpxSuffix,
        widget::{Build, TypeMismatch, Widget, WidgetArc, WidgetBox, WidgetCommon, update_field},
        widget_ref::DynWidgetRef,
        widgets::{Block, Window},
    },
    derive_more::Debug,
    std::sync::{Arc, Mutex},
    tracing_test::traced_test,
};

/// Sizes of the widgets with these classes.
const SIZES: &str = "
    .a { width: 30px; height: 10px }
    .b { width: 50px; height: 20px }
";

/// Path of the window that is the root widget.
const ROOT: &str = "root";

/// A widget that reports an accessibility node with a label, builds `content`
/// and records what it's asked for.
#[derive(Debug, Clone)]
struct Item {
    label: String,
    content: Children,
    /// Whether the widget reports nodes.
    has_node: bool,
    /// Number of the additional nodes: text runs of the size 5x10 at (0, 10 * index).
    /// The text selection is from the character 1 of the first run
    /// to the character 2 of the last run.
    run_count: u32,
    /// The child that is the key event delegate.
    delegate: Option<Key>,
    /// The widget inside this one that is the accessibility delegate.
    accessibility_delegate: Option<KeyPath>,
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
    /// The sizes that the nodes have been requested for. The nodes are requested
    /// from a widget that cannot be changed, so the sizes are stored outside of it.
    sizes: Arc<Mutex<Vec<Size>>>,
    /// The requested actions.
    requests: Vec<ActionRequest>,
    /// The reasons of receiving the focus.
    focus_reasons: Vec<FocusReason>,
}

impl Item {
    /// How many times the nodes have been requested.
    fn queries(&self) -> u32 {
        self.sizes().len() as u32
    }

    /// The sizes that the nodes have been requested for.
    fn sizes(&self) -> Vec<Size> {
        self.sizes.lock().unwrap().clone()
    }

    fn new(label: &str) -> Self {
        Self {
            label: label.into(),
            content: Children::new(),
            has_node: true,
            run_count: 0,
            delegate: None,
            accessibility_delegate: None,
            key_events: KeyEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
            sizes: Arc::default(),
            requests: Vec::new(),
            focus_reasons: Vec::new(),
        }
    }

    fn with_child(mut self, widget: WidgetArc) -> Self {
        self.content.add(widget).unwrap();
        self
    }

    fn without_node(mut self) -> Self {
        self.has_node = false;
        self
    }

    fn with_runs(mut self, run_count: u32) -> Self {
        self.run_count = run_count;
        self
    }

    fn with_accessibility_delegate(mut self, path: &str) -> Self {
        self.accessibility_delegate = Some(path.parse().unwrap());
        self
    }

    fn with_delegate(mut self, key: &'static str) -> Self {
        self.delegate = Some(key.into());
        self
    }
}

impl Build for Item {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.content.clone().into())
    }
}

impl Widget for Item {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            label,
            content,
            has_node,
            run_count,
            delegate,
            accessibility_delegate,
            key_events,
            style,
            accessibility,
            common,
            sizes: _,
            requests: _,
            focus_reasons: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.label, label);
        flags |= self.content.update(content);
        flags |= update_field(&mut self.has_node, has_node);
        flags |= update_field(&mut self.run_count, run_count);
        flags |= update_field(&mut self.delegate, delegate);
        flags |= update_field(&mut self.accessibility_delegate, accessibility_delegate);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_key_events_mut(&mut self) -> Option<&mut dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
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

impl AsRef<KeyEvents> for Item {
    fn as_ref(&self) -> &KeyEvents {
        &self.key_events
    }
}

impl AsMut<KeyEvents> for Item {
    fn as_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl WidgetWithKeyEvents for Item {
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        if let FocusEvent::In(reason) = event.data() {
            self.focus_reasons.push(*reason);
        }
        Ok(())
    }

    fn is_focusable_by_default(&self) -> bool {
        false
    }

    fn key_event_delegate(&self) -> Option<KeyPath> {
        let delegate = self.delegate.clone()?;
        Some(KeyPath::root().child(delegate))
    }
}

impl AsRef<Style> for Item {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Item {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Item {}

impl AsRef<Accessibility> for Item {
    fn as_ref(&self) -> &Accessibility {
        &self.accessibility
    }
}

impl AsMut<Accessibility> for Item {
    fn as_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }
}

impl WidgetWithAccessibility for Item {
    fn accessibility_nodes(
        &self,
        event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        self.sizes.lock().unwrap().push(event.data().size);
        if !self.has_node {
            return Ok(None);
        }
        let mut node = Node::new(Role::Group);
        node.set_label(self.label.as_str());
        node.add_action(Action::Click);
        let mut nodes = AccessibilityNodes::new(node);
        for index in 0..self.run_count {
            let mut run = Node::new(Role::TextRun);
            let top = f64::from(index) * 10.0;
            run.set_bounds(accesskit::Rect {
                x0: 0.0,
                y0: top,
                x1: 5.0,
                y1: top + 10.0,
            });
            nodes = nodes.with_child(NodeKey(index), run)?;
        }
        if let Some(last) = self.run_count.checked_sub(1) {
            nodes = nodes.with_text_selection(TextSelection {
                anchor: TextPosition {
                    node: NodeKey(0),
                    character_index: 1,
                },
                focus: TextPosition {
                    node: NodeKey(last),
                    character_index: 2,
                },
            });
        }
        Ok(Some(nodes))
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        self.accessibility_delegate.clone()
    }

    /// Records the request. A click adds `!` to the label.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.into_data();
        if request.action == Action::Click {
            self.label.push('!');
        }
        self.requests.push(request);
        Ok(())
    }
}

/// Creates an application without a theme, with `SIZES` and the specified stylesheet.
fn app(root: impl Widget, css: &str) -> App {
    test_app_builder(root)
        .with_theme(Theme::empty())
        .with_css(SIZES)
        .unwrap()
        .with_css(css)
        .unwrap()
        .build()
        .unwrap()
}

fn window(children: Vec<(&'static str, WidgetArc)>) -> Window {
    let mut window = Window::new("window");
    for (key, child) in children {
        window = window.with_child(keyed(key, child)).unwrap();
    }
    window
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Block {
    Block::new()
        .with_children(children.into_iter().map(|(key, child)| keyed(key, child)))
        .unwrap()
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, path: &str) -> WidgetId {
    app.ui().find(&path.parse().unwrap()).unwrap()
}

fn item<'a>(app: &'a App, path: &str) -> &'a Item {
    let widget = app.ui().widget(id(app, path)).unwrap();
    widget.downcast_ref().unwrap()
}

/// Requests the accessibility tree of the window at `path` and returns it.
fn tree(app: &mut App, window: &str) -> String {
    accessibility_tree(app, &path(window))
}

/// Returns what has changed in the accessibility tree of the window at `path`.
fn changes(app: &mut App, window: &str) -> String {
    accessibility_changes(app, &path(window))
}

/// Changes the `Item` at `path` and brings the application up to date.
fn change(app: &mut App, path: &str, change: impl FnOnce(&mut Item)) {
    let id = id(app, path);
    let widget = app.ui_mut().widget_mut(id).unwrap();
    change(widget.downcast_mut().unwrap());
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, id).unwrap();
    app.process_events().unwrap();
}

/// A request of an action for the primary node of the widget at `path`.
fn request(app: &App, path: &str, action: Action) -> accesskit::ActionRequest {
    accesskit::ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: primary_node_id(id(app, path)),
        data: None,
    }
}

/// The id of the additional node with this number (see `accessibility_dump`).
fn additional_node(number: u64) -> NodeId {
    NodeId(ADDITIONAL_NODE_BIT | number)
}

/// A window with the items `a` and `g.b`, where `g` is a `Block`.
fn two_items() -> Window {
    let b = Item::new("B").with_class("b").arc();
    window(vec![
        ("a", Item::new("A").with_class("a").arc()),
        ("g", layout(vec![("b", b)]).arc()),
    ])
}

const TWO_ITEMS_TREE: &str = "\
    tree root=root\n\
    root: Window label=\"window\" children=[.a, .g.b]\n\
    .a: Group label=\"A\" bounds=0,0 30x10 actions=[Click]\n\
    .g.b: Group label=\"B\" bounds=0,10 50x20 actions=[Click]\n\
    focus=root\n";

// Activation.

#[test]
fn nothing_is_collected_until_the_tree_is_requested() {
    let mut app = app(two_items(), "");
    change(&mut app, ".a", |item| item.label = "A2".into());
    assert!(!app.ui().is_accessibility_active(id(&app, ROOT)));
    assert_eq!(changes(&mut app, ROOT), "");
    assert_eq!(item(&app, ".a").queries(), 0);
    assert_eq!(item(&app, ".g.b").queries(), 0);
}

#[test]
fn requested_tree_is_returned_as_a_whole() {
    let mut app = app(two_items(), "");
    assert_eq!(tree(&mut app, ROOT), TWO_ITEMS_TREE);
    assert!(app.ui().is_accessibility_active(id(&app, ROOT)));
    assert_eq!(item(&app, ".a").queries(), 1);
    assert_eq!(item(&app, ".a").sizes(), [Size::new(30.ppx(), 10.ppx())]);
}

#[test]
fn nothing_is_returned_when_nothing_has_changed() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    assert_eq!(changes(&mut app, ROOT), "");
    app.process_events().unwrap();
    assert_eq!(changes(&mut app, ROOT), "");
    assert_eq!(item(&app, ".a").queries(), 1);
}

#[test]
fn deactivation_forgets_the_tree() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    let root = id(&app, ROOT);
    app.set_accessibility_active(root, false).unwrap();
    assert!(!app.ui().is_accessibility_active(root));
    change(&mut app, ".a", |item| item.label = "A2".into());
    assert_eq!(changes(&mut app, ROOT), "");
    assert_eq!(item(&app, ".a").queries(), 1);

    // The tree that is requested again is returned as a whole.
    assert_eq!(
        tree(&mut app, ROOT),
        TWO_ITEMS_TREE.replace("label=\"A\"", "label=\"A2\"")
    );
    // The same is done for a tree that is already requested.
    assert_eq!(
        tree(&mut app, ROOT),
        TWO_ITEMS_TREE.replace("label=\"A\"", "label=\"A2\"")
    );
}

#[test]
fn only_a_window_has_a_tree() {
    let mut app = app(two_items(), "");
    let a = id(&app, ".a");
    assert!(app.set_accessibility_active(a, true).is_err());
    assert!(!app.ui().is_accessibility_active(a));
    assert!(app.accessibility_update(a).is_none());
}

#[test]
fn tree_of_a_removed_window_is_forgotten() {
    let inner = window(vec![("b", Item::new("B").arc())]);
    let mut app = app(
        window(vec![(
            "p",
            Item::new("P").with_child(inner.with_key("n").arc()).arc(),
        )]),
        "",
    );
    tree(&mut app, ".p.n");
    let inner = id(&app, ".p.n");
    change(&mut app, ".p", |item| item.content = Children::new());
    assert!(!app.ui().is_accessibility_active(inner));
}

// Structure.

#[test]
fn widget_without_a_node_is_skipped() {
    let c = Item::new("C").with_class("a").arc();
    let p = Item::new("P").without_node().with_child(keyed("c", c));
    let mut app = app(window(vec![("p", p.arc())]), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.p.c]\n\
         .p.c: Group label=\"C\" bounds=0,0 30x10 actions=[Click]\n\
         focus=root\n"
    );

    // The node of the widget inside it is the same, so it's not returned again.
    change(&mut app, ".p", |item| item.has_node = true);
    assert_eq!(
        changes(&mut app, ROOT),
        "root: Window label=\"window\" children=[.p]\n\
         .p: Group label=\"P\" bounds=0,0 30x10 actions=[Click] children=[.p.c]\n\
         focus=root\n"
    );
    assert_eq!(item(&app, ".p.c").queries(), 1);
}

#[test]
fn widget_with_accessibility_turned_off_is_not_asked() {
    let c = Item::new("C").with_class("a").arc();
    let p = Item::new("P")
        .with_accessibility_enabled(false)
        .with_child(keyed("c", c));
    let mut app = app(window(vec![("p", p.arc())]), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.p.c]\n\
         .p.c: Group label=\"C\" bounds=0,0 30x10 actions=[Click]\n\
         focus=root\n"
    );
    assert_eq!(item(&app, ".p").queries(), 0);
}

#[test]
fn window_without_a_node_has_an_empty_root() {
    let a = Item::new("A").with_class("a").arc();
    let window = window(vec![("a", a)]).with_accessibility_enabled(false);
    let mut app = app(window, "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window children=[.a]\n\
         .a: Group label=\"A\" bounds=0,0 30x10 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn nested_window_has_its_own_tree() {
    let inner = window(vec![("b", Item::new("B").with_class("b").arc())]);
    let outer = window(vec![
        ("a", Item::new("A").with_class("a").arc()),
        ("n", inner.arc()),
    ]);
    let mut app = app(outer, "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.a]\n\
         .a: Group label=\"A\" bounds=0,0 30x10 actions=[Click]\n\
         focus=root\n"
    );
    assert_eq!(item(&app, ".n.b").queries(), 0);
    assert_eq!(
        tree(&mut app, ".n"),
        "tree root=.n\n\
         .n: Window label=\"window\" children=[.n.b]\n\
         .n.b: Group label=\"B\" bounds=0,0 50x20 actions=[Click]\n\
         focus=.n\n"
    );

    change(&mut app, ".n.b", |item| item.label = "B2".into());
    assert_eq!(changes(&mut app, ROOT), "");
    assert_eq!(
        changes(&mut app, ".n"),
        ".n.b: Group label=\"B2\" bounds=0,0 50x20 actions=[Click]\n\
         focus=.n\n"
    );
}

// Changes.

#[test]
fn only_changed_nodes_are_returned() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    change(&mut app, ".g.b", |item| item.label = "B2".into());
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B2\" bounds=0,10 50x20 actions=[Click]\n\
         focus=root\n"
    );
    assert_eq!(item(&app, ".a").queries(), 1);
    assert_eq!(item(&app, ".g.b").queries(), 2);
    assert_eq!(changes(&mut app, ROOT), "");
}

#[test]
fn added_and_removed_widgets_change_the_children() {
    let mut app = app(window(vec![("p", Item::new("P").arc())]), "");
    tree(&mut app, ROOT);
    change(&mut app, ".p", |item| {
        let x = Item::new("X").with_class("a").arc();
        item.content.add(keyed("x", x)).unwrap();
    });
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"P\" bounds=0,0 30x10 actions=[Click] children=[.p.x]\n\
         .p.x: Group label=\"X\" bounds=0,0 30x10 actions=[Click]\n\
         focus=root\n"
    );

    change(&mut app, ".p", |item| item.content = Children::new());
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"P\" bounds=0,0 0x0 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn nodes_follow_the_order_of_sorting_keys() {
    // The items are at the same place, so moving them doesn't change the layout.
    // They are cut off by `p`, which has no size.
    let css = ".over { position: absolute; left: 0px; top: 0px; width: 10px; height: 10px }";
    let content = |x: Option<i32>, y: Option<i32>| {
        let item = |label: &str, sorting_key: Option<i32>| {
            let mut item = Item::new(label).with_class("over");
            item.common_mut()
                .set_sorting_key(sorting_key.map(Key::from));
            item.arc()
        };
        let mut content = Children::new();
        content.add(keyed("x", item("X", x))).unwrap();
        content.add(keyed("y", item("Y", y))).unwrap();
        content
    };
    let mut p = Item::new("P");
    p.content = content(Some(2), Some(1));
    let mut app = app(window(vec![("p", p.arc())]), css);
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.p]\n\
         .p: Group label=\"P\" bounds=0,0 0x0 actions=[Click] children=[.p.y, .p.x]\n\
         .p.y: Group label=\"Y\" bounds=0,0 10x10 hidden actions=[Click]\n\
         .p.x: Group label=\"X\" bounds=0,0 10x10 hidden actions=[Click]\n\
         focus=root\n"
    );

    // The children are replaced without modifying `p`, as it happens when a widget
    // is built again because its geometry has changed.
    let reconcile = |app: &mut App, content: Children| {
        let p = id(app, ".p");
        let (ui, system) = app.ui_and_system_mut();
        ui.reconcile_built(system, p, &content.into()).unwrap();
        app.process_events().unwrap();
    };
    reconcile(&mut app, content(None, Some(1)));
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"P\" bounds=0,0 0x0 actions=[Click] children=[.p.x, .p.y]\n\
         focus=root\n"
    );
    // The same sorting keys.
    reconcile(&mut app, content(None, Some(1)));
    assert_eq!(changes(&mut app, ROOT), "");

    // Without sorting keys, the nodes are in the order in which the widgets are added.
    let mut reversed = Children::new();
    reversed
        .add(keyed("y", Item::new("Y").with_class("over").arc()))
        .unwrap();
    reversed
        .add(keyed("x", Item::new("X").with_class("over").arc()))
        .unwrap();
    reconcile(&mut app, reversed.clone());
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"P\" bounds=0,0 0x0 actions=[Click] children=[.p.y, .p.x]\n\
         focus=root\n"
    );
    // A new widget doesn't move the others.
    reversed
        .add(keyed("a", Item::new("A").with_class("over").arc()))
        .unwrap();
    reconcile(&mut app, reversed);
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"P\" bounds=0,0 0x0 actions=[Click] children=[.p.y, .p.x, .p.a]\n\
         .p.a: Group label=\"A\" bounds=0,0 10x10 hidden actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn turning_accessibility_off_removes_the_node() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    change(&mut app, ".a", |item| item.accessibility.set_enabled(false));
    assert_eq!(
        changes(&mut app, ROOT),
        "root: Window label=\"window\" children=[.g.b]\n\
         focus=root\n"
    );
}

#[test]
fn disabled_widget_has_a_disabled_node() {
    let a = Item::new("A").with_class("a").with_enabled(false).arc();
    let mut app = app(window(vec![("a", a)]), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.a]\n\
         .a: Group label=\"A\" bounds=0,0 30x10 disabled actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn widget_that_is_entirely_cut_off_has_a_hidden_node() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    // Only the first item fits into the window, and a part of the second one.
    let root = id(&app, ROOT);
    app.resized(root, Some(Size::new(50.ppx(), 15.ppx())))
        .unwrap();
    assert_eq!(changes(&mut app, ROOT), "");

    // The second item is not shown at all.
    app.resized(root, Some(Size::new(50.ppx(), 10.ppx())))
        .unwrap();
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B\" bounds=0,10 50x20 hidden actions=[Click]\n\
         focus=root\n"
    );

    app.resized(root, Some(Size::new(50.ppx(), 30.ppx())))
        .unwrap();
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B\" bounds=0,10 50x20 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn hidden_widget_has_no_node() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    app.system_mut().add_css(".a { display: none }").unwrap();
    app.process_events().unwrap();
    assert_eq!(
        changes(&mut app, ROOT),
        "root: Window label=\"window\" children=[.g.b]\n\
         .g.b: Group label=\"B\" bounds=0,0 50x20 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn bounds_follow_the_layout() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    app.system_mut().add_css(".a { height: 25px }").unwrap();
    app.process_events().unwrap();
    // The window has another size too, but its node has no bounds.
    assert_eq!(
        changes(&mut app, ROOT),
        ".a: Group label=\"A\" bounds=0,0 30x25 actions=[Click]\n\
         .g.b: Group label=\"B\" bounds=0,25 50x20 actions=[Click]\n\
         focus=root\n"
    );
    // The widget is asked again for its new size.
    let a = item(&app, ".a");
    let sizes = a.sizes();
    assert_eq!(a.queries(), sizes.len() as u32);
    assert_eq!(sizes.first(), Some(&Size::new(30.ppx(), 10.ppx())));
}

// Additional nodes.

#[test]
fn additional_nodes_are_the_first_children() {
    let c = Item::new("C").with_class("a").arc();
    let a = Item::new("A").with_runs(2).with_child(keyed("c", c));
    let b = Item::new("B").with_class("b").arc();
    let mut app = app(window(vec![("b", b), ("p", a.arc())]), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.b, .p]\n\
         .b: Group label=\"B\" bounds=0,0 50x20 actions=[Click]\n\
         .p: Group label=\"A\" bounds=0,20 30x10 actions=[Click] selection=+1:1..+2:2 \
         children=[+1, +2, .p.c]\n\
         +1: TextRun bounds=0,20 5x10\n\
         +2: TextRun bounds=0,30 5x10\n\
         .p.c: Group label=\"C\" bounds=0,20 30x10 actions=[Click]\n\
         focus=root\n"
    );

    // The nodes keep their ids while the widget reports them.
    change(&mut app, ".p", |item| item.run_count = 3);
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"A\" bounds=0,20 30x10 actions=[Click] selection=+1:1..+3:2 \
         children=[+1, +2, +3, .p.c]\n\
         +3: TextRun bounds=0,40 5x10\n\
         focus=root\n"
    );
    change(&mut app, ".p", |item| item.run_count = 1);
    assert_eq!(
        changes(&mut app, ROOT),
        ".p: Group label=\"A\" bounds=0,20 30x10 actions=[Click] selection=+1:1..+1:2 \
         children=[+1, .p.c]\n\
         focus=root\n"
    );
}

// Delegates.

/// A window with the item `b`, and the item `p` without a node that is bigger than
/// the item `c` with two text runs inside it.
fn item_with_delegate() -> Window {
    let c = Item::new("C").with_class("a").with_runs(2).arc();
    let p = Item::new("P")
        .without_node()
        .with_class("big")
        .with_accessibility_delegate(".c")
        .with_child(keyed("c", c));
    window(vec![
        ("b", Item::new("B").with_class("b").arc()),
        ("p", p.arc()),
    ])
}

/// The style of the widget that names a delegate.
const BIG: &str = ".big { padding: 5px }";

#[test]
fn delegate_has_the_bounds_of_its_owner() {
    let mut app = app(item_with_delegate(), BIG);
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.b, .p.c]\n\
         .b: Group label=\"B\" bounds=0,0 50x20 actions=[Click]\n\
         .p.c: Group label=\"C\" bounds=0,20 40x20 actions=[Click] selection=+1:1..+2:2 \
         children=[+1, +2]\n\
         +1: TextRun bounds=5,25 5x10\n\
         +2: TextRun bounds=5,35 5x10\n\
         focus=root\n"
    );
    // The delegate is asked for its own size, and it receives the actions.
    assert_eq!(item(&app, ".p.c").sizes(), [Size::new(30.ppx(), 10.ppx())]);
    let action = request(&app, ".p.c", Action::Click);
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(item(&app, ".p.c").requests.len(), 1);
    assert_eq!(item(&app, ".p").requests, []);
}

#[test]
fn bounds_of_delegate_follow_its_owner() {
    let mut app = app(item_with_delegate(), BIG);
    tree(&mut app, ROOT);
    app.system_mut().add_css(".big { padding: 10px }").unwrap();
    app.process_events().unwrap();
    assert_eq!(
        changes(&mut app, ROOT),
        ".p.c: Group label=\"C\" bounds=0,20 50x30 actions=[Click] selection=+1:1..+2:2 \
         children=[+1, +2]\n\
         +1: TextRun bounds=10,30 5x10\n\
         +2: TextRun bounds=10,40 5x10\n\
         focus=root\n"
    );

    // Without the delegate, the widget has its own bounds.
    change(&mut app, ".p", |item| item.accessibility_delegate = None);
    assert_eq!(
        changes(&mut app, ROOT),
        ".p.c: Group label=\"C\" bounds=10,30 30x10 actions=[Click] selection=+1:1..+2:2 \
         children=[+1, +2]\n\
         focus=root\n"
    );
}

#[test]
fn owner_with_a_node_keeps_its_bounds() {
    let mut app = app(item_with_delegate(), BIG);
    tree(&mut app, ROOT);
    change(&mut app, ".p", |item| item.has_node = true);
    assert_eq!(
        changes(&mut app, ROOT),
        "root: Window label=\"window\" children=[.b, .p]\n\
         .p: Group label=\"P\" bounds=0,20 40x20 actions=[Click] children=[.p.c]\n\
         focus=root\n"
    );
}

#[test]
fn delegate_of_a_delegate_has_the_bounds_of_the_first_owner() {
    let d = Item::new("D").with_class("a").arc();
    let c = Item::new("C")
        .without_node()
        .with_class("big")
        .with_accessibility_delegate(".d")
        .with_child(keyed("d", d));
    let p = Item::new("P")
        .without_node()
        .with_class("big")
        .with_accessibility_delegate(".c")
        .with_child(c.with_key("c").arc());
    let mut app = app(window(vec![("p", p.arc())]), BIG);
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.p.c.d]\n\
         .p.c.d: Group label=\"D\" bounds=0,0 50x30 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn delegate_of_a_widget_with_accessibility_turned_off_is_not_used() {
    let mut app = app(item_with_delegate(), BIG);
    tree(&mut app, ROOT);
    change(&mut app, ".p", |item| item.accessibility.set_enabled(false));
    let changes = changes(&mut app, ROOT);
    assert!(
        changes.starts_with(".p.c: Group label=\"C\" bounds=5,25 30x10 "),
        "{changes}"
    );
}

#[traced_test]
#[test]
fn delegate_that_is_not_inside_the_widget_is_ignored() {
    let mut app = app(item_with_delegate(), BIG);
    change(&mut app, ".p", |item| {
        item.accessibility_delegate = Some("root".parse().unwrap());
    });
    let tree = tree(&mut app, ROOT);
    assert!(
        tree.contains(".p.c: Group label=\"C\" bounds=5,25 30x10 "),
        "{tree}"
    );
    assert!(logs_contain(
        "accessibility delegate of the widget is the widget itself"
    ));

    change(&mut app, ".p", |item| {
        item.accessibility_delegate = Some(".x".parse().unwrap());
    });
    assert_eq!(changes(&mut app, ROOT), "");
    assert!(logs_contain(
        "accessibility delegate `.x` is not a descendant of the widget"
    ));
}

// Focus.

/// A window with the focusable items `a` and `b`, and a focusable item `p` without a node
/// whose key event delegate is its child `c`.
fn focusable_items() -> Window {
    let c = Item::new("C").arc();
    let p = Item::new("P")
        .without_node()
        .with_focusable(true)
        .with_delegate("c")
        .with_child(keyed("c", c));
    window(vec![
        ("a", Item::new("A").with_focusable(true).arc()),
        ("b", Item::new("B").with_focusable(true).arc()),
        ("p", p.arc()),
    ])
}

#[test]
fn focused_node_follows_the_keyboard_focus() {
    let mut app = app(focusable_items(), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.a, .b, .p.c]\n\
         .a: Group label=\"A\" bounds=0,0 0x0 actions=[Focus, Click]\n\
         .b: Group label=\"B\" bounds=0,0 0x0 actions=[Focus, Click]\n\
         .p.c: Group label=\"C\" bounds=0,0 0x0 actions=[Focus, Click]\n\
         focus=.a\n"
    );

    app.set_focus(id(&app, ".b"), FocusReason::Mouse).unwrap();
    assert_eq!(changes(&mut app, ROOT), "focus=.b\n");
    // The node of the first of the widgets that have the focus.
    app.set_focus(id(&app, ".p"), FocusReason::Mouse).unwrap();
    assert_eq!(changes(&mut app, ROOT), "focus=.p.c\n");
    assert_eq!(changes(&mut app, ROOT), "");
}

#[test]
fn focus_action_gives_the_keyboard_focus() {
    let mut app = app(focusable_items(), "");
    tree(&mut app, ROOT);
    let action = request(&app, ".b", Action::Focus);
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(
        app.ui().focused_widget(id(&app, ROOT)),
        Some(id(&app, ".b"))
    );
    assert_eq!(item(&app, ".b").focus_reasons, [FocusReason::Accessibility]);
    // The widget doesn't receive the request.
    assert_eq!(item(&app, ".b").requests, []);
    assert_eq!(changes(&mut app, ROOT), "focus=.b\n");

    // The widget that a key event delegate works for receives the focus.
    let action = request(&app, ".p.c", Action::Focus);
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(
        app.ui().focused_widget(id(&app, ROOT)),
        Some(id(&app, ".p"))
    );
}

#[traced_test]
#[test]
fn focus_action_for_a_widget_that_cannot_receive_focus_is_ignored() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    let action = request(&app, ".a", Action::Focus);
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(app.ui().focused_widget(id(&app, ROOT)), None);
    assert!(logs_contain(
        "focus is requested for a widget that cannot receive it"
    ));
}

// Actions.

#[test]
fn action_is_passed_to_the_widget() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    let action = request(&app, ".g.b", Action::Click);
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(
        item(&app, ".g.b").requests,
        [ActionRequest {
            action: Action::Click,
            target: None,
            data: None,
        }]
    );
    assert_eq!(item(&app, ".a").requests, []);
    // The widget has changed, so it's asked for its nodes again.
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B!\" bounds=0,10 50x20 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn action_data_is_passed_to_the_widget() {
    let mut app = app(two_items(), "");
    tree(&mut app, ROOT);
    let data = accesskit::ActionData::Value("text".into());
    let mut action = request(&app, ".a", Action::SetValue);
    action.data = Some(data.clone());
    app.accessibility_action(id(&app, ROOT), action).unwrap();
    assert_eq!(
        item(&app, ".a").requests,
        [ActionRequest {
            action: Action::SetValue,
            target: None,
            data: Some(ActionData::Other(data)),
        }]
    );
}

#[test]
fn action_for_an_additional_node_names_the_node() {
    let a = Item::new("A").with_runs(2).arc();
    let b = Item::new("B").with_runs(1).arc();
    let mut app = app(window(vec![("a", a), ("b", b)]), "");
    tree(&mut app, ROOT);
    let root = id(&app, ROOT);
    let mut action = request(&app, ".a", Action::SetTextSelection);
    action.target_node = additional_node(2);
    let position = |node, character_index| accesskit::TextPosition {
        node,
        character_index,
    };
    action.data = Some(accesskit::ActionData::SetTextSelection(
        accesskit::TextSelection {
            anchor: position(additional_node(2), 4),
            focus: position(additional_node(1), 3),
        },
    ));
    app.accessibility_action(root, action.clone()).unwrap();
    assert_eq!(
        item(&app, ".a").requests,
        [ActionRequest {
            action: Action::SetTextSelection,
            target: Some(NodeKey(1)),
            data: Some(ActionData::SetTextSelection(TextSelection {
                anchor: TextPosition {
                    node: NodeKey(1),
                    character_index: 4,
                },
                focus: TextPosition {
                    node: NodeKey(0),
                    character_index: 3,
                },
            })),
        }]
    );

    // A selection with a node of another widget is not passed on.
    action.data = Some(accesskit::ActionData::SetTextSelection(
        accesskit::TextSelection {
            anchor: position(additional_node(1), 0),
            focus: position(additional_node(3), 0),
        },
    ));
    app.accessibility_action(root, action).unwrap();
    assert_eq!(item(&app, ".a").requests.len(), 1);
    assert_eq!(item(&app, ".b").requests, []);
}

#[traced_test]
#[test]
fn action_that_cannot_be_fulfilled_is_ignored() {
    let a = Item::new("A").arc();
    let b = Item::new("B").with_enabled(false).arc();
    let c = Item::new("C").without_node().arc();
    let mut app = app(window(vec![("a", a), ("b", b), ("c", c)]), "");
    let root = id(&app, ROOT);

    // The tree is not requested.
    let action = request(&app, ".a", Action::Click);
    app.accessibility_action(root, action.clone()).unwrap();
    assert!(logs_contain("window without an accessibility tree"));
    tree(&mut app, ROOT);

    // The widget is disabled.
    let disabled = request(&app, ".b", Action::Click);
    app.accessibility_action(root, disabled).unwrap();
    assert!(logs_contain("accessibility action for a disabled widget"));
    assert_eq!(item(&app, ".b").requests, []);

    // The widget has no node, and there is no such node at all.
    let without_node = request(&app, ".c", Action::Click);
    app.accessibility_action(root, without_node).unwrap();
    let mut unknown = action.clone();
    unknown.target_node = NodeId(1000);
    app.accessibility_action(root, unknown).unwrap();
    let mut unknown = action.clone();
    unknown.target_node = additional_node(1000);
    app.accessibility_action(root, unknown).unwrap();
    assert!(logs_contain("accessibility action for an unknown node"));
    assert_eq!(item(&app, ".c").requests, []);

    // The window is not a window.
    assert!(app.accessibility_action(id(&app, ".a"), action).is_err());
    assert_eq!(item(&app, ".a").requests, []);
}

// Labels.

/// A window with the items `a` and `g.b`, where the reference is attached to `a`.
fn label_and_item(label: DynWidgetRef) -> Window {
    let a = Item::new("A").with_class("a").with_dyn_ref(label);
    let b = Item::new("B").with_class("b").arc();
    window(vec![("a", a.arc()), ("g", layout(vec![("b", b)]).arc())])
}

#[test]
fn link_change_updates_only_the_labelled_node() {
    let label = DynWidgetRef::new();
    let mut app = app(label_and_item(label), "");
    // A label that describes nothing is an ordinary node.
    assert_eq!(tree(&mut app, ROOT), TWO_ITEMS_TREE);

    change(&mut app, ".g.b", |item| {
        item.accessibility.add_labelled_by(label);
    });
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B\" labelled_by=[.a] bounds=0,10 50x20 actions=[Click]\n\
         focus=root\n"
    );
    assert_eq!(changes(&mut app, ROOT), "");

    // The other side of the link changes the node too.
    change(&mut app, ".a", |item| {
        item.common = WidgetCommon::default();
        item.common.add_ref(DynWidgetRef::new());
    });
    assert_eq!(
        changes(&mut app, ROOT),
        ".g.b: Group label=\"B\" bounds=0,10 50x20 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn removed_label_clears_labelled_by() {
    let label_ref = DynWidgetRef::new();
    let label = Item::new("L").with_class("a").with_dyn_ref(label_ref);
    let p = Item::new("P").with_child(label.with_key("label").arc());
    let b = Item::new("B").with_class("b").with_labelled_by(label_ref);
    let mut app = app(window(vec![("b", b.arc()), ("p", p.arc())]), "");
    let tree = tree(&mut app, ROOT);
    assert!(tree.contains(".b: Group label=\"B\" labelled_by=[.p.label] bounds="));

    change(&mut app, ".p", |item| item.content = Children::new());
    let changes = changes(&mut app, ROOT);
    assert!(changes.contains(".b: Group label=\"B\" bounds="));
    assert!(!changes.contains("labelled_by"));
}

#[test]
fn multiple_labels_are_reported_in_the_order_of_their_references() {
    let (first, second) = (DynWidgetRef::new(), DynWidgetRef::new());
    let b = Item::new("B")
        .with_class("b")
        .with_labelled_by(second)
        .with_labelled_by(first);
    let children = vec![
        ("b", b.arc()),
        (
            "l1",
            Item::new("L1").with_class("a").with_dyn_ref(first).arc(),
        ),
        (
            "l2",
            Item::new("L2").with_class("a").with_dyn_ref(second).arc(),
        ),
    ];
    let mut app = app(window(children), "");
    let tree = tree(&mut app, ROOT);
    assert!(tree.contains(".b: Group label=\"B\" labelled_by=[.l2, .l1] bounds="));
}

#[test]
fn label_of_owner_is_reported_by_its_delegate() {
    let label_ref = DynWidgetRef::new();
    // The label and the labelled widget have no nodes: their delegates describe them.
    let labelled = Item::new("P")
        .without_node()
        .with_accessibility_delegate(".c")
        .with_child(Item::new("C").with_class("a").with_key("c").arc())
        .with_labelled_by(label_ref);
    let label = Item::new("L")
        .without_node()
        .with_accessibility_delegate(".t")
        .with_child(Item::new("T").with_class("b").with_key("t").arc())
        .with_dyn_ref(label_ref);
    let mut app = app(window(vec![("l", label.arc()), ("p", labelled.arc())]), "");
    assert_eq!(
        tree(&mut app, ROOT),
        "tree root=root\n\
         root: Window label=\"window\" children=[.l.t, .p.c]\n\
         .l.t: Group label=\"T\" bounds=0,0 50x20 actions=[Click]\n\
         .p.c: Group label=\"C\" labelled_by=[.l.t] bounds=0,20 30x10 actions=[Click]\n\
         focus=root\n"
    );
}

#[test]
fn label_without_a_node_is_not_referenced() {
    let label_ref = DynWidgetRef::new();
    let label = |label: Item| label.with_class("a").with_dyn_ref(label_ref).arc();
    let mut off = Item::new("Off");
    off.accessibility.set_enabled(false);
    // A widget is not a label of itself.
    let both = Item::new("B")
        .with_class("b")
        .with_labelled_by(label_ref)
        .with_dyn_ref(label_ref);
    let children = vec![
        ("b", both.arc()),
        ("hidden", label(Item::new("Hidden").with_class("hidden"))),
        ("none", label(Item::new("None").without_node())),
        ("off", label(off)),
    ];
    let mut app = app(window(children), ".hidden { display: none }");
    let tree = tree(&mut app, ROOT);
    assert!(tree.contains(".b: Group label=\"B\" bounds="));
    assert!(!tree.contains("labelled_by"));
}

/// The root widget: builds a window with an `Item`, registers before and after
/// handlers for its action requests and records the actions they receive in `log`.
#[derive(Debug, Clone, Default, Widget)]
struct Watcher {
    /// Whether the before handler consumes the requests.
    consume: bool,
    log: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Watcher {
    fn before_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<bool> {
        self.log.push(format!("before {:?}", event.data().action));
        Ok(self.consume)
    }

    fn after_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        self.log.push(format!("after {:?}", event.data().action));
        Ok(())
    }
}

impl Build for Watcher {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let item = Item::new("a")
            .before_action_request(ctx, Self::before_request)
            .after_action_request(ctx, Self::after_request);
        Ok(window(vec![("a", item.arc())]).arc().into())
    }
}

/// Requests a click on the item of a `Watcher` and returns the log of the watcher.
fn click_watched_item(app: &mut App) -> Vec<String> {
    tree(app, ".#0");
    let action = request(app, ".#0.a", Action::Click);
    app.accessibility_action(id(app, ".#0"), action).unwrap();
    let watcher = app.ui().widget(id(app, ROOT)).unwrap();
    watcher.downcast_ref::<Watcher>().unwrap().log.clone()
}

#[test]
fn before_and_after_handlers_receive_action_requests() {
    let mut app = app(Watcher::default(), "");
    assert_eq!(
        click_watched_item(&mut app),
        ["before Click", "after Click"]
    );
    assert_eq!(item(&app, ".#0.a").requests.len(), 1);
    // Registering the handlers doesn't modify the widget.
    assert_eq!(item(&app, ".#0.a").queries(), 1);
}

#[test]
fn action_request_consumed_by_before_handler_is_not_delivered_to_the_widget() {
    let watcher = Watcher {
        consume: true,
        ..Watcher::default()
    };
    let mut app = app(watcher, "");
    assert_eq!(click_watched_item(&mut app), ["before Click"]);
    assert_eq!(item(&app, ".#0.a").requests, []);
}

// Radio groups. The nodes of the groups in a window are tested with `RadioButton`.

/// Returns the parents of the nodes of a tree: 1 contains 2 and 3, 2 contains 4 and 5,
/// 3 contains 6, and 4 contains 7.
fn node_parents() -> HashMap<NodeId, NodeId> {
    let pairs = [(2, 1), (3, 1), (4, 2), (5, 2), (6, 3), (7, 4)];
    let pairs = pairs.map(|(child, parent)| (NodeId(child), NodeId(parent)));
    pairs.into_iter().collect()
}

#[test]
fn common_ancestor_is_the_closest_node_above_all_members() {
    let parents = node_parents();
    let ancestor = |members: &[u64]| {
        let members: Vec<NodeId> = members.iter().map(|id| NodeId(*id)).collect();
        common_ancestor(&parents, &members).map(|id| id.0)
    };
    assert_eq!(ancestor(&[4, 5]), Some(2));
    assert_eq!(ancestor(&[7, 5]), Some(2));
    assert_eq!(ancestor(&[7, 6]), Some(1));
    assert_eq!(ancestor(&[4, 5, 6]), Some(1));
    // A node is not its own ancestor.
    assert_eq!(ancestor(&[7]), Some(4));
    assert_eq!(ancestor(&[4, 7]), Some(2));
    assert_eq!(ancestor(&[2, 3]), Some(1));
    // The root has no ancestor.
    assert_eq!(ancestor(&[1]), None);
    assert_eq!(ancestor(&[1, 2]), None);
    assert_eq!(ancestor(&[]), None);
}

#[test]
fn other_radio_button_is_found_on_any_level() {
    let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for (child, parent) in node_parents() {
        children.entry(parent).or_default().push(child);
    }
    let radio_buttons = [5, 6, 7];
    let nodes: HashMap<NodeId, Node> = (1..=7)
        .map(|id| {
            let is_radio_button = radio_buttons.contains(&id);
            let role = if is_radio_button {
                Role::RadioButton
            } else {
                Role::Group
            };
            (NodeId(id), Node::new(role))
        })
        .collect();
    let has_other = |roots: &[u64], members: &[u64]| {
        let ids = |ids: &[u64]| ids.iter().map(|id| NodeId(*id)).collect::<Vec<NodeId>>();
        has_other_radio_button(&nodes, &children, &ids(roots), &ids(members))
    };
    assert!(!has_other(&[2], &[5, 7]));
    assert!(has_other(&[2], &[5]));
    assert!(has_other(&[2], &[7]));
    assert!(!has_other(&[4], &[7]));
    assert!(!has_other(&[3], &[6]));
    assert!(has_other(&[2, 3], &[5, 7]));
    assert!(!has_other(&[2, 3], &[5, 6, 7]));
    assert!(has_other(&[1], &[5, 7]));
    // The nodes themselves are checked too.
    assert!(has_other(&[5], &[]));
    assert!(!has_other(&[5], &[5]));
    assert!(has_other(&[4, 5], &[7]));
    assert!(!has_other(&[], &[]));
}

#[test]
fn group_range_covers_children_with_members_and_everything_between() {
    let parents = node_parents();
    let ids = |ids: &[u64]| ids.iter().map(|id| NodeId(*id)).collect::<Vec<NodeId>>();
    let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    children.insert(NodeId(1), ids(&[2, 3]));
    children.insert(NodeId(2), ids(&[4, 5]));
    children.insert(NodeId(3), ids(&[6]));
    children.insert(NodeId(4), ids(&[7]));
    let range = |container: u64, members: &[u64]| {
        group_range(&parents, &children, NodeId(container), &ids(members))
    };
    assert_eq!(range(2, &[4]), Some(0..1));
    assert_eq!(range(2, &[5]), Some(1..2));
    assert_eq!(range(2, &[5, 4]), Some(0..2));
    // A member can be deep inside a child.
    assert_eq!(range(1, &[7]), Some(0..1));
    assert_eq!(range(1, &[6]), Some(1..2));
    assert_eq!(range(1, &[6, 7]), Some(0..2));
    assert_eq!(range(2, &[7, 5]), Some(0..2));
    // A member is not inside the container.
    assert_eq!(range(2, &[6]), None);
    assert_eq!(range(2, &[2]), None);
    assert_eq!(range(2, &[4, 6]), None);
    // The container has no children, or there are no members.
    assert_eq!(range(7, &[7]), None);
    assert_eq!(range(1, &[]), None);
}
