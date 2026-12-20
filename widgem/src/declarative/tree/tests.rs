use {
    super::*,
    crate::declarative::{
        event::event_queue,
        style::WidgetWithStyle,
        test_widgets::{
            Label, LifecycleLog, Proxy, TestTree, Tracked, log_events, log_lifecycle, new_tree,
            test_pixmap,
        },
        widgets::{Image, Layout, Text, Window},
    },
    tracing_test::traced_test,
};

fn path(text: &str) -> KeyPath {
    text.parse().unwrap()
}

fn text(tree: &Tree, id: WidgetId) -> &str {
    tree.widget(id)
        .unwrap()
        .downcast_ref::<Text>()
        .unwrap()
        .text()
}

fn texts(tree: &Tree, ids: &[WidgetId]) -> Vec<String> {
    ids.iter().map(|id| text(tree, *id).to_owned()).collect()
}

fn child_keys(tree: &Tree, id: WidgetId) -> Vec<&str> {
    tree.children(id).unwrap().keys().map(Key::as_str).collect()
}

fn child_ids(tree: &Tree, id: WidgetId) -> Vec<WidgetId> {
    tree.children(id).unwrap().values().copied().collect()
}

/// Stores new children in the `Window` widget of the sample tree, as an update
/// from a newly rendered widget would do, and reconciles its child widgets with them.
/// Returns the ids reported by `reconcile_children`.
fn reconcile_window_children(s: &mut Sample, items: Vec<(&str, WidgetArc)>) -> Vec<WidgetId> {
    let mut window = Window::new("window");
    for (key, widget) in items {
        window = window.with_child(key, widget).unwrap();
    }
    let persistent = s.tree.widget_mut(s.window).unwrap();
    persistent.update(&window).unwrap();
    let children = s.tree.reconcile_children(s.window).unwrap();
    children.values().copied().collect()
}

struct Sample {
    tree: TestTree,
    root: WidgetId,
    window: WidgetId,
    title: WidgetId,
    form: WidgetId,
    form_layout: WidgetId,
    name: WidgetId,
}

/// ```text
/// /            Label("root")
/// /@           Window
/// /@.title     Text("title")
/// /@.form      Label("form")
/// /@.form@     Layout
/// /@.form@.name  Text("name")
/// /@.form@.icon  Image
/// ```
fn sample() -> Sample {
    let mut tree = new_tree(Label::new("root").boxed());
    let root = tree.root();
    let window = tree
        .reconcile_rendered(root, &Window::new("window").arc())
        .unwrap();
    let title = tree
        .add_child(window, "title", Text::new("title").boxed())
        .unwrap();
    let form = tree
        .add_child(window, "form", Label::new("form").boxed())
        .unwrap();
    let form_layout = tree.reconcile_rendered(form, &Layout::new().arc()).unwrap();
    let name = tree
        .add_child(form_layout, "name", Text::new("name").boxed())
        .unwrap();
    tree.add_child(form_layout, "icon", Image::new(test_pixmap()).boxed())
        .unwrap();
    Sample {
        tree,
        root,
        window,
        title,
        form,
        form_layout,
        name,
    }
}

#[test]
fn new_contains_only_root() {
    let tree = new_tree(Text::new("root").boxed());
    let root = tree.root();
    assert_eq!(tree.len(), 1);
    assert!(!tree.is_empty());
    assert!(tree.contains(root));
    assert_eq!(text(&tree, root), "root");
    assert_eq!(tree.parent(root).unwrap(), None);
    assert_eq!(tree.depth(root).unwrap(), 0);
    assert_eq!(tree.rendered(root).unwrap(), None);
    assert!(tree.children(root).unwrap().is_empty());
    assert_eq!(tree.path_of(root).unwrap(), KeyPath::root());
    assert_eq!(tree.find(&KeyPath::root()), Some(root));
}

#[test]
fn structure() {
    let s = sample();
    let tree = &s.tree;
    assert_eq!(tree.len(), 7);
    assert_eq!(tree.rendered(s.root).unwrap(), Some(s.window));
    assert_eq!(tree.parent(s.window).unwrap(), Some(s.root));
    assert_eq!(child_keys(tree, s.window), ["form", "title"]);
    assert_eq!(tree.parent(s.form).unwrap(), Some(s.window));
    assert_eq!(tree.rendered(s.form).unwrap(), Some(s.form_layout));
    assert_eq!(child_keys(tree, s.form_layout), ["icon", "name"]);

    assert_eq!(tree.depth(s.root).unwrap(), 0);
    assert_eq!(tree.depth(s.window).unwrap(), 1);
    assert_eq!(tree.depth(s.title).unwrap(), 2);
    assert_eq!(tree.depth(s.form_layout).unwrap(), 3);
    assert_eq!(tree.depth(s.name).unwrap(), 4);
}

#[test]
fn find_and_path_of_round_trip() {
    let s = sample();
    let cases = [
        ("/", s.root),
        ("/@", s.window),
        ("/@.title", s.title),
        ("/@.form", s.form),
        ("/@.form@", s.form_layout),
        ("/@.form@.name", s.name),
    ];
    for (text, id) in cases {
        assert_eq!(s.tree.find(&path(text)), Some(id), "{text}");
        assert_eq!(s.tree.path_of(id).unwrap().to_string(), text);
    }
}

#[test]
fn find_missing() {
    let s = sample();
    for text in [
        "/.title",
        "/@@",
        "/@.missing",
        "/@.title@",
        "/@.form@.name.x",
    ] {
        assert_eq!(s.tree.find(&path(text)), None, "{text}");
    }
}

#[test]
fn widget_at() {
    let s = sample();
    let name = s.tree.widget_at::<Text>(&path("/@.form@.name")).unwrap();
    assert_eq!(name.text(), "name");

    let error = s.tree.widget_at::<Text>(&path("/@.nope")).unwrap_err();
    assert_eq!(error.to_string(), "no widget at /@.nope");

    let error = s.tree.widget_at::<Image>(&path("/@.title")).unwrap_err();
    assert_eq!(
        error.to_string(),
        r#"widget at /@.title is not widgem::declarative::widgets::image::Image: Text { text: "title", mouse_events: [], style: Style, common: WidgetCommon }"#
    );
}

#[test]
fn widget_mut() {
    let mut s = sample();
    s.tree
        .widget_mut(s.title)
        .unwrap()
        .update(&Text::new("new title"))
        .unwrap();
    assert_eq!(text(&s.tree, s.title), "new title");
}

#[test]
fn dump() {
    let s = sample();
    let lines: Vec<String> = s
        .tree
        .dump()
        .lines()
        .map(|line| {
            // Keep only the path and the widget type.
            let (path, widget) = line.split_once(' ').unwrap();
            let name_end = widget.find([' ', '{']).unwrap_or(widget.len());
            format!("{path} {}", &widget[..name_end])
        })
        .collect();
    assert_eq!(
        lines,
        [
            "/ Label",
            "/@ Window",
            "/@.form Label",
            "/@.form@ Layout",
            "/@.form@.icon Image",
            "/@.form@.name Text",
            "/@.title Text",
        ]
    );
}

#[test]
fn dump_shows_widget_debug() {
    let mut tree = new_tree(Label::new("root").boxed());
    tree.reconcile_rendered(tree.root(), &Image::new(test_pixmap()).arc())
        .unwrap();
    assert_eq!(
        tree.dump(),
        "/ Label { text: \"root\", highlighted: Unspecified(false), clicks: 0, common: WidgetCommon }\n\
         /@ Image { pixmap: Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }), mouse_events: [], style: Style, common: WidgetCommon }\n"
    );
}

#[test]
fn add_child_rejects_duplicate_key() {
    let mut s = sample();
    let error = s
        .tree
        .add_child(s.window, "title", Text::new("other").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "title""#);
    assert_eq!(s.tree.len(), 7);
    assert_eq!(text(&s.tree, s.title), "title");
}

#[test]
fn remove_subtree_of_child() {
    let mut s = sample();
    s.tree.remove_subtree(s.form).unwrap();
    assert_eq!(s.tree.len(), 3);
    assert!(!s.tree.contains(s.form));
    assert!(!s.tree.contains(s.form_layout));
    assert!(!s.tree.contains(s.name));
    assert_eq!(child_keys(&s.tree, s.window), ["title"]);
    assert_eq!(s.tree.find(&path("/@.form")), None);
    assert_eq!(s.tree.find(&path("/@.title")), Some(s.title));
}

#[test]
fn remove_subtree_of_rendered() {
    let mut s = sample();
    s.tree.remove_subtree(s.window).unwrap();
    assert_eq!(s.tree.len(), 1);
    assert_eq!(s.tree.rendered(s.root).unwrap(), None);
    assert!(s.tree.contains(s.root));
}

#[test]
fn remove_subtree_errors() {
    let mut s = sample();
    let error = s.tree.remove_subtree(s.root).unwrap_err();
    assert_eq!(error.to_string(), "cannot remove the root widget");
    assert_eq!(s.tree.len(), 7);

    s.tree.remove_subtree(s.name).unwrap();
    let error = s.tree.remove_subtree(s.name).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {} not found", s.name));
}

#[test]
fn removed_ids_are_not_reused() {
    let mut s = sample();
    s.tree.remove_subtree(s.title).unwrap();
    let new_title = s
        .tree
        .add_child(s.window, "title", Text::new("title").boxed())
        .unwrap();
    assert_ne!(new_title, s.title);
    assert!(s.tree.widget(s.title).is_err());
    assert!(s.tree.path_of(s.title).is_err());
}

#[test]
fn child_and_key() {
    let s = sample();
    let tree = &s.tree;
    assert_eq!(
        tree.child(s.window, &Key::new("title")).unwrap(),
        Some(s.title)
    );
    assert_eq!(
        tree.child(s.window, &Key::new("form")).unwrap(),
        Some(s.form)
    );
    assert_eq!(tree.child(s.window, &Key::new("missing")).unwrap(), None);
    assert_eq!(tree.child(s.form, &Key::new("title")).unwrap(), None);

    assert_eq!(tree.key(s.title).unwrap(), Some(&Key::new("title")));
    assert_eq!(tree.key(s.root).unwrap(), None);
    assert_eq!(tree.key(s.window).unwrap(), None);
}

#[test]
fn reconcile_children_keeps_adds_and_removes() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("new", Text::new("new").arc()),
            ("form", Label::new("form 2").arc()),
        ],
    );
    assert_eq!(child_keys(&s.tree, s.window), ["form", "new"]);
    assert_eq!(child_ids(&s.tree, s.window), ids);
    // The widget is not modified: it still contains its children.
    let window = s.tree.widget_at::<Window>(&path("/@")).unwrap();
    assert_eq!(window.children().unwrap().len(), 2);

    // "form" is updated and keeps its id and its subtree.
    assert_eq!(
        s.tree.child(s.window, &Key::new("form")).unwrap(),
        Some(s.form)
    );
    let form = s.tree.widget_at::<Label>(&path("/@.form")).unwrap();
    assert_eq!(form.text, "form 2");
    assert_eq!(s.tree.find(&path("/@.form@.name")), Some(s.name));

    // "new" is added.
    let new = s.tree.find(&path("/@.new")).unwrap();
    assert_eq!(text(&s.tree, new), "new");
    assert_eq!(s.tree.path_of(new).unwrap().to_string(), "/@.new");
    assert_eq!(s.tree.depth(new).unwrap(), 2);
    assert_eq!(s.tree.parent(new).unwrap(), Some(s.window));
    assert_eq!(child_ids(&s.tree, s.window), [s.form, new]);

    // "title" is removed.
    assert!(!s.tree.contains(s.title));
    assert_eq!(s.tree.child(s.window, &Key::new("title")).unwrap(), None);
    assert_eq!(s.tree.len(), 7);
}

#[test]
fn reconcile_children_replaces_child_of_another_type() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("title", Text::new("title 2").arc()),
            ("form", Text::new("not a label").arc()),
        ],
    );
    assert_eq!(child_ids(&s.tree, s.window), ids);
    assert_eq!(child_keys(&s.tree, s.window), ["form", "title"]);
    assert_eq!(s.tree.find(&path("/@.title")), Some(s.title));
    assert_eq!(text(&s.tree, s.title), "title 2");

    // The old "form" is deleted with its subtree; the new one takes its place.
    let form = s.tree.find(&path("/@.form")).unwrap();
    assert_ne!(form, s.form);
    assert!(!s.tree.contains(s.form));
    assert!(!s.tree.contains(s.form_layout));
    assert!(!s.tree.contains(s.name));
    assert_eq!(text(&s.tree, form), "not a label");
    assert_eq!(s.tree.path_of(form).unwrap().to_string(), "/@.form");
    assert_eq!(s.tree.depth(form).unwrap(), 2);
    assert_eq!(s.tree.parent(form).unwrap(), Some(s.window));
    assert!(s.tree.is_atomic(form).unwrap());
    assert_eq!(s.tree.len(), 4);
}

#[test]
fn reconcile_children_empty_removes_all() {
    let mut s = sample();
    let ids = reconcile_window_children(&mut s, Vec::new());
    assert!(ids.is_empty());
    assert!(s.tree.children(s.window).unwrap().is_empty());
    assert_eq!(s.tree.child(s.window, &Key::new("title")).unwrap(), None);
    assert_eq!(s.tree.len(), 2);
}

#[test]
fn reconcile_rendered_updates_widget_of_same_type() {
    let mut s = sample();
    let id = s
        .tree
        .reconcile_rendered(s.form, &Layout::new().with_class("row").arc())
        .unwrap();
    assert_eq!(id, s.form_layout);
    assert_eq!(s.tree.rendered(s.form).unwrap(), Some(s.form_layout));
    let layout = s.tree.widget_at::<Layout>(&path("/@.form@")).unwrap();
    assert!(layout.style().has_class("row"));
    // The subtree is intact.
    assert_eq!(s.tree.find(&path("/@.form@.name")), Some(s.name));
    assert_eq!(s.tree.len(), 7);
}

#[test]
fn reconcile_rendered_replaces_widget_of_another_type() {
    let mut s = sample();
    let id = s
        .tree
        .reconcile_rendered(s.form, &Text::new("plain").arc())
        .unwrap();
    assert_ne!(id, s.form_layout);
    assert_eq!(s.tree.rendered(s.form).unwrap(), Some(id));
    assert_eq!(s.tree.find(&path("/@.form@")), Some(id));
    assert_eq!(s.tree.path_of(id).unwrap().to_string(), "/@.form@");
    assert_eq!(s.tree.depth(id).unwrap(), 3);
    assert_eq!(text(&s.tree, id), "plain");
    assert!(!s.tree.contains(s.form_layout));
    assert!(!s.tree.contains(s.name));
    assert_eq!(s.tree.len(), 5);
}

#[test]
fn reconcile_rendered_adds_missing_successor() {
    let mut tree = new_tree(Label::new("root").boxed());
    let root = tree.root();
    let id = tree
        .reconcile_rendered(root, &Text::new("leaf").arc())
        .unwrap();
    assert_eq!(tree.rendered(root).unwrap(), Some(id));
    assert_eq!(text(&tree, id), "leaf");
    assert_eq!(tree.len(), 2);
}

#[test]
fn atomic_children_follows_rendering_sequence() {
    let s = sample();
    // "form" is replaced by the layout it renders.
    assert_eq!(
        s.tree.atomic_children(s.window).unwrap(),
        [s.form_layout, s.title]
    );
    assert!(s.tree.atomic_children(s.title).unwrap().is_empty());
}

#[test]
fn atomic_children_flattens_widget_vec() {
    // /          Layout
    // /.1        Text("a")
    // /.2        WidgetVec
    // /.2.1      Text("b")
    // /.2.2      Label("composite")
    // /.2.2@     WidgetVec
    // /.2.2@.1   Text("c")
    // /.2.2@.2   Text("d")
    // /.2.3      WidgetVec
    // /.2.4      Text("e")
    // /.3        Text("f")
    let mut tree = new_tree(Layout::new().boxed());
    let root = tree.root();
    tree.add_child(root, "1", Text::new("a").boxed()).unwrap();
    let vec = tree.add_child(root, "2", WidgetVec::new().boxed()).unwrap();
    tree.add_child(root, "3", Text::new("f").boxed()).unwrap();
    tree.add_child(vec, "1", Text::new("b").boxed()).unwrap();
    let inner = tree
        .add_child(vec, "2", Label::new("composite").boxed())
        .unwrap();
    tree.add_child(vec, "3", WidgetVec::new().boxed()).unwrap();
    tree.add_child(vec, "4", Text::new("e").boxed()).unwrap();
    let inner_vec = tree
        .reconcile_rendered(inner, &WidgetVec::new().arc())
        .unwrap();
    tree.add_child(inner_vec, "1", Text::new("c").boxed())
        .unwrap();
    tree.add_child(inner_vec, "2", Text::new("d").boxed())
        .unwrap();

    let children = tree.atomic_children(root).unwrap();
    assert_eq!(texts(&tree, &children), ["a", "b", "c", "d", "e", "f"]);

    // A `WidgetVec` queried directly reports its own children.
    let children = tree.atomic_children(inner_vec).unwrap();
    assert_eq!(texts(&tree, &children), ["c", "d"]);
}

/// Adds a successor to `id`: a `Label` child if it is atomic, a rendered `Layout` otherwise.
fn add_successor(tree: &mut TestTree, id: WidgetId) -> WidgetId {
    if tree.is_atomic(id).unwrap() {
        tree.add_child(id, "child", Label::new("label").boxed())
            .unwrap()
    } else {
        tree.reconcile_rendered(id, &Layout::new().arc()).unwrap()
    }
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 100_000;
    // Alternates between the two kinds of edges.
    let mut tree = new_tree(Label::new("root").boxed());
    let mut id = tree.root();
    let mut ids = vec![id];
    for _ in 0..DEPTH {
        id = add_successor(&mut tree, id);
        ids.push(id);
    }
    assert_eq!(tree.len(), DEPTH + 1);
    assert_eq!(tree.depth(id).unwrap(), DEPTH);

    let deepest_path = tree.path_of(id).unwrap();
    assert_eq!(deepest_path.segments().len(), DEPTH);
    assert_eq!(tree.find(&deepest_path), Some(id));

    // Remove everything below the first few levels.
    tree.remove_subtree(ids[10]).unwrap();
    assert_eq!(tree.len(), 10);
    assert!(!tree.contains(id));

    // Rebuild and drop the whole tree.
    let mut id = ids[9];
    for _ in 0..DEPTH {
        id = add_successor(&mut tree, id);
    }
    assert_eq!(tree.len(), DEPTH + 10);
    drop(tree);
}

#[test]
fn is_atomic_is_remembered_from_widget() {
    let s = sample();
    assert!(!s.tree.is_atomic(s.root).unwrap());
    assert!(s.tree.is_atomic(s.window).unwrap());
    assert!(s.tree.is_atomic(s.title).unwrap());
    assert!(!s.tree.is_atomic(s.form).unwrap());
    assert!(s.tree.is_atomic(s.form_layout).unwrap());
}

#[test]
fn non_atomic_widget_has_no_children() {
    let mut s = sample();
    let before = s.tree.dump();
    let expected = format!("widget {} is not atomic and cannot have children", s.form);

    assert!(s.tree.children(s.form).unwrap().is_empty());
    let error = s
        .tree
        .add_child(s.form, "a", Text::new("a").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), expected);
    let error = s.tree.reconcile_children(s.form).map(|_| ()).unwrap_err();
    assert_eq!(error.to_string(), expected);
    assert_eq!(s.tree.dump(), before);
}

#[test]
fn atomic_widget_has_no_rendered_successor() {
    let mut s = sample();
    let before = s.tree.dump();

    assert_eq!(s.tree.rendered(s.window).unwrap(), None);
    let expected = format!(
        "widget {} is atomic and cannot have a rendered successor",
        s.window
    );
    let error = s
        .tree
        .reconcile_rendered(s.window, &Text::new("a").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), expected);
    let error = s
        .tree
        .reconcile_rendered(s.window, &Text::new("a").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), expected);
    assert_eq!(s.tree.dump(), before);
}

#[test]
fn reconcile_children_is_repeatable() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![("a", Text::new("a").arc()), ("b", Label::new("b").arc())],
    );
    let before = s.tree.dump();

    // The children stay in the widget, so reconciling again changes nothing.
    let children = s.tree.reconcile_children(s.window).unwrap();
    assert_eq!(children.values().copied().collect::<Vec<_>>(), ids);
    assert_eq!(s.tree.dump(), before);
}

#[test]
fn reconcile_children_of_widget_without_children() {
    // The child widgets of the sample tree were added directly;
    // the `Window` widget itself has no children, so reconciling removes them.
    let mut s = sample();
    assert!(s.tree.reconcile_children(s.window).unwrap().is_empty());
    assert_eq!(s.tree.len(), 2);

    // A widget that cannot have children has nothing to reconcile.
    let mut tree = new_tree(Text::new("leaf").boxed());
    let root = tree.root();
    assert!(tree.reconcile_children(root).unwrap().is_empty());
    assert_eq!(tree.len(), 1);
}

#[test]
fn node() {
    let s = sample();
    let node = s.tree.node(s.form).unwrap();
    assert_eq!(node.widget().downcast_ref::<Label>().unwrap().text, "form");
    assert_eq!(node.parent(), Some(s.window));
    assert_eq!(node.depth(), 2);
    assert!(!node.is_atomic());
    assert_eq!(node.rendered(), Some(s.form_layout));
    assert!(node.children().is_empty());
    assert_eq!(node.key(), Some(&Key::new("form")));

    let node = s.tree.node(s.window).unwrap();
    assert!(node.is_atomic());
    assert_eq!(node.rendered(), None);
    assert_eq!(
        node.children().values().copied().collect::<Vec<_>>(),
        [s.form, s.title]
    );
    assert_eq!(node.id(), s.window);
    assert_eq!(node.child(&Key::new("title")), Some(s.title));
    assert_eq!(node.key(), None);
    assert_eq!(s.tree.node(s.root).unwrap().parent(), None);
}

#[test]
fn handle_event_calls_handler_on_target() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Label::new("a").boxed(), sender.clone());
    let root = tree.root();
    let events = log_events(&mut tree);
    sender.push(root, |widget, _system| {
        if let Some(label) = widget.downcast_mut::<Label>() {
            label.clicks += 1;
        }
    });
    assert_eq!(tree.handle_event(queue.pop().unwrap()), Some(root));
    let label = tree.widget(root).unwrap().downcast_ref::<Label>().unwrap();
    assert_eq!(label.clicks, 1);
    assert_eq!(events.take(), [root]);
}

#[test]
fn handle_event_discards_call_for_missing_widget() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Label::new("a").boxed(), sender.clone());
    let events = log_events(&mut tree);
    sender.push(WidgetId(99), |_, _| {});
    assert_eq!(tree.handle_event(queue.pop().unwrap()), None);
    assert_eq!(events.take(), []);
}

#[test]
fn on_event_replaces_previous_hook() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Label::new("a").boxed(), sender.clone());
    let root = tree.root();
    let old_events = log_events(&mut tree);
    let events = log_events(&mut tree);
    sender.push(root, |_, _| {});
    tree.handle_event(queue.pop().unwrap());
    assert_eq!(old_events.take(), []);
    assert_eq!(events.take(), [root]);
}

#[test]
fn root_is_added_when_tree_is_created() {
    let log = LifecycleLog::default();
    let tree = new_tree(Tracked::new("root", &log).boxed());
    assert_eq!(log.take(), ["added root"]);

    drop(tree);
    assert_eq!(log.take(), ["removed root"]);
}

#[test]
fn dropping_tree_removes_all_widgets_root_last() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Tracked::new("root", &log).boxed());
    let root = tree.root();
    let layout = tree.reconcile_rendered(root, &Layout::new().arc()).unwrap();
    let a = tree
        .add_child(layout, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    tree.reconcile_rendered(a, &Tracked::new("inner", &log).arc())
        .unwrap();
    tree.add_child(layout, "b", Tracked::new("b", &log).boxed())
        .unwrap();
    log.take();

    drop(tree);
    assert_eq!(
        log.take(),
        ["removed inner", "removed a", "removed b", "removed root"]
    );
}

#[test]
fn on_lifecycle_reports_added_and_removed_widgets() {
    let mut s = sample();
    let actions = log_lifecycle(&mut s.tree);
    let extra = s
        .tree
        .add_child(s.window, "extra", Text::new("extra").boxed())
        .unwrap();
    assert_eq!(actions.take(), [(extra, LifecycleAction::Added)]);

    let icon = s.tree.find(&path("/@.form@.icon")).unwrap();
    s.tree.remove_subtree(s.form).unwrap();
    assert_eq!(
        actions.take(),
        [
            (icon, LifecycleAction::Removed),
            (s.name, LifecycleAction::Removed),
            (s.form_layout, LifecycleAction::Removed),
            (s.form, LifecycleAction::Removed),
        ]
    );

    // An update of an existing widget is not reported.
    s.tree
        .reconcile_rendered(s.root, &Window::new("other").arc())
        .unwrap();
    assert_eq!(actions.take(), []);

    let Sample {
        tree,
        root,
        window,
        title,
        ..
    } = s;
    drop(tree);
    assert_eq!(
        actions.take(),
        [
            (extra, LifecycleAction::Removed),
            (title, LifecycleAction::Removed),
            (window, LifecycleAction::Removed),
            (root, LifecycleAction::Removed),
        ]
    );
}

#[test]
fn on_lifecycle_replaces_previous_hook() {
    let mut tree = new_tree(Layout::new().boxed());
    let root = tree.root();
    let old_actions = log_lifecycle(&mut tree);
    let actions = log_lifecycle(&mut tree);
    let a = tree.add_child(root, "a", Text::new("a").boxed()).unwrap();
    assert_eq!(old_actions.take(), []);
    assert_eq!(actions.take(), [(a, LifecycleAction::Added)]);
}

#[test]
fn add_child_and_remove_subtree_notify_widgets() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Layout::new().boxed());
    let root = tree.root();
    let a = tree
        .add_child(root, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    assert_eq!(log.take(), ["added a"]);
    let inner = tree
        .reconcile_rendered(a, &Tracked::new("inner", &log).arc())
        .unwrap();
    assert_eq!(log.take(), ["added inner"]);
    tree.reconcile_rendered(inner, &Tracked::new("leaf", &log).arc())
        .unwrap();
    assert_eq!(log.take(), ["added leaf"]);

    // The successors of a widget are notified before the widget.
    tree.remove_subtree(a).unwrap();
    assert_eq!(log.take(), ["removed leaf", "removed inner", "removed a"]);
    assert_eq!(tree.len(), 1);
}

#[test]
fn rejected_child_is_not_notified() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Layout::new().boxed());
    let root = tree.root();
    tree.add_child(root, "a", Text::new("a").boxed()).unwrap();
    let duplicate = Tracked::new("duplicate", &log).boxed();
    assert!(tree.add_child(root, "a", duplicate).is_err());
    assert_eq!(log.take(), [] as [&str; 0]);
    drop(tree);
    assert_eq!(log.take(), [] as [&str; 0]);
}

#[test]
fn unrestricted_text_size_requires_text_widget() {
    let mut tree = new_tree(Proxy::new(Text::new("a").arc()).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(
        tree.unrestricted_text_size(root, None)
            .unwrap_err()
            .to_string(),
        format!("widget {root} is not a Text")
    );
    let missing = WidgetId::for_tests(100);
    assert_eq!(
        tree.unrestricted_text_size(missing, None)
            .unwrap_err()
            .to_string(),
        format!("widget {missing} not found")
    );
    // The tree has no fonts.
    let text = tree.find(&"/@".parse().unwrap()).unwrap();
    assert_eq!(
        tree.unrestricted_text_size(text, None)
            .unwrap_err()
            .to_string(),
        "no fonts are loaded"
    );
}

#[test]
fn clear_removes_all_widgets_root_last() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Tracked::new("root", &log).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    let layout = tree.reconcile_rendered(root, &Layout::new().arc()).unwrap();
    tree.add_child(layout, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    log.take();

    let TestTree { tree, system } = &mut tree;
    tree.clear(system);
    assert_eq!(log.take(), ["removed a", "removed root"]);
    assert!(tree.is_empty());
    assert!(!tree.contains(root));

    // Nothing is left to remove.
    tree.clear(system);
    assert_eq!(log.take(), Vec::<String>::new());
}

#[test]
#[traced_test]
fn tree_dropped_without_clear_does_not_notify_widgets() {
    let log = LifecycleLog::default();
    let (sender, _receiver) = event_queue(1);
    let mut system = System::new();
    let tree = Tree::new(&mut system, Tracked::new("root", &log).boxed(), sender);
    assert_eq!(log.take(), ["added root"]);

    drop(tree);
    assert_eq!(log.take(), Vec::<String>::new());
    assert!(logs_contain(
        "tree is dropped without `clear`: 1 widgets are not notified"
    ));
}

#[test]
#[traced_test]
fn cleared_tree_is_dropped_silently() {
    let log = LifecycleLog::default();
    let tree = new_tree(Tracked::new("root", &log).boxed());
    drop(tree);
    assert_eq!(log.take(), ["added root", "removed root"]);
    assert!(!logs_contain("tree is dropped without `clear`"));
}
