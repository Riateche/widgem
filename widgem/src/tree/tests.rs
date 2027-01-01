use {
    super::*,
    crate::{
        event::event_queue,
        style::{Style, WidgetWithStyle},
        test_widgets::{
            Caption, Group, LifecycleLog, Proxy, TestTree, Tracked, UpdateForTests, built_children,
            keyed, log_events, log_lifecycle, new_tree, test_pixmap,
        },
        widgets::{Block, Image, Text, Window},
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

fn child_keys(tree: &Tree, id: WidgetId) -> Vec<String> {
    tree.children(id)
        .unwrap()
        .keys()
        .map(Key::to_string)
        .collect()
}

fn child_ids(tree: &Tree, id: WidgetId) -> Vec<WidgetId> {
    tree.children(id).unwrap().values().copied().collect()
}

/// Stores new children in the `Window` widget of the sample tree, as an update
/// from a newly built widget would do, and reconciles its child widgets with them.
/// Returns the ids of the resulting children.
fn reconcile_window_children(s: &mut Sample, items: Vec<(&str, WidgetArc)>) -> Vec<WidgetId> {
    let mut window = Window::new("window");
    for (key, widget) in items {
        window = window.with_child(keyed(key, widget)).unwrap();
    }
    let persistent = s.tree.widget_mut(s.window).unwrap();
    persistent.update_for_tests(&window).unwrap();
    let children = s.tree.build_and_reconcile(s.window).unwrap();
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
/// root            Caption("root")
/// .0              Window
/// .0.title        Text("title")
/// .0.form         Caption("form")
/// .0.form.0       Block
/// .0.form.0.name  Text("name")
/// .0.form.0.icon  Image
/// ```
fn sample() -> Sample {
    let mut tree = new_tree(Caption::new("root").boxed());
    let root = tree.root();
    let window = tree
        .reconcile_built(root, &Window::new("window").arc())
        .unwrap();
    let title = tree
        .add_child(window, "title", Text::new().with_text("title").boxed())
        .unwrap();
    let form = tree
        .add_child(window, "form", Caption::new("form").boxed())
        .unwrap();
    let form_layout = tree.reconcile_built(form, &Block::new().arc()).unwrap();
    let name = tree
        .add_child(form_layout, "name", Text::new().with_text("name").boxed())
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
    let tree = new_tree(Text::new().with_text("root").boxed());
    let root = tree.root();
    assert_eq!(tree.len(), 1);
    assert!(!tree.is_empty());
    assert!(tree.contains(root));
    assert_eq!(text(&tree, root), "root");
    assert_eq!(tree.parent(root).unwrap(), None);
    assert_eq!(tree.depth(root).unwrap(), 0);
    assert!(tree.children(root).unwrap().is_empty());
    assert_eq!(tree.path_of(root).unwrap(), KeyPath::root());
    assert_eq!(tree.find(&KeyPath::root()), Some(root));
}

#[test]
fn structure() {
    let s = sample();
    let tree = &s.tree;
    assert_eq!(tree.len(), 7);
    assert_eq!(child_ids(tree, s.root), [s.window]);
    assert_eq!(child_keys(tree, s.root), ["#0"]);
    assert_eq!(tree.parent(s.window).unwrap(), Some(s.root));
    assert_eq!(child_keys(tree, s.window), ["title", "form"]);
    assert_eq!(tree.parent(s.form).unwrap(), Some(s.window));
    assert_eq!(child_ids(tree, s.form), [s.form_layout]);
    assert_eq!(child_keys(tree, s.form_layout), ["name", "icon"]);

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
        ("root", s.root),
        (".#0", s.window),
        (".#0.title", s.title),
        (".#0.form", s.form),
        (".#0.form.#0", s.form_layout),
        (".#0.form.#0.name", s.name),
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
        ".title",
        ".#0.0",
        ".#0.missing",
        ".#0.title.0",
        ".#0.form.#0.name.x",
    ] {
        assert_eq!(s.tree.find(&path(text)), None, "{text}");
    }
}

#[test]
fn widget_at() {
    let s = sample();
    let name = s.tree.widget_at::<Text>(&path(".#0.form.#0.name")).unwrap();
    assert_eq!(name.text(), "name");

    let error = s.tree.widget_at::<Text>(&path(".#0.nope")).unwrap_err();
    assert_eq!(error.to_string(), "no widget at .#0.nope");

    let error = s.tree.widget_at::<Image>(&path(".#0.title")).unwrap_err();
    assert_eq!(
        error.to_string(),
        r#"widget at .#0.title is not widgem::widgets::image::Image: Text { text: Specified("title"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }"#
    );
}

#[test]
fn widget_mut() {
    let mut s = sample();
    s.tree
        .widget_mut(s.title)
        .unwrap()
        .update_for_tests(&Text::new().with_text("new title"))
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
            "root Caption",
            ".#0 Window",
            ".#0.title Text",
            ".#0.form Caption",
            ".#0.form.#0 Block",
            ".#0.form.#0.name Text",
            ".#0.form.#0.icon Image",
        ]
    );
}

#[test]
fn dump_shows_widget_debug() {
    let mut tree = new_tree(Caption::new("root").boxed());
    tree.reconcile_built(tree.root(), &Image::new(test_pixmap()).arc())
        .unwrap();
    assert_eq!(
        tree.dump(),
        "root Caption { text: Specified(\"root\"), is_highlighted: Unspecified(false), clicks: 0, .. }\n\
         .#0 Image { pixmap: Specified(Some(Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }))), is_prescaled: Unspecified(false), .. }\n"
    );
}

#[test]
fn add_child_rejects_duplicate_key() {
    let mut s = sample();
    let error = s
        .tree
        .add_child(s.window, "title", Text::new().with_text("other").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key title");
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
    assert_eq!(s.tree.find(&path(".#0.form")), None);
    assert_eq!(s.tree.find(&path(".#0.title")), Some(s.title));
}

#[test]
fn remove_subtree_of_built() {
    let mut s = sample();
    s.tree.remove_subtree(s.window).unwrap();
    assert_eq!(s.tree.len(), 1);
    assert!(s.tree.children(s.root).unwrap().is_empty());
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
        .add_child(s.window, "title", Text::new().with_text("title").boxed())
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
        tree.child(s.window, &Key::from("title")).unwrap(),
        Some(s.title)
    );
    assert_eq!(
        tree.child(s.window, &Key::from("form")).unwrap(),
        Some(s.form)
    );
    assert_eq!(tree.child(s.window, &Key::from("missing")).unwrap(), None);
    assert_eq!(tree.child(s.form, &Key::from("title")).unwrap(), None);
    assert_eq!(
        tree.child(s.form, &Key::auto(0)).unwrap(),
        Some(s.form_layout)
    );

    assert_eq!(tree.key(s.title).unwrap(), Some(&Key::from("title")));
    assert_eq!(tree.key(s.root).unwrap(), None);
    assert_eq!(tree.key(s.window).unwrap(), Some(&Key::auto(0)));
}

#[test]
fn built_children_are_kept_added_and_removed() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("new", Text::new().with_text("new").arc()),
            ("form", Caption::new("form 2").arc()),
        ],
    );
    assert_eq!(child_keys(&s.tree, s.window), ["new", "form"]);
    assert_eq!(child_ids(&s.tree, s.window), ids);
    // The widget is not modified: it still contains its children.
    let window = s.tree.widget_at::<Window>(&path(".#0")).unwrap();
    assert_eq!(built_children(window).len(), 2);

    // "form" is updated and keeps its id and its subtree.
    assert_eq!(
        s.tree.child(s.window, &Key::from("form")).unwrap(),
        Some(s.form)
    );
    let form = s.tree.widget_at::<Caption>(&path(".#0.form")).unwrap();
    assert_eq!(form.text(), "form 2");
    assert_eq!(s.tree.find(&path(".#0.form.#0.name")), Some(s.name));

    // "new" is added.
    let new = s.tree.find(&path(".#0.new")).unwrap();
    assert_eq!(text(&s.tree, new), "new");
    assert_eq!(s.tree.path_of(new).unwrap().to_string(), ".#0.new");
    assert_eq!(s.tree.depth(new).unwrap(), 2);
    assert_eq!(s.tree.parent(new).unwrap(), Some(s.window));
    assert_eq!(child_ids(&s.tree, s.window), [new, s.form]);

    // "title" is removed.
    assert!(!s.tree.contains(s.title));
    assert_eq!(s.tree.child(s.window, &Key::from("title")).unwrap(), None);
    assert_eq!(s.tree.len(), 7);
}

#[test]
fn built_child_of_another_type_is_replaced() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("title", Text::new().with_text("title 2").arc()),
            ("form", Text::new().with_text("not a label").arc()),
        ],
    );
    assert_eq!(child_ids(&s.tree, s.window), ids);
    assert_eq!(child_keys(&s.tree, s.window), ["title", "form"]);
    assert_eq!(s.tree.find(&path(".#0.title")), Some(s.title));
    assert_eq!(text(&s.tree, s.title), "title 2");

    // The old "form" is deleted with its subtree; the new one takes its place.
    let form = s.tree.find(&path(".#0.form")).unwrap();
    assert_ne!(form, s.form);
    assert!(!s.tree.contains(s.form));
    assert!(!s.tree.contains(s.form_layout));
    assert!(!s.tree.contains(s.name));
    assert_eq!(text(&s.tree, form), "not a label");
    assert_eq!(s.tree.path_of(form).unwrap().to_string(), ".#0.form");
    assert_eq!(s.tree.depth(form).unwrap(), 2);
    assert_eq!(s.tree.parent(form).unwrap(), Some(s.window));
    assert_eq!(s.tree.len(), 4);
}

#[test]
fn empty_build_output_removes_all_children() {
    let mut s = sample();
    let ids = reconcile_window_children(&mut s, Vec::new());
    assert!(ids.is_empty());
    assert!(s.tree.children(s.window).unwrap().is_empty());
    assert_eq!(s.tree.child(s.window, &Key::from("title")).unwrap(), None);
    assert_eq!(s.tree.len(), 2);
}

#[test]
fn reconcile_built_updates_widget_of_same_type() {
    let mut s = sample();
    let id = s
        .tree
        .reconcile_built(s.form, &Block::new().with_class("row").arc())
        .unwrap();
    assert_eq!(id, s.form_layout);
    assert_eq!(child_ids(&s.tree, s.form), [s.form_layout]);
    let layout = s.tree.widget_at::<Block>(&path(".#0.form.#0")).unwrap();
    assert!(AsRef::<Style>::as_ref(layout).has_class("row"));
    // The subtree is intact.
    assert_eq!(s.tree.find(&path(".#0.form.#0.name")), Some(s.name));
    assert_eq!(s.tree.len(), 7);
}

#[test]
fn reconcile_built_replaces_widget_of_another_type() {
    let mut s = sample();
    let id = s
        .tree
        .reconcile_built(s.form, &Text::new().with_text("plain").arc())
        .unwrap();
    assert_ne!(id, s.form_layout);
    assert_eq!(child_ids(&s.tree, s.form), [id]);
    assert_eq!(s.tree.find(&path(".#0.form.#0")), Some(id));
    assert_eq!(s.tree.path_of(id).unwrap().to_string(), ".#0.form.#0");
    assert_eq!(s.tree.depth(id).unwrap(), 3);
    assert_eq!(text(&s.tree, id), "plain");
    assert!(!s.tree.contains(s.form_layout));
    assert!(!s.tree.contains(s.name));
    assert_eq!(s.tree.len(), 5);
}

#[test]
fn reconcile_built_adds_missing_child() {
    let mut tree = new_tree(Caption::new("root").boxed());
    let root = tree.root();
    let id = tree
        .reconcile_built(root, &Text::new().with_text("leaf").arc())
        .unwrap();
    assert_eq!(child_ids(&tree, root), [id]);
    assert_eq!(tree.key(id).unwrap(), Some(&Key::auto(0)));
    assert_eq!(text(&tree, id), "leaf");
    assert_eq!(tree.len(), 2);
}

/// Reconciles the child widgets of `parent` with an output of `build`
/// that contains `items`. Returns the ids of the resulting children.
fn reconcile_output(
    tree: &mut TestTree,
    parent: WidgetId,
    items: Vec<(&str, WidgetArc)>,
) -> Vec<WidgetId> {
    let mut output = BuildOutput::new();
    for (key, widget) in items {
        output = output.with_child(keyed(key, widget)).unwrap();
    }
    let children = tree.reconcile_built_output(parent, &output).unwrap();
    children.values().copied().collect()
}

#[test]
fn reconcile_built_with_multiple_widgets() {
    let mut tree = new_tree(Caption::new("root").boxed());
    let root = tree.root();
    let ids = reconcile_output(
        &mut tree,
        root,
        vec![
            ("b", Text::new().with_text("second").arc()),
            ("a", Text::new().with_text("first").arc()),
        ],
    );
    // The children are in the order in which they were added, whatever their keys are.
    assert_eq!(child_keys(&tree, root), ["b", "a"]);
    assert_eq!(child_ids(&tree, root), ids);
    assert_eq!(texts(&tree, &ids), ["second", "first"]);
    for (id, path) in ids.iter().zip([".b", ".a"]) {
        assert_eq!(tree.parent(*id).unwrap(), Some(root));
        assert_eq!(tree.depth(*id).unwrap(), 1);
        assert_eq!(tree.path_of(*id).unwrap().to_string(), path);
    }

    // "a" is removed, "b" is updated and keeps its id, "c" is added.
    let new_ids = reconcile_output(
        &mut tree,
        root,
        vec![
            ("c", Text::new().with_text("third").arc()),
            ("b", Text::new().with_text("second 2").arc()),
        ],
    );
    assert_eq!(child_keys(&tree, root), ["c", "b"]);
    assert_eq!(new_ids[1], ids[0]);
    assert!(!tree.contains(ids[1]));
    assert_eq!(texts(&tree, &new_ids), ["third", "second 2"]);
    assert_eq!(tree.len(), 3);

    // An empty output removes all children.
    assert!(reconcile_output(&mut tree, root, Vec::new()).is_empty());
    assert!(tree.children(root).unwrap().is_empty());
    assert_eq!(tree.len(), 1);
}

#[test]
fn reconcile_built_works_for_any_widget() {
    let mut tree = new_tree(Text::new().with_text("root").boxed());
    let root = tree.root();
    let ids = reconcile_output(
        &mut tree,
        root,
        vec![
            ("a", Text::new().with_text("first").arc()),
            ("b", Group::empty().arc()),
        ],
    );
    assert_eq!(child_keys(&tree, root), ["a", "b"]);
    assert_eq!(child_ids(&tree, root), ids);
    assert_eq!(tree.len(), 3);
}

/// Adds a child to `id`: a `Caption` with a key if it is a `Block`,
/// a built `Block` otherwise.
fn add_successor(tree: &mut TestTree, id: WidgetId) -> WidgetId {
    if tree.widget(id).unwrap().is::<Block>() {
        tree.add_child(id, "child", Caption::new("label").boxed())
            .unwrap()
    } else {
        tree.reconcile_built(id, &Block::new().arc()).unwrap()
    }
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 100_000;
    // Alternates between the two kinds of widgets.
    let mut tree = new_tree(Caption::new("root").boxed());
    let mut id = tree.root();
    let mut ids = vec![id];
    for _ in 0..DEPTH {
        id = add_successor(&mut tree, id);
        ids.push(id);
    }
    assert_eq!(tree.len(), DEPTH + 1);
    assert_eq!(tree.depth(id).unwrap(), DEPTH);

    let deepest_path = tree.path_of(id).unwrap();
    assert_eq!(deepest_path.keys().len(), DEPTH);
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
fn building_again_changes_nothing() {
    let mut s = sample();
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("a", Text::new().with_text("a").arc()),
            ("b", Caption::new("b").arc()),
        ],
    );
    let before = s.tree.dump();

    // The children stay in the widget, so reconciling again changes nothing.
    let children = s.tree.build_and_reconcile(s.window).unwrap();
    assert_eq!(children.values().copied().collect::<Vec<_>>(), ids);
    assert_eq!(s.tree.dump(), before);
}

#[test]
fn widget_that_builds_nothing_loses_its_children() {
    // The child widgets of the sample tree were added directly;
    // the `Window` widget itself has no children, so reconciling removes them.
    let mut s = sample();
    assert!(s.tree.build_and_reconcile(s.window).unwrap().is_empty());
    assert_eq!(s.tree.len(), 2);

    // A widget that builds nothing has nothing to reconcile.
    let mut tree = new_tree(Text::new().with_text("leaf").boxed());
    let root = tree.root();
    assert!(tree.build_and_reconcile(root).unwrap().is_empty());
    assert_eq!(tree.len(), 1);
}

#[test]
fn node() {
    let s = sample();
    let node = s.tree.node(s.form).unwrap();
    assert_eq!(
        node.widget().downcast_ref::<Caption>().unwrap().text(),
        "form"
    );
    assert_eq!(node.parent(), Some(s.window));
    assert_eq!(node.depth(), 2);
    assert_eq!(
        node.children().values().copied().collect::<Vec<_>>(),
        [s.form_layout]
    );
    assert_eq!(node.key(), Some(&Key::from("form")));

    let node = s.tree.node(s.window).unwrap();
    assert_eq!(
        node.children().values().copied().collect::<Vec<_>>(),
        [s.title, s.form]
    );
    assert_eq!(node.id(), s.window);
    assert_eq!(node.child(&Key::from("title")), Some(s.title));
    assert_eq!(node.key(), Some(&Key::auto(0)));
    assert_eq!(s.tree.node(s.root).unwrap().key(), None);
    assert_eq!(s.tree.node(s.root).unwrap().parent(), None);
}

#[test]
fn handle_event_calls_handler_on_target() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Caption::new("a").boxed(), sender.clone());
    let root = tree.root();
    let events = log_events(&mut tree);
    sender.push(root, |widget, _system| {
        if let Some(label) = widget.downcast_mut::<Caption>() {
            label.clicks += 1;
        }
    });
    assert_eq!(tree.handle_event(queue.pop().unwrap()), Some(root));
    let label = tree
        .widget(root)
        .unwrap()
        .downcast_ref::<Caption>()
        .unwrap();
    assert_eq!(label.clicks, 1);
    assert_eq!(events.take(), [root]);
}

#[test]
fn handle_event_discards_call_for_missing_widget() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Caption::new("a").boxed(), sender.clone());
    let events = log_events(&mut tree);
    sender.push(WidgetId(99), |_, _| {});
    assert_eq!(tree.handle_event(queue.pop().unwrap()), None);
    assert_eq!(events.take(), []);
}

#[test]
fn on_event_replaces_previous_hook() {
    let (sender, queue) = event_queue(10);
    let mut tree = TestTree::new(Caption::new("a").boxed(), sender.clone());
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
    let layout = tree.reconcile_built(root, &Block::new().arc()).unwrap();
    let a = tree
        .add_child(layout, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    tree.reconcile_built(a, &Tracked::new("inner", &log).arc())
        .unwrap();
    tree.add_child(layout, "b", Tracked::new("b", &log).boxed())
        .unwrap();
    log.take();

    drop(tree);
    assert_eq!(
        log.take(),
        ["removed b", "removed inner", "removed a", "removed root"]
    );
}

#[test]
fn on_lifecycle_reports_added_and_removed_widgets() {
    let mut s = sample();
    let actions = log_lifecycle(&mut s.tree);
    let extra = s
        .tree
        .add_child(s.window, "extra", Text::new().with_text("extra").boxed())
        .unwrap();
    assert_eq!(actions.take(), [(extra, LifecycleAction::Added)]);

    let icon = s.tree.find(&path(".#0.form.#0.icon")).unwrap();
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
        .reconcile_built(s.root, &Window::new("other").arc())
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
    let mut tree = new_tree(Block::new().boxed());
    let root = tree.root();
    let old_actions = log_lifecycle(&mut tree);
    let actions = log_lifecycle(&mut tree);
    let a = tree
        .add_child(root, "a", Text::new().with_text("a").boxed())
        .unwrap();
    assert_eq!(old_actions.take(), []);
    assert_eq!(actions.take(), [(a, LifecycleAction::Added)]);
}

#[test]
fn add_child_and_remove_subtree_notify_widgets() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Block::new().boxed());
    let root = tree.root();
    let a = tree
        .add_child(root, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    assert_eq!(log.take(), ["added a"]);
    let inner = tree
        .reconcile_built(a, &Tracked::new("inner", &log).arc())
        .unwrap();
    assert_eq!(log.take(), ["added inner"]);
    tree.reconcile_built(inner, &Tracked::new("leaf", &log).arc())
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
    let mut tree = new_tree(Block::new().boxed());
    let root = tree.root();
    tree.add_child(root, "a", Text::new().with_text("a").boxed())
        .unwrap();
    let duplicate = Tracked::new("duplicate", &log).boxed();
    assert!(tree.add_child(root, "a", duplicate).is_err());
    assert_eq!(log.take(), [] as [&str; 0]);
    drop(tree);
    assert_eq!(log.take(), [] as [&str; 0]);
}

#[test]
fn unrestricted_text_size_requires_text_widget() {
    let mut tree = new_tree(Proxy::new(Text::new().with_text("a").arc()).boxed());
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
    let text = tree.find(&".#0".parse().unwrap()).unwrap();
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
    let layout = tree.reconcile_built(root, &Block::new().arc()).unwrap();
    tree.add_child(layout, "a", Tracked::new("a", &log).boxed())
        .unwrap();
    log.take();

    let TestTree { ui: tree, system } = &mut tree;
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

#[test]
fn changes_are_recorded_for_added_modified_and_removed_widgets() {
    let (sender, _receiver) = event_queue(1);
    let mut system = System::new();
    let mut tree = Tree::new(&mut system, Block::new().boxed(), sender);
    let root = tree.root();
    let window = tree
        .add_child(&mut system, root, "w", Window::new("window").boxed())
        .unwrap();
    let text = tree
        .add_child(
            &mut system,
            window,
            "t",
            Text::new().with_text("text").boxed(),
        )
        .unwrap();
    assert_eq!(
        tree.take_changes(),
        [
            Change::Added {
                id: root,
                parent: None,
                window: None,
                has_size_hint_extension: false,
                has_layout_extension: false,
            },
            Change::Added {
                id: window,
                parent: Some(root),
                window: Some(window),
                has_size_hint_extension: false,
                has_layout_extension: false,
            },
            Change::Added {
                id: text,
                parent: Some(window),
                window: Some(window),
                has_size_hint_extension: true,
                // An editable text asks to show its cursor.
                has_layout_extension: true,
            },
        ]
    );
    // The changes are taken.
    assert_eq!(tree.take_changes(), []);

    tree.widget_mut(text).unwrap();
    assert_eq!(
        tree.take_changes(),
        [Change::Modified {
            id: text,
            flags: UpdateFlags::all(),
        }]
    );
    tree.widget_mut(WidgetId::for_tests(100)).unwrap_err();
    assert_eq!(tree.take_changes(), []);

    assert_eq!(tree.call_handler(text, |_, _| Some(1)), Some(1));
    assert_eq!(
        tree.take_changes(),
        [Change::Modified {
            id: text,
            flags: UpdateFlags::all(),
        }]
    );
    // The handler has not called anything.
    assert_eq!(tree.call_handler(text, |_, _| None::<i32>), None);
    assert_eq!(
        tree.call_handler(WidgetId::for_tests(100), |_, _| Some(1)),
        None
    );
    assert_eq!(tree.take_changes(), []);

    assert_eq!(tree.call_event_handler(text, |_, _| {}), Some(text));
    assert_eq!(
        tree.take_changes(),
        [Change::Modified {
            id: text,
            flags: UpdateFlags::all(),
        }]
    );

    tree.remove_subtree(&mut system, window).unwrap();
    assert_eq!(
        tree.take_changes(),
        [
            Change::Removed {
                id: text,
                parent: None,
                window: Some(window),
            },
            Change::Removed {
                id: window,
                parent: Some(root),
                window: Some(window),
            },
        ]
    );

    tree.clear(&mut system);
    assert_eq!(
        tree.take_changes(),
        [Change::Removed {
            id: root,
            parent: None,
            window: None,
        }]
    );
}

#[test]
fn changes_are_recorded_for_reconciled_widgets() {
    let (sender, _receiver) = event_queue(1);
    let mut system = System::new();
    let mut tree = Tree::new(&mut system, Block::new().boxed(), sender);
    let root = tree.root();
    let mut reconcile = |tree: &mut Tree, widget: WidgetArc| -> WidgetId {
        let output = BuildOutput::from(widget);
        let children = tree.reconcile_built(&mut system, root, &output).unwrap();
        *children.values().next().unwrap()
    };
    let text = reconcile(&mut tree, Text::new().with_text("a").arc());
    tree.take_changes();

    assert_eq!(reconcile(&mut tree, Text::new().with_text("b").arc()), text);
    assert_eq!(
        tree.take_changes(),
        [Change::Modified {
            id: text,
            flags: UpdateFlags::data_modified,
        }]
    );
    assert_eq!(reconcile(&mut tree, Text::new().with_text("b").arc()), text);
    assert_eq!(
        tree.take_changes(),
        [Change::Modified {
            id: text,
            flags: UpdateFlags::empty(),
        }]
    );

    // A widget of another type replaces the old one.
    let layout = reconcile(&mut tree, Block::new().arc());
    assert_eq!(
        tree.take_changes(),
        [
            Change::Removed {
                id: text,
                parent: Some(root),
                window: None,
            },
            Change::Added {
                id: layout,
                parent: Some(root),
                window: None,
                has_size_hint_extension: false,
                has_layout_extension: false,
            },
        ]
    );
    tree.clear(&mut system);
}

#[test]
fn children_are_ordered_by_sorting_key_then_key() {
    let mut s = sample();
    let text = |text: &str| Text::new().with_text(text);
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("a", text("a").with_sorting_key(2).arc()),
            ("b", text("b").arc()),
            ("c", text("c").with_sorting_key(1).arc()),
            ("d", text("d").with_sorting_key(1).arc()),
            ("e", text("e").arc()),
        ],
    );
    // The children without a sorting key go first.
    assert_eq!(child_keys(&s.tree, s.window), ["b", "e", "c", "d", "a"]);
    assert_eq!(texts(&s.tree, &ids), ["b", "e", "c", "d", "a"]);
    let node = s.tree.node(s.window).unwrap();
    let iterated: Vec<(String, WidgetId)> = node
        .children()
        .iter()
        .map(|(key, id)| (key.to_string(), *id))
        .collect();
    let expected: Vec<(String, WidgetId)> = ["b", "e", "c", "d", "a"]
        .into_iter()
        .map(String::from)
        .zip(ids.iter().copied())
        .collect();
    assert_eq!(iterated, expected);
    // The key of a widget is enough to find it.
    assert_eq!(s.tree.find(&path(".#0.a")), Some(ids[4]));
    assert_eq!(node.child(&Key::from("c")), Some(ids[2]));
    assert_eq!(s.tree.path_of(ids[4]).unwrap(), path(".#0.a"));

    let dump = s.tree.dump();
    let paths: Vec<&str> = dump
        .lines()
        .map(|line| line.split_once(' ').unwrap().0)
        .collect();
    assert_eq!(
        paths,
        ["root", ".#0", ".#0.b", ".#0.e", ".#0.c", ".#0.d", ".#0.a"]
    );
}

#[test]
fn change_of_sorting_key_moves_the_widget() {
    let mut s = sample();
    assert_eq!(child_ids(&s.tree, s.window), [s.title, s.form]);
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("form", Caption::new("form").with_sorting_key(1).arc()),
            ("title", Text::new().with_text("title").arc()),
        ],
    );
    // The widgets are the same, with everything they contain.
    assert_eq!(ids, [s.title, s.form]);
    assert_eq!(child_keys(&s.tree, s.window), ["title", "form"]);
    assert_eq!(s.tree.find(&path(".#0.form.#0.name")), Some(s.name));
    assert_eq!(s.tree.len(), 7);
    let form = s.tree.widget(s.form).unwrap();
    assert_eq!(form.common().sorting_key(), Some(&Key::from(1)));

    // Another sorting key that keeps the position.
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("form", Caption::new("form").with_sorting_key(2).arc()),
            ("title", Text::new().with_text("title").arc()),
        ],
    );
    assert_eq!(ids, [s.title, s.form]);

    // "title" goes after it, and then a new widget goes between them.
    let ids = reconcile_window_children(
        &mut s,
        vec![
            (
                "title",
                Text::new().with_text("title").with_sorting_key(30).arc(),
            ),
            ("form", Caption::new("form").with_sorting_key(2).arc()),
            ("a", Text::new().with_text("a").with_sorting_key(25).arc()),
        ],
    );
    assert_eq!(ids[0], s.form);
    assert_eq!(ids[2], s.title);
    assert_eq!(child_keys(&s.tree, s.window), ["form", "a", "title"]);

    // Without the sorting keys, the widgets are in the order in which they are added.
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("title", Text::new().with_text("title").arc()),
            ("form", Caption::new("form").arc()),
        ],
    );
    assert_eq!(ids, [s.title, s.form]);
    assert_eq!(s.tree.find(&path(".#0.form.#0.name")), Some(s.name));
    assert_eq!(s.tree.len(), 7);
}

#[test]
fn widgets_with_sorting_keys_are_removed() {
    let mut s = sample();
    let text = |text: &str| Text::new().with_text(text);
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("a", text("a").with_sorting_key(3).arc()),
            ("b", text("b").with_sorting_key(2).arc()),
            ("c", text("c").with_sorting_key(1).arc()),
        ],
    );
    assert_eq!(texts(&s.tree, &ids), ["c", "b", "a"]);
    let (c, a) = (ids[0], ids[2]);
    // "b" is removed, and "a" is replaced by a widget of another type.
    let ids = reconcile_window_children(
        &mut s,
        vec![
            ("a", Caption::new("a").with_sorting_key(0).arc()),
            ("c", text("c").with_sorting_key(1).arc()),
        ],
    );
    assert_eq!(ids.len(), 2);
    assert_eq!(child_keys(&s.tree, s.window), ["a", "c"]);
    assert_eq!(ids[1], c);
    assert_ne!(ids[0], a);
    assert!(!s.tree.contains(a));
    assert_eq!(s.tree.len(), 4);

    s.tree.remove_subtree(c).unwrap();
    assert_eq!(child_keys(&s.tree, s.window), ["a"]);
    let ids = reconcile_window_children(&mut s, Vec::new());
    assert!(ids.is_empty());
    assert_eq!(s.tree.len(), 2);
}

#[test]
fn add_child_adds_after_other_children() {
    let mut s = sample();
    let first = s
        .tree
        .add_child(s.window, "a", Text::new().boxed())
        .unwrap();
    assert_eq!(child_ids(&s.tree, s.window), [s.title, s.form, first]);
    let error = s
        .tree
        .add_child(s.window, "a", Text::new().boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
    assert_eq!(child_ids(&s.tree, s.window), [s.title, s.form, first]);
}

#[test]
fn widgets_inside_removed_widget_are_removed_in_reversed_order() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(Block::new().boxed());
    let root = tree.root();
    let block = Block::new()
        .with_children([
            Tracked::new("a", &log)
                .with_sorting_key(2)
                .with_key("a")
                .arc(),
            Tracked::new("b", &log)
                .with_sorting_key(1)
                .with_key("b")
                .arc(),
        ])
        .unwrap();
    let block = tree.reconcile_built(root, &block.arc()).unwrap();
    tree.expand(block).unwrap();
    assert_eq!(child_keys(&tree, block), ["b", "a"]);
    log.take();
    tree.reconcile_built_output(root, &BuildOutput::new())
        .unwrap();
    assert_eq!(log.take(), ["removed a", "removed b"]);
}

#[test]
fn order_path_is_the_position_in_the_window() {
    let mut s = sample();
    let tree = &s.tree;
    assert_eq!(tree.order_path(s.root).unwrap(), OrderPath::default());
    assert_eq!(tree.order_path(s.window).unwrap(), OrderPath::default());
    // The path has a position for the form, its layout and the name.
    assert!(tree.order_path(s.name).unwrap() > tree.order_path(s.form_layout).unwrap());
    assert!(tree.order_path(s.form_layout).unwrap() > tree.order_path(s.form).unwrap());
    assert!(tree.order_path(WidgetId::for_tests(100)).is_err());
    // The order of the paths is the order of the widgets in the tree.
    let ordered = [s.window, s.title, s.form, s.form_layout, s.name];
    let paths: Vec<OrderPath> = ordered
        .iter()
        .map(|id| tree.order_path(*id).unwrap())
        .collect();
    assert!(paths.is_sorted(), "{paths:?}");

    reconcile_window_children(
        &mut s,
        vec![
            ("form", Caption::new("form").arc()),
            ("title", Text::new().with_text("title").arc()),
        ],
    );
    let tree = &s.tree;
    let ordered = [s.window, s.form, s.form_layout, s.name, s.title];
    let paths: Vec<OrderPath> = ordered
        .iter()
        .map(|id| tree.order_path(*id).unwrap())
        .collect();
    assert!(paths.is_sorted(), "{paths:?}");
}

#[test]
fn only_widgets_that_change_their_order_are_moved() {
    let (sender, _receiver) = event_queue(1);
    let mut system = System::new();
    let mut tree = Tree::new(&mut system, Block::new().boxed(), sender);
    let root = tree.root();
    let mut reconcile = |tree: &mut Tree, keys: &[&str]| -> Vec<WidgetId> {
        let mut output = BuildOutput::new();
        for key in keys {
            output = output.with_child(Text::new().with_key(*key).arc()).unwrap();
        }
        let children = tree.reconcile_built(&mut system, root, &output).unwrap();
        children.values().copied().collect()
    };
    // The widgets that are moved.
    let moved = |tree: &mut Tree| -> Vec<WidgetId> {
        let changes = tree.take_changes().into_iter();
        let moved = changes.filter_map(|change| match change {
            Change::Moved { id, parent, window } => {
                assert_eq!((parent, window), (root, None));
                Some(id)
            }
            _ => None,
        });
        moved.collect()
    };
    let ids = reconcile(&mut tree, &["c", "a", "b"]);
    let (c, a, b) = (ids[0], ids[1], ids[2]);
    assert_eq!(moved(&mut tree), []);

    // Widgets that are added or removed do not move the others.
    let ids = reconcile(&mut tree, &["x", "c", "y", "a", "b", "z"]);
    assert_eq!((ids[1], ids[3], ids[4]), (c, a, b));
    assert_eq!(moved(&mut tree), []);
    assert_eq!(reconcile(&mut tree, &["c", "b"]), [c, b]);
    assert_eq!(moved(&mut tree), []);

    // The widgets are kept in another order; the one that has changed its place is moved.
    let ids = reconcile(&mut tree, &["c", "b", "a", "d"]);
    let (a, d) = (ids[2], ids[3]);
    assert_eq!(moved(&mut tree), []);
    assert_eq!(reconcile(&mut tree, &["d", "c", "b", "a"]), [d, c, b, a]);
    assert_eq!(moved(&mut tree), [d]);
    assert_eq!(reconcile(&mut tree, &["d", "b", "a", "c"]), [d, b, a, c]);
    assert_eq!(moved(&mut tree), [c]);
    // A widget is moved while others are added and removed.
    let ids = reconcile(&mut tree, &["new", "c", "d", "b"]);
    assert_eq!(ids[1..], [c, d, b]);
    assert_eq!(moved(&mut tree), [c]);
    let order = |tree: &Tree| -> Vec<WidgetId> {
        let mut ids = vec![ids[0], b, c, d];
        ids.sort_by_key(|id| tree.order_path(*id).unwrap());
        ids
    };
    assert_eq!(order(&tree), ids);
    tree.clear(&mut system);
}

#[test]
fn moved_widgets_are_recorded() {
    let (sender, _receiver) = event_queue(1);
    let mut system = System::new();
    let mut tree = Tree::new(&mut system, Block::new().boxed(), sender);
    let root = tree.root();
    let window = {
        let output = BuildOutput::from(Window::new("window").arc());
        let children = tree.reconcile_built(&mut system, root, &output).unwrap();
        *children.values().next().unwrap()
    };
    let mut reconcile = |tree: &mut Tree, a: Option<i32>, b: Option<i32>| -> Vec<WidgetId> {
        let text = |sorting_key: Option<i32>| {
            let mut text = Text::new();
            text.common_mut()
                .set_sorting_key(sorting_key.map(Key::from));
            text.arc()
        };
        let output = BuildOutput::new()
            .with_child(keyed("a", text(a)))
            .unwrap()
            .with_child(keyed("b", text(b)))
            .unwrap();
        let children = tree.reconcile_built(&mut system, window, &output).unwrap();
        children.values().copied().collect()
    };
    let ids = reconcile(&mut tree, None, None);
    let (a, b) = (ids[0], ids[1]);
    tree.take_changes();
    let modified = |id: WidgetId| Change::Modified {
        id,
        flags: UpdateFlags::empty(),
    };
    // A widget whose sorting key is changed is built again: it can read the key.
    let rekeyed = |id: WidgetId| Change::Modified {
        id,
        flags: UpdateFlags::data_modified,
    };

    // Nothing is moved.
    assert_eq!(reconcile(&mut tree, None, None), [a, b]);
    assert_eq!(tree.take_changes(), [modified(a), modified(b)]);

    assert_eq!(reconcile(&mut tree, Some(1), None), [b, a]);
    let moved = |id: WidgetId| Change::Moved {
        id,
        parent: window,
        window: Some(window),
    };
    // Of the two widgets that have changed places, one is moved.
    assert_eq!(tree.take_changes(), [modified(b), rekeyed(a), moved(b)]);
    assert_eq!(reconcile(&mut tree, Some(1), None), [b, a]);
    assert_eq!(tree.take_changes(), [modified(b), modified(a)]);

    // A change of the sorting keys that keeps the order moves nothing.
    assert_eq!(reconcile(&mut tree, Some(2), Some(1)), [b, a]);
    assert_eq!(tree.take_changes(), [rekeyed(b), rekeyed(a)]);
    assert_eq!(reconcile(&mut tree, None, Some(1)), [a, b]);
    assert_eq!(tree.take_changes(), [rekeyed(a), modified(b), moved(a)]);

    // The only child of a widget cannot be moved.
    let output = BuildOutput::from(Window::new("window").with_sorting_key(1).arc());
    tree.reconcile_built(&mut system, root, &output).unwrap();
    assert_eq!(tree.take_changes(), [rekeyed(window)]);
    tree.clear(&mut system);
}
