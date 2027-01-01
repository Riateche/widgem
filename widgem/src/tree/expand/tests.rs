use {
    super::*,
    crate::{
        key::KeyPath,
        test_widgets::{
            Broken, Caption, Clicker, Flaky, Group, IdLog, LifecycleLog, Nest, Panel, Proxy,
            TestTree, Tracked, UpdateForTests, keyed, log_builds, new_tree, test_pixmap,
        },
        tree::Tree,
        ui::Ui,
        widget::{Widget, WidgetArc},
        widgets::{Block, Image, Text, Window},
    },
    tracing_test::traced_test,
};

fn build(root: impl Widget) -> TestTree {
    let mut tree = new_tree(root.boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree
}

fn layout(children: Vec<(&str, WidgetArc)>) -> Block {
    Block::new()
        .with_children(children.into_iter().map(|(key, widget)| keyed(key, widget)))
        .unwrap()
}

fn text(text: &str) -> WidgetArc {
    Text::new().with_text(text).arc()
}

fn path(text: &str) -> KeyPath {
    text.parse().unwrap()
}

fn id(tree: &Tree, text: &str) -> WidgetId {
    tree.find(&path(text))
        .unwrap_or_else(|| panic!("no widget at {text}"))
}

fn text_at(tree: &Tree, text: &str) -> String {
    tree.widget_at::<Text>(&path(text))
        .unwrap()
        .text()
        .to_owned()
}

/// Lines of `Tree::dump` reduced to the key path and the widget type.
fn shape(tree: &Tree) -> Vec<String> {
    tree.dump()
        .lines()
        .map(|line| {
            let (path, widget) = line.split_once(' ').unwrap();
            let name_end = widget.find([' ', '{']).unwrap_or(widget.len());
            format!("{path} {}", &widget[..name_end])
        })
        .collect()
}

/// Changes the build output of the root `Proxy` and runs the build pass.
fn rebuild_root(tree: &mut TestTree, content: WidgetArc) {
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content;
    tree.expand(root).unwrap();
}

fn caption_mut<'a>(tree: &'a mut Ui, text: &str) -> &'a mut Caption {
    let id = id(tree, text);
    tree.widget_mut(id).unwrap().downcast_mut().unwrap()
}

#[test]
fn text_root() {
    let tree = build(Text::new().with_text("root"));
    assert_eq!(shape(&tree), ["root Text"]);
}

#[test]
fn layout_root_with_children() {
    let tree = build(layout(vec![("a", text("A")), ("b", text("B"))]));
    assert_eq!(shape(&tree), ["root Block", ".a Text", ".b Text"]);
}

#[test]
fn building_sequence_of_one() {
    let tree = build(Proxy::new(text("leaf")));
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Text"]);
    assert_eq!(text_at(&tree, ".#0"), "leaf");
}

#[test]
fn building_sequence_of_two() {
    let tree = build(Proxy::new(Proxy::new(text("leaf")).arc()));
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Proxy", ".#0.#0 Text"]);
    assert_eq!(text_at(&tree, ".#0.#0"), "leaf");
}

#[test]
fn nested_tree_shape() {
    let tree = build(Proxy::new(
        Proxy::new(
            Window::new("window")
                .with_child(
                    Proxy::new(layout(vec![("x", text("X")), ("y", text("Y"))]).arc())
                        .with_key("key1")
                        .arc(),
                )
                .unwrap()
                .with_child(keyed("key2", text("second")))
                .unwrap()
                .arc(),
        )
        .arc(),
    ));
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Proxy",
            ".#0.#0 Window",
            ".#0.#0.key1 Proxy",
            ".#0.#0.key1.#0 Block",
            ".#0.#0.key1.#0.x Text",
            ".#0.#0.key1.#0.y Text",
            ".#0.#0.key2 Text",
        ]
    );
    assert_eq!(text_at(&tree, ".#0.#0.key1.#0.y"), "Y");
}

#[test]
fn persistent_containers_keep_their_children() {
    let tree = build(Proxy::new(
        layout(vec![("a", text("A")), ("b", Caption::new("B").arc())]).arc(),
    ));
    // The persistent `Block` still contains the children it was built with,
    // and each of them also has a separate persistent widget.
    let expected = [
        r#"root Proxy { content: Block { children: { a: Text { text: Specified("A"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }, b: Caption { text: Specified("B"), is_highlighted: Unspecified(false), clicks: 0, .. } }, .. }, .. }"#,
        r#".#0 Block { children: { a: Text { text: Specified("A"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }, b: Caption { text: Specified("B"), is_highlighted: Unspecified(false), clicks: 0, .. } }, .. }"#,
        r#".#0.a Text { text: Specified("A"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }"#,
        r#".#0.b Caption { text: Specified("B"), is_highlighted: Unspecified(false), clicks: 0, .. }"#,
        r#".#0.b.#0 Text { text: Specified("B clicks=0 highlighted=false"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }"#,
    ];
    assert_eq!(tree.dump().lines().collect::<Vec<_>>(), expected);
}

#[test]
fn all_built_widgets_become_children() {
    let group = Group::new([
        keyed("b", Caption::new("B").arc()),
        keyed("c", text("C")),
        keyed("d", Group::empty().arc()),
    ]);
    let mut tree = build(layout(vec![("a", text("A")), ("group", group.arc())]));
    assert_eq!(
        shape(&tree),
        [
            "root Block",
            ".a Text",
            ".group Group",
            ".group.b Caption",
            ".group.b.#0 Text",
            ".group.c Text",
            ".group.d Group",
        ]
    );

    // A widget that has built nothing is not built again
    // until it is modified.
    let builds = log_builds(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(builds.take(), [root]);
}

#[test]
fn built_children_are_reconciled_by_key() {
    let group = |items| Proxy::new(Group::new(items).arc());
    let mut tree = build(group(vec![
        keyed("a", text("A")),
        keyed("b", Caption::new("B").arc()),
        keyed("c", text("C")),
    ]));
    let (a, b, b_text) = (
        id(&tree, ".#0.a"),
        id(&tree, ".#0.b"),
        id(&tree, ".#0.b.#0"),
    );
    let root = tree.root();

    let new = group(vec![
        keyed("d", text("D")),
        keyed("b", Caption::new("B2").arc()),
        keyed("a", Caption::new("A2").arc()),
    ]);
    tree.widget_mut(root)
        .unwrap()
        .update_for_tests(&new)
        .unwrap();
    tree.expand(root).unwrap();
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Group",
            ".#0.d Text",
            ".#0.b Caption",
            ".#0.b.#0 Text",
            ".#0.a Caption",
            ".#0.a.#0 Text",
        ]
    );
    // "a" has another type and is replaced, "b" is updated, "c" is removed.
    assert!(!tree.contains(a));
    assert_eq!(id(&tree, ".#0.b"), b);
    assert_eq!(id(&tree, ".#0.b.#0"), b_text);
    assert_eq!(
        tree.widget_at::<Text>(&".#0.b.#0".parse().unwrap())
            .unwrap()
            .text(),
        "B2 clicks=0 highlighted=false"
    );
}

#[test]
fn unchanged_output_keeps_all_widgets() {
    let content = || layout(vec![("a", text("A")), ("b", Caption::new("B").arc())]).arc();
    let mut tree = build(Proxy::new(content()));
    let before = tree.dump();
    let ids = [
        id(&tree, ".#0"),
        id(&tree, ".#0.a"),
        id(&tree, ".#0.b"),
        id(&tree, ".#0.b.#0"),
    ];

    rebuild_root(&mut tree, content());
    assert_eq!(tree.dump(), before);
    let ids_after = [
        id(&tree, ".#0"),
        id(&tree, ".#0.a"),
        id(&tree, ".#0.b"),
        id(&tree, ".#0.b.#0"),
    ];
    assert_eq!(ids_after, ids);
}

#[test]
fn required_property_change_is_propagated() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Caption::new("old").arc())]).arc(),
    ));
    let label = id(&tree, ".#0.a");
    let leaf = id(&tree, ".#0.a.#0");

    rebuild_root(
        &mut tree,
        layout(vec![("a", Caption::new("new").arc())]).arc(),
    );
    assert_eq!(id(&tree, ".#0.a"), label);
    assert_eq!(id(&tree, ".#0.a.#0"), leaf);
    assert_eq!(text_at(&tree, ".#0.a.#0"), "new clicks=0 highlighted=false");
}

#[test]
fn child_added() {
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).arc()));
    let a = id(&tree, ".#0.a");

    rebuild_root(
        &mut tree,
        layout(vec![("a", text("A")), ("b", Caption::new("B").arc())]).arc(),
    );
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Block",
            ".#0.a Text",
            ".#0.b Caption",
            ".#0.b.#0 Text"
        ]
    );
    assert_eq!(id(&tree, ".#0.a"), a);
}

#[test]
fn child_removed_with_its_subtree() {
    let mut tree = build(Proxy::new(
        layout(vec![
            ("a", text("A")),
            ("b", Caption::new("B").arc()),
            ("c", text("C")),
        ])
        .arc(),
    ));
    let a = id(&tree, ".#0.a");
    let b = id(&tree, ".#0.b");
    let b_leaf = id(&tree, ".#0.b.#0");
    let c = id(&tree, ".#0.c");

    rebuild_root(
        &mut tree,
        layout(vec![("a", text("A")), ("c", text("C"))]).arc(),
    );
    assert_eq!(
        shape(&tree),
        ["root Proxy", ".#0 Block", ".#0.a Text", ".#0.c Text"]
    );
    assert_eq!(id(&tree, ".#0.a"), a);
    assert_eq!(id(&tree, ".#0.c"), c);
    assert!(!tree.contains(b));
    assert!(!tree.contains(b_leaf));
    assert_eq!(tree.len(), 4);
}

#[test]
fn children_are_in_the_order_in_which_they_are_added() {
    let mut tree = build(Proxy::new(
        layout(vec![("b", text("B")), ("c", text("C")), ("a", text("A"))]).arc(),
    ));
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Block",
            ".#0.b Text",
            ".#0.c Text",
            ".#0.a Text",
        ]
    );
    let ids = [id(&tree, ".#0.a"), id(&tree, ".#0.b"), id(&tree, ".#0.c")];

    // Adding the same children in another order moves the widgets and keeps them.
    rebuild_root(
        &mut tree,
        layout(vec![("c", text("C")), ("a", text("A")), ("b", text("B"))]).arc(),
    );
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Block",
            ".#0.c Text",
            ".#0.a Text",
            ".#0.b Text",
        ]
    );
    assert_eq!(
        [id(&tree, ".#0.a"), id(&tree, ".#0.b"), id(&tree, ".#0.c")],
        ids
    );
}

#[test]
fn child_type_changed() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Caption::new("label").arc()), ("b", text("B"))]).arc(),
    ));
    let a = id(&tree, ".#0.a");
    let a_leaf = id(&tree, ".#0.a.#0");
    let b = id(&tree, ".#0.b");

    rebuild_root(
        &mut tree,
        layout(vec![
            ("a", Image::new(test_pixmap()).arc()),
            ("b", text("B")),
        ])
        .arc(),
    );
    assert_eq!(
        shape(&tree),
        ["root Proxy", ".#0 Block", ".#0.a Image", ".#0.b Text"]
    );
    assert_ne!(id(&tree, ".#0.a"), a);
    assert!(!tree.contains(a));
    assert!(!tree.contains(a_leaf));
    assert_eq!(id(&tree, ".#0.b"), b);
}

#[test]
fn build_output_type_changed() {
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).arc()));
    let old_output = id(&tree, ".#0");
    let old_child = id(&tree, ".#0.a");

    rebuild_root(&mut tree, Caption::new("label").arc());
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Caption", ".#0.#0 Text"]);
    assert!(!tree.contains(old_output));
    assert!(!tree.contains(old_child));

    rebuild_root(&mut tree, text("plain"));
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Text"]);
    assert_eq!(tree.len(), 2);
}

#[test]
fn internal_state_survives_update_of_same_type() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Caption::new("old").arc())]).arc(),
    ));
    caption_mut(&mut tree, ".#0.a").clicks = 3;

    rebuild_root(
        &mut tree,
        layout(vec![("a", Caption::new("new").arc())]).arc(),
    );
    assert_eq!(text_at(&tree, ".#0.a.#0"), "new clicks=3 highlighted=false");
}

#[test]
fn internal_state_is_lost_when_type_changes() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Caption::new("label").arc())]).arc(),
    ));
    caption_mut(&mut tree, ".#0.a").clicks = 3;

    rebuild_root(&mut tree, layout(vec![("a", text("not a label"))]).arc());
    rebuild_root(
        &mut tree,
        layout(vec![("a", Caption::new("label").arc())]).arc(),
    );
    assert_eq!(
        text_at(&tree, ".#0.a.#0"),
        "label clicks=0 highlighted=false"
    );
}

#[test]
fn internal_state_is_lost_when_key_changes() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Caption::new("label").arc())]).arc(),
    ));
    caption_mut(&mut tree, ".#0.a").clicks = 3;

    rebuild_root(
        &mut tree,
        layout(vec![("b", Caption::new("label").arc())]).arc(),
    );
    assert_eq!(
        text_at(&tree, ".#0.b.#0"),
        "label clicks=0 highlighted=false"
    );
}

#[test]
fn unspecified_property_keeps_value_set_by_widget() {
    let mut tree = build(Proxy::new(Caption::new("label").arc()));
    caption_mut(&mut tree, ".#0")
        .is_highlighted
        .set_or_emit(true);

    rebuild_root(&mut tree, Caption::new("label").arc());
    assert!(caption_mut(&mut tree, ".#0").is_highlighted());

    // The change is built when the label itself is expanded.
    let label = id(&tree, ".#0");
    tree.expand(label).unwrap();
    assert_eq!(text_at(&tree, ".#0.#0"), "label clicks=0 highlighted=true");
}

#[test]
fn specified_property_is_locked_and_reset_when_no_longer_specified() {
    let mut tree = build(Proxy::new(Caption::new("label").arc()));
    caption_mut(&mut tree, ".#0")
        .is_highlighted
        .set_or_emit(true);

    // Specified: overrides the value set by the widget and locks it.
    rebuild_root(
        &mut tree,
        Caption::new("label").with_highlighted(false).arc(),
    );
    assert_eq!(text_at(&tree, ".#0.#0"), "label clicks=0 highlighted=false");
    caption_mut(&mut tree, ".#0")
        .is_highlighted
        .set_or_emit(true);
    assert!(!caption_mut(&mut tree, ".#0").is_highlighted());

    rebuild_root(
        &mut tree,
        Caption::new("label").with_highlighted(true).arc(),
    );
    assert_eq!(text_at(&tree, ".#0.#0"), "label clicks=0 highlighted=true");

    // No longer specified: reset to default and unlocked.
    rebuild_root(&mut tree, Caption::new("label").arc());
    assert_eq!(text_at(&tree, ".#0.#0"), "label clicks=0 highlighted=false");
    caption_mut(&mut tree, ".#0")
        .is_highlighted
        .set_or_emit(true);
    assert!(caption_mut(&mut tree, ".#0").is_highlighted());
}

#[test]
fn expanding_a_nested_widget_updates_only_its_subtree() {
    let mut tree = build(Proxy::new(
        layout(vec![
            ("a", Caption::new("A").arc()),
            ("b", Caption::new("B").arc()),
        ])
        .arc(),
    ));
    let a = id(&tree, ".#0.a");
    caption_mut(&mut tree, ".#0.a").clicks = 1;
    caption_mut(&mut tree, ".#0.b").clicks = 1;

    tree.expand(a).unwrap();
    assert_eq!(text_at(&tree, ".#0.a.#0"), "A clicks=1 highlighted=false");
    // "b" was changed too, but it was not built.
    assert_eq!(text_at(&tree, ".#0.b.#0"), "B clicks=0 highlighted=false");
}

#[test]
fn nested_children_are_reconciled_level_by_level() {
    let content = |inner: &str| {
        layout(vec![(
            "outer",
            layout(vec![("inner", Caption::new(inner).arc())]).arc(),
        )])
        .arc()
    };
    let mut tree = build(Proxy::new(content("old")));
    let inner = id(&tree, ".#0.outer.inner");
    caption_mut(&mut tree, ".#0.outer.inner").clicks = 2;

    rebuild_root(&mut tree, content("new"));
    assert_eq!(id(&tree, ".#0.outer.inner"), inner);
    assert_eq!(
        text_at(&tree, ".#0.outer.inner.#0"),
        "new clicks=2 highlighted=false"
    );
}

#[test]
fn build_error_leaves_new_widget_without_successor() {
    let tree = build(Proxy::new(
        layout(vec![
            ("after", Caption::new("also fine").arc()),
            ("bad", Flaky::failing("bad").arc()),
            ("ok", Caption::new("fine").arc()),
        ])
        .arc(),
    ));
    // The failed widget is stored but has no children; its siblings are expanded.
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Block",
            ".#0.after Caption",
            ".#0.after.#0 Text",
            ".#0.bad Flaky",
            ".#0.ok Caption",
            ".#0.ok.#0 Text",
        ]
    );
    assert!(tree.children(id(&tree, ".#0.bad")).unwrap().is_empty());
}

#[test]
fn build_error_keeps_previously_derived_widgets() {
    let content = |flaky: Flaky, label: &str| {
        layout(vec![
            ("flaky", Proxy::new(flaky.arc()).arc()),
            ("label", Caption::new(label).arc()),
        ])
        .arc()
    };
    let mut tree = build(Proxy::new(content(Flaky::new("v1"), "old")));
    assert_eq!(text_at(&tree, ".#0.flaky.#0.#0"), "v1");
    let flaky = id(&tree, ".#0.flaky.#0");
    let leaf = id(&tree, ".#0.flaky.#0.#0");

    // The widget itself is updated, but everything below it stays as it was.
    rebuild_root(&mut tree, content(Flaky::failing("v2"), "new"));
    assert_eq!(id(&tree, ".#0.flaky.#0"), flaky);
    assert_eq!(id(&tree, ".#0.flaky.#0.#0"), leaf);
    let flaky_widget = tree.widget_at::<Flaky>(&path(".#0.flaky.#0")).unwrap();
    assert_eq!(flaky_widget.text, "v2");
    assert!(flaky_widget.fail);
    assert_eq!(text_at(&tree, ".#0.flaky.#0.#0"), "v1");
    // The rest of the tree is updated.
    assert_eq!(
        text_at(&tree, ".#0.label.#0"),
        "new clicks=0 highlighted=false"
    );
    assert_eq!(tree.len(), 7);

    // Building succeeds again.
    rebuild_root(&mut tree, content(Flaky::new("v3"), "new"));
    assert_eq!(id(&tree, ".#0.flaky.#0.#0"), leaf);
    assert_eq!(text_at(&tree, ".#0.flaky.#0.#0"), "v3");
}

#[test]
fn build_error_of_start_widget_is_tolerated() {
    let mut tree = build(Flaky::new("v1"));
    let root = tree.root();
    let flaky = tree.widget_mut(root).unwrap();
    flaky.downcast_mut::<Flaky>().unwrap().fail = true;
    tree.expand(root).unwrap();
    assert_eq!(shape(&tree), ["root Flaky", ".#0 Text"]);
    assert_eq!(text_at(&tree, ".#0"), "v1");
}

#[test]
fn duplicate_child_key_in_build_is_a_build_error() {
    let tree = build(Proxy::new(layout(vec![("bad", Broken::new().arc())]).arc()));
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Block", ".#0.bad Broken"]);
}

#[traced_test]
#[test]
fn build_error_is_logged_as_warning() {
    let _tree = build(Proxy::new(
        layout(vec![
            ("broken", Broken::new().arc()),
            ("flaky", Flaky::failing("v1").arc()),
        ])
        .arc(),
    ));
    logs_assert(|lines: &[&str]| {
        let expected = [
            (
                r#"failed to build widget: cannot build "v1""#,
                "path=.#0.flaky id=",
            ),
            (
                "failed to build widget: duplicate child key a",
                "path=.#0.broken id=",
            ),
        ];
        for (message, path) in expected {
            let found = lines
                .iter()
                .any(|line| line.contains("WARN") && line.contains(message) && line.contains(path));
            if !found {
                return Err(format!(
                    "missing warning {message:?} with {path:?} in {lines:#?}"
                ));
            }
        }
        if lines.len() != expected.len() {
            return Err(format!("unexpected number of log lines: {lines:#?}"));
        }
        Ok(())
    });
}

#[test]
fn expand_reports_missing_start_widget() {
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).arc()));
    let a = id(&tree, ".#0.a");
    rebuild_root(&mut tree, layout(vec![]).arc());
    let error = tree.expand(a).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} not found"));
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 100_000;
    // Each level is a `Nest` and the `Block` it builds;
    // the last `Nest` builds a `Text` instead.
    let mut tree = build(Nest::new(DEPTH));
    assert_eq!(tree.len(), 2 * DEPTH + 2);
    let root = tree.root();

    // Follow the tree down to the leaf.
    let mut leaf = root;
    let mut steps = 0;
    while let Some(next) = tree.children(leaf).unwrap().values().next().copied() {
        leaf = next;
        steps += 1;
    }
    assert_eq!(steps, 2 * DEPTH + 1);
    assert_eq!(tree.depth(leaf).unwrap(), 2 * DEPTH + 1);
    let leaf_text = tree.widget(leaf).unwrap().downcast_ref::<Text>().unwrap();
    assert_eq!(leaf_text.text(), "leaf");

    // Reconcile the whole tree with identical output.
    tree.expand(root).unwrap();
    assert_eq!(tree.len(), 2 * DEPTH + 2);
    assert!(tree.contains(leaf));

    // Shrink it.
    tree.widget_mut(root)
        .unwrap()
        .downcast_mut::<Nest>()
        .unwrap()
        .depth
        .specify(2);
    tree.expand(root).unwrap();
    assert_eq!(
        shape(&tree),
        [
            "root Nest",
            ".#0 Block",
            ".#0.next Nest",
            ".#0.next.#0 Block",
            ".#0.next.#0.next Nest",
            ".#0.next.#0.next.#0 Text",
        ]
    );
    assert!(!tree.contains(leaf));
}

struct PanelTree {
    tree: TestTree,
    panel: WidgetId,
    clicker: WidgetId,
    /// Widgets built after the initial expansion.
    builds: IdLog,
}

/// Returns an expanded tree of a `Panel` (see `test_widgets`).
fn panel_tree() -> PanelTree {
    let mut tree = build(Panel::new());
    PanelTree {
        panel: tree.root(),
        clicker: id(&tree, ".#0.clicker"),
        builds: log_builds(&mut tree),
        tree,
    }
}

#[test]
fn on_build_reports_built_widgets_in_order() {
    let mut tree = new_tree(Panel::new().boxed());
    let builds = log_builds(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    // Every widget is built, in the order of the tree.
    let expected = [
        "root",
        ".#0",
        ".#0.clicker",
        ".#0.clicker.#0",
        ".#0.clicker.#0.text",
        ".#0.summary",
    ];
    assert_eq!(builds.take(), expected.map(|path| id(&tree, path)));
    assert_eq!(builds.take(), []);
}

#[test]
fn on_build_reports_failed_build() {
    let mut tree = new_tree(Flaky::failing("a").boxed());
    let builds = log_builds(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(builds.take(), [root]);
}

#[test]
fn on_build_replaces_previous_hook() {
    let mut s = panel_tree();
    let builds = log_builds(&mut s.tree);
    s.tree.expand(s.clicker).unwrap();
    assert_eq!(s.builds.take(), []);
    assert_eq!(builds.take(), [s.clicker, id(&s.tree, ".#0.clicker.#0")]);
}

#[test]
fn unmodified_successor_is_not_expanded() {
    let mut s = panel_tree();
    // The panel builds a layout with new children, so the layout is built again.
    // It builds an equal clicker, so the clicker is not built again.
    s.tree.expand(s.panel).unwrap();
    assert_eq!(s.builds.take(), [s.panel, id(&s.tree, ".#0")]);
}

#[test]
fn modified_successor_is_expanded() {
    let mut tree = build(Proxy::new(Caption::new("a").arc()));
    let builds = log_builds(&mut tree);
    let root = tree.root();
    let label = id(&tree, ".#0");

    rebuild_root(&mut tree, Caption::new("b").arc());
    // The label builds another text, which modifies the persistent text.
    assert_eq!(builds.take(), [root, label, id(&tree, ".#0.#0")]);
    assert_eq!(text_at(&tree, ".#0.#0"), "b clicks=0 highlighted=false");

    // An equal label does not modify the persistent one.
    rebuild_root(&mut tree, Caption::new("b").arc());
    assert_eq!(builds.take(), [root]);
}

#[test]
fn unmodified_child_is_not_expanded() {
    let content = |b: &str| {
        layout(vec![
            ("a", Caption::new("a").arc()),
            ("b", Caption::new(b).arc()),
        ])
        .arc()
    };
    let mut tree = build(Proxy::new(content("b")));
    let builds = log_builds(&mut tree);
    rebuild_root(&mut tree, content("b2"));
    let expected = ["root", ".#0", ".#0.b", ".#0.b.#0"];
    assert_eq!(builds.take(), expected.map(|path| id(&tree, path)));
    assert_eq!(text_at(&tree, ".#0.b.#0"), "b2 clicks=0 highlighted=false");
}

#[test]
fn state_change_is_built_only_when_the_widget_is_expanded() {
    let mut tree = build(Proxy::new(Caption::new("a").arc()));
    let root = tree.root();
    let label = id(&tree, ".#0");
    caption_mut(&mut tree, ".#0").clicks = 5;
    // The root builds an equal label, so the label is not expanded.
    tree.expand(root).unwrap();
    assert_eq!(text_at(&tree, ".#0.#0"), "a clicks=0 highlighted=false");
    tree.expand(label).unwrap();
    assert_eq!(text_at(&tree, ".#0.#0"), "a clicks=5 highlighted=false");
}

#[test]
fn widget_that_was_never_built_is_expanded_again() {
    let mut tree = build(Proxy::new(Flaky::failing("a").arc()));
    let builds = log_builds(&mut tree);
    let root = tree.root();
    let flaky = id(&tree, ".#0");
    // The flaky widget is not modified, but it has not been built successfully yet.
    tree.expand(root).unwrap();
    assert_eq!(builds.take(), [root, flaky]);
}

#[test]
fn expand_many_expands_each_widget_once() {
    let mut tree = build(Proxy::new(Caption::new("a").arc()));
    let builds = log_builds(&mut tree);
    let root = tree.root();
    let label = id(&tree, ".#0");
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = Caption::new("b").arc();
    // The expansion of the root includes the modified label.
    tree.expand_many([label, root, label, root]).unwrap();
    assert_eq!(builds.take(), [root, label, id(&tree, ".#0.#0")]);
}

#[test]
fn expand_many_expands_shallowest_first() {
    let mut s = panel_tree();
    // The expansion of the panel does not include the unmodified clicker.
    s.tree.expand_many([s.clicker, s.panel]).unwrap();
    let expected = ["root", ".#0", ".#0.clicker", ".#0.clicker.#0"];
    assert_eq!(s.builds.take(), expected.map(|path| id(&s.tree, path)));
}

#[test]
fn expand_many_expands_only_specified_subtrees() {
    let mut s = panel_tree();
    s.tree.expand_many([s.clicker]).unwrap();
    assert_eq!(s.builds.take(), [s.clicker, id(&s.tree, ".#0.clicker.#0")]);

    s.tree.expand_many([]).unwrap();
    assert_eq!(s.builds.take(), []);
}

#[test]
fn expand_many_applies_changes() {
    let mut s = panel_tree();
    s.tree
        .widget_mut(s.clicker)
        .unwrap()
        .downcast_mut::<Clicker>()
        .unwrap()
        .clicks = 3;
    s.tree.expand_many([s.clicker]).unwrap();
    assert_eq!(
        text_at(&s.tree, ".#0.clicker.#0.text"),
        r#"clicks=3 typed="""#
    );
}

#[test]
fn expand_many_skips_missing_and_removed_widgets() {
    let mut s = panel_tree();
    let panel = s.tree.widget_mut(s.panel).unwrap();
    panel.downcast_mut::<Panel>().unwrap().clicker_hidden = true;
    // The expansion of the panel removes the clicker.
    s.tree.expand_many([s.clicker, s.panel]).unwrap();
    assert!(!s.tree.contains(s.clicker));
    assert_eq!(s.builds.take(), [s.panel, id(&s.tree, ".#0")]);

    s.tree.expand_many([s.clicker]).unwrap();
    assert_eq!(s.builds.take(), []);
}

#[test]
fn expand_many_reaches_widget_below_failed_build() {
    let mut s = panel_tree();
    let panel = s.tree.widget_mut(s.panel).unwrap();
    panel.downcast_mut::<Panel>().unwrap().fail = true;
    // The panel fails to build, so its expansion does not include the clicker.
    s.tree.expand_many([s.clicker, s.panel]).unwrap();
    assert_eq!(
        s.builds.take(),
        [s.panel, s.clicker, id(&s.tree, ".#0.clicker.#0")]
    );
}

const NO_CALLS: [&str; 0] = [];

#[test]
fn added_is_called_for_each_new_widget() {
    let log = LifecycleLog::default();
    let a = Tracked::new("a", &log).with_content(Tracked::new("inner", &log).arc());
    let tree = build(Proxy::new(
        layout(vec![("a", a.arc()), ("b", Tracked::new("b", &log).arc())]).arc(),
    ));
    assert_eq!(log.take(), ["added a", "added b", "added inner"]);
    assert_eq!(text_at(&tree, ".#0.a.#0.#0"), "inner");
}

#[test]
fn children_are_created_and_built_in_their_order_and_removed_in_reversed_order() {
    let log = LifecycleLog::default();
    let tracked = |name: &str| Tracked::new(name, &log);
    // The keys of the widgets do not matter.
    let content = layout(vec![
        ("c", tracked("c").arc()),
        ("d", tracked("d").with_sorting_key(1).arc()),
        ("b", tracked("b").arc()),
        ("a", tracked("a").arc()),
    ]);
    let mut tree = new_tree(Proxy::new(content.arc()).boxed());
    let builds = log_builds(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(log.take(), ["added c", "added b", "added a", "added d"]);
    let expected = [
        "root", ".#0", ".#0.c", ".#0.c.#0", ".#0.b", ".#0.b.#0", ".#0.a", ".#0.a.#0", ".#0.d",
        ".#0.d.#0",
    ];
    assert_eq!(builds.take(), expected.map(|path| id(&tree, path)));

    // The widgets that are no longer present are removed first, the last one first.
    rebuild_root(
        &mut tree,
        layout(vec![
            ("new", tracked("new").arc()),
            ("a", tracked("a").arc()),
            ("first", tracked("first").with_sorting_key(0).arc()),
        ])
        .arc(),
    );
    assert_eq!(
        log.take(),
        [
            "removed d",
            "removed b",
            "removed c",
            "added new",
            "added first"
        ]
    );
    let built: Vec<String> = builds
        .take()
        .into_iter()
        .map(|id| tree.path_of(id).unwrap().to_string())
        .collect();
    assert_eq!(
        built,
        [
            "root",
            ".#0",
            ".#0.new",
            ".#0.new.#0",
            ".#0.first",
            ".#0.first.#0"
        ]
    );
}

#[test]
fn update_is_not_reported_as_added_or_removed() {
    let log = LifecycleLog::default();
    let mut tree = build(Proxy::new(
        layout(vec![("a", Tracked::new("a", &log).arc())]).arc(),
    ));
    let a = id(&tree, ".#0.a");
    log.take();

    // The persistent widget is updated from a new built value, which is then discarded.
    rebuild_root(
        &mut tree,
        layout(vec![("a", Tracked::new("renamed", &log).arc())]).arc(),
    );
    assert_eq!(id(&tree, ".#0.a"), a);
    assert_eq!(text_at(&tree, ".#0.a.#0"), "renamed");
    assert_eq!(log.take(), NO_CALLS);

    // An unchanged built value is discarded as well.
    rebuild_root(
        &mut tree,
        layout(vec![("a", Tracked::new("renamed", &log).arc())]).arc(),
    );
    assert_eq!(log.take(), NO_CALLS);
}

#[test]
fn removed_is_called_for_removed_child_and_its_subtree() {
    let log = LifecycleLog::default();
    let a = Tracked::new("a", &log).with_content(Tracked::new("inner", &log).arc());
    let mut tree = build(Proxy::new(
        layout(vec![("a", a.arc()), ("b", Tracked::new("b", &log).arc())]).arc(),
    ));
    log.take();

    rebuild_root(
        &mut tree,
        layout(vec![("b", Tracked::new("b", &log).arc())]).arc(),
    );
    assert_eq!(log.take(), ["removed inner", "removed a"]);
    assert_eq!(
        shape(&tree),
        ["root Proxy", ".#0 Block", ".#0.b Tracked", ".#0.b.#0 Text"]
    );
}

#[test]
fn type_change_removes_old_widget_and_adds_new_one() {
    let log = LifecycleLog::default();
    let old = Tracked::new("old", &log).with_content(Tracked::new("inner", &log).arc());
    let mut tree = build(Proxy::new(layout(vec![("a", old.arc())]).arc()));
    log.take();

    // A child is replaced by a widget of another type.
    rebuild_root(&mut tree, layout(vec![("a", text("A"))]).arc());
    assert_eq!(log.take(), ["removed inner", "removed old"]);
    rebuild_root(
        &mut tree,
        layout(vec![("a", Tracked::new("new", &log).arc())]).arc(),
    );
    assert_eq!(log.take(), ["added new"]);

    // The same for a built widget.
    rebuild_root(&mut tree, Tracked::new("output", &log).arc());
    assert_eq!(log.take(), ["removed new", "added output"]);
    rebuild_root(&mut tree, text("plain"));
    assert_eq!(log.take(), ["removed output"]);
}

#[test]
fn key_change_removes_old_widget_and_adds_new_one() {
    let log = LifecycleLog::default();
    let mut tree = build(Proxy::new(
        layout(vec![("a", Tracked::new("first", &log).arc())]).arc(),
    ));
    log.take();

    rebuild_root(
        &mut tree,
        layout(vec![("b", Tracked::new("second", &log).arc())]).arc(),
    );
    assert_eq!(log.take(), ["removed first", "added second"]);
}

#[traced_test]
#[test]
fn added_and_removed_errors_are_logged_as_warnings() {
    let log = LifecycleLog::default();
    let mut tree = build(Proxy::new(
        layout(vec![("a", Tracked::new("a", &log).failing().arc())]).arc(),
    ));
    // The widget is added and built anyway.
    assert_eq!(text_at(&tree, ".#0.a.#0"), "a");
    assert!(logs_contain("`added` handler failed: cannot add \"a\""));

    rebuild_root(&mut tree, layout(vec![]).arc());
    assert_eq!(shape(&tree), ["root Proxy", ".#0 Block"]);
    assert!(logs_contain(
        "`removed` handler failed: cannot remove \"a\""
    ));
    assert_eq!(log.take(), ["added a", "removed a"]);
}

#[test]
fn children_without_key_are_reconciled_by_position() {
    let group = |items: Vec<WidgetArc>| Proxy::new(Group::new(items).arc());
    let mut tree = build(group(vec![text("A"), text("B")]));
    assert_eq!(
        shape(&tree),
        ["root Proxy", ".#0 Group", ".#0.#0 Text", ".#0.#1 Text"]
    );
    let (a, b) = (id(&tree, ".#0.#0"), id(&tree, ".#0.#1"));
    let root = tree.root();

    // A child with a key doesn't change the keys of the children without a key.
    let new = group(vec![text("A2"), keyed("k", text("K")), text("B2")]);
    tree.widget_mut(root)
        .unwrap()
        .update_for_tests(&new)
        .unwrap();
    tree.expand(root).unwrap();
    assert_eq!(
        shape(&tree),
        [
            "root Proxy",
            ".#0 Group",
            ".#0.#0 Text",
            ".#0.k Text",
            ".#0.#1 Text"
        ]
    );
    assert_eq!(id(&tree, ".#0.#0"), a);
    assert_eq!(id(&tree, ".#0.#1"), b);
    assert_eq!(text_at(&tree, ".#0.#0"), "A2");
    assert_eq!(text_at(&tree, ".#0.#1"), "B2");
    let k = id(&tree, ".#0.k");

    // A child without a key that is added before the others takes the place
    // of the first of them; the child with a key keeps its widget.
    let new = group(vec![text("new"), text("A3"), keyed("k", text("K2"))]);
    tree.widget_mut(root)
        .unwrap()
        .update_for_tests(&new)
        .unwrap();
    tree.expand(root).unwrap();
    assert_eq!(id(&tree, ".#0.#0"), a);
    assert_eq!(id(&tree, ".#0.#1"), b);
    assert_eq!(id(&tree, ".#0.k"), k);
    assert_eq!(text_at(&tree, ".#0.#0"), "new");
    assert_eq!(text_at(&tree, ".#0.#1"), "A3");
    assert_eq!(text_at(&tree, ".#0.k"), "K2");
}

#[test]
fn new_key_means_new_widget() {
    let group = |items: Vec<WidgetArc>| Proxy::new(Group::new(items).arc());
    let mut tree = build(group(vec![keyed("a", text("A")), text("B")]));
    let (a, b) = (id(&tree, ".#0.a"), id(&tree, ".#0.#0"));
    let root = tree.root();

    let new = group(vec![keyed("c", text("A")), keyed("b", text("B"))]);
    tree.widget_mut(root)
        .unwrap()
        .update_for_tests(&new)
        .unwrap();
    tree.expand(root).unwrap();
    assert_eq!(
        shape(&tree),
        ["root Proxy", ".#0 Group", ".#0.c Text", ".#0.b Text"]
    );
    assert!(!tree.contains(a));
    assert!(!tree.contains(b));
}
