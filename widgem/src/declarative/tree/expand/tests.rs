use {
    super::*,
    crate::declarative::{
        key::KeyPath,
        test_widgets::{Broken, Flaky, Label, Nest, Proxy},
        tree::Tree,
        widget::{Widget, WidgetBox},
        widgets::{Image, Layout, Text, WidgetVec, Window},
    },
    tracing_test::traced_test,
};

fn build(root: impl Widget) -> Tree {
    let mut tree = Tree::new(root.boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree
}

fn layout(children: Vec<(&str, WidgetBox)>) -> Layout {
    let mut layout = Layout::new();
    for (key, widget) in children {
        layout = layout.with_child(key, widget).unwrap();
    }
    layout
}

fn text(text: &str) -> WidgetBox {
    Text::new(text).boxed()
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

/// Changes the render output of the root `Proxy` and runs the render pass.
fn rerender_root(tree: &mut Tree, content: WidgetBox) {
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content;
    tree.expand(root).unwrap();
}

fn label_mut<'a>(tree: &'a mut Tree, text: &str) -> &'a mut Label {
    let id = id(tree, text);
    tree.widget_mut(id).unwrap().downcast_mut().unwrap()
}

#[test]
fn atomic_root_without_children() {
    let tree = build(Text::new("root"));
    assert_eq!(shape(&tree), ["/ Text"]);
}

#[test]
fn atomic_root_with_children() {
    let tree = build(layout(vec![("a", text("A")), ("b", text("B"))]));
    assert_eq!(shape(&tree), ["/ Layout", "/.a Text", "/.b Text"]);
}

#[test]
fn rendering_sequence_of_one() {
    let tree = build(Proxy::new(text("leaf")));
    assert_eq!(shape(&tree), ["/ Proxy", "/@ Text"]);
    assert_eq!(text_at(&tree, "/@"), "leaf");
}

#[test]
fn rendering_sequence_of_two() {
    let tree = build(Proxy::new(Proxy::new(text("leaf")).boxed()));
    assert_eq!(shape(&tree), ["/ Proxy", "/@ Proxy", "/@@ Text"]);
    assert_eq!(text_at(&tree, "/@@"), "leaf");
}

#[test]
fn nested_tree_shape() {
    let tree = build(Proxy::new(
        Proxy::new(
            Window::new("window")
                .with_child(
                    "key1",
                    Proxy::new(layout(vec![("x", text("X")), ("y", text("Y"))]).boxed()).boxed(),
                )
                .unwrap()
                .with_child("key2", text("second"))
                .unwrap()
                .boxed(),
        )
        .boxed(),
    ));
    assert_eq!(
        shape(&tree),
        [
            "/ Proxy",
            "/@ Proxy",
            "/@@ Window",
            "/@@.key1 Proxy",
            "/@@.key1@ Layout",
            "/@@.key1@.x Text",
            "/@@.key1@.y Text",
            "/@@.key2 Text",
        ]
    );
    assert_eq!(text_at(&tree, "/@@.key1@.y"), "Y");
}

#[test]
fn children_are_moved_out_of_persistent_containers() {
    let tree = build(Proxy::new(
        layout(vec![("a", text("A")), ("b", Label::new("B").boxed())])
            .with_padding(10)
            .boxed(),
    ));
    // The ephemeral `Layout` stored in the property of `Proxy` still contains its children,
    // while the children of the persistent `Layout` are separate persistent widgets.
    let expected = [
        r#"/ Proxy { content: Layout { direction: Unspecified(Column), padding: Specified(10), children: {"a": Text { text: "A" }, "b": Label { text: "B", highlighted: Unspecified(false), clicks: 0 }} } }"#,
        r#"/@ Layout { direction: Unspecified(Column), padding: Specified(10), children: {} }"#,
        r#"/@.a Text { text: "A" }"#,
        r#"/@.b Label { text: "B", highlighted: Unspecified(false), clicks: 0 }"#,
        r#"/@.b@ Text { text: "B clicks=0 highlighted=false" }"#,
    ];
    assert_eq!(tree.dump().lines().collect::<Vec<_>>(), expected);
}

#[test]
fn widget_vec_children_are_expanded() {
    let tree = build(layout(vec![
        ("a", text("A")),
        (
            "group",
            WidgetVec::new()
                .with_child("b", Label::new("B").boxed())
                .unwrap()
                .with_child("c", text("C"))
                .unwrap()
                .boxed(),
        ),
    ]));
    assert_eq!(
        shape(&tree),
        [
            "/ Layout",
            "/.a Text",
            "/.group WidgetVec",
            "/.group.b Label",
            "/.group.b@ Text",
            "/.group.c Text",
        ]
    );
    let atomic = tree.atomic_children(tree.root()).unwrap();
    assert_eq!(
        atomic,
        [
            id(&tree, "/.a"),
            id(&tree, "/.group.b@"),
            id(&tree, "/.group.c")
        ]
    );
}

#[test]
fn unchanged_output_keeps_all_widgets() {
    let content = || layout(vec![("a", text("A")), ("b", Label::new("B").boxed())]).boxed();
    let mut tree = build(Proxy::new(content()));
    let before = tree.dump();
    let ids = [
        id(&tree, "/@"),
        id(&tree, "/@.a"),
        id(&tree, "/@.b"),
        id(&tree, "/@.b@"),
    ];

    rerender_root(&mut tree, content());
    assert_eq!(tree.dump(), before);
    let ids_after = [
        id(&tree, "/@"),
        id(&tree, "/@.a"),
        id(&tree, "/@.b"),
        id(&tree, "/@.b@"),
    ];
    assert_eq!(ids_after, ids);
}

#[test]
fn required_property_change_is_propagated() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Label::new("old").boxed())]).boxed(),
    ));
    let label = id(&tree, "/@.a");
    let leaf = id(&tree, "/@.a@");

    rerender_root(
        &mut tree,
        layout(vec![("a", Label::new("new").boxed())]).boxed(),
    );
    assert_eq!(id(&tree, "/@.a"), label);
    assert_eq!(id(&tree, "/@.a@"), leaf);
    assert_eq!(text_at(&tree, "/@.a@"), "new clicks=0 highlighted=false");
}

#[test]
fn child_added() {
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).boxed()));
    let a = id(&tree, "/@.a");

    rerender_root(
        &mut tree,
        layout(vec![("a", text("A")), ("b", Label::new("B").boxed())]).boxed(),
    );
    assert_eq!(
        shape(&tree),
        [
            "/ Proxy",
            "/@ Layout",
            "/@.a Text",
            "/@.b Label",
            "/@.b@ Text"
        ]
    );
    assert_eq!(id(&tree, "/@.a"), a);
}

#[test]
fn child_removed_with_its_subtree() {
    let mut tree = build(Proxy::new(
        layout(vec![
            ("a", text("A")),
            ("b", Label::new("B").boxed()),
            ("c", text("C")),
        ])
        .boxed(),
    ));
    let a = id(&tree, "/@.a");
    let b = id(&tree, "/@.b");
    let b_leaf = id(&tree, "/@.b@");
    let c = id(&tree, "/@.c");

    rerender_root(
        &mut tree,
        layout(vec![("a", text("A")), ("c", text("C"))]).boxed(),
    );
    assert_eq!(
        shape(&tree),
        ["/ Proxy", "/@ Layout", "/@.a Text", "/@.c Text"]
    );
    assert_eq!(id(&tree, "/@.a"), a);
    assert_eq!(id(&tree, "/@.c"), c);
    assert!(!tree.contains(b));
    assert!(!tree.contains(b_leaf));
    assert_eq!(tree.len(), 4);
}

#[test]
fn children_are_ordered_by_key() {
    let mut tree = build(Proxy::new(
        layout(vec![("b", text("B")), ("c", text("C")), ("a", text("A"))]).boxed(),
    ));
    let expected = [
        "/ Proxy",
        "/@ Layout",
        "/@.a Text",
        "/@.b Text",
        "/@.c Text",
    ];
    assert_eq!(shape(&tree), expected);
    let ids = [id(&tree, "/@.a"), id(&tree, "/@.b"), id(&tree, "/@.c")];

    // Adding the same children in another order changes nothing.
    rerender_root(
        &mut tree,
        layout(vec![("c", text("C")), ("a", text("A")), ("b", text("B"))]).boxed(),
    );
    assert_eq!(shape(&tree), expected);
    assert_eq!(
        [id(&tree, "/@.a"), id(&tree, "/@.b"), id(&tree, "/@.c")],
        ids
    );
}

#[test]
fn child_type_changed() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Label::new("label").boxed()), ("b", text("B"))]).boxed(),
    ));
    let a = id(&tree, "/@.a");
    let a_leaf = id(&tree, "/@.a@");
    let b = id(&tree, "/@.b");

    rerender_root(
        &mut tree,
        layout(vec![("a", Image::new("a.png").boxed()), ("b", text("B"))]).boxed(),
    );
    assert_eq!(
        shape(&tree),
        ["/ Proxy", "/@ Layout", "/@.a Image", "/@.b Text"]
    );
    assert_ne!(id(&tree, "/@.a"), a);
    assert!(!tree.contains(a));
    assert!(!tree.contains(a_leaf));
    assert_eq!(id(&tree, "/@.b"), b);
}

#[test]
fn render_output_type_changed() {
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).boxed()));
    let old_output = id(&tree, "/@");
    let old_child = id(&tree, "/@.a");

    rerender_root(&mut tree, Label::new("label").boxed());
    assert_eq!(shape(&tree), ["/ Proxy", "/@ Label", "/@@ Text"]);
    assert!(!tree.contains(old_output));
    assert!(!tree.contains(old_child));

    rerender_root(&mut tree, text("plain"));
    assert_eq!(shape(&tree), ["/ Proxy", "/@ Text"]);
    assert_eq!(tree.len(), 2);
}

#[test]
fn internal_state_survives_update_of_same_type() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Label::new("old").boxed())]).boxed(),
    ));
    label_mut(&mut tree, "/@.a").clicks = 3;

    rerender_root(
        &mut tree,
        layout(vec![("a", Label::new("new").boxed())]).boxed(),
    );
    assert_eq!(text_at(&tree, "/@.a@"), "new clicks=3 highlighted=false");
}

#[test]
fn internal_state_is_lost_when_type_changes() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Label::new("label").boxed())]).boxed(),
    ));
    label_mut(&mut tree, "/@.a").clicks = 3;

    rerender_root(&mut tree, layout(vec![("a", text("not a label"))]).boxed());
    rerender_root(
        &mut tree,
        layout(vec![("a", Label::new("label").boxed())]).boxed(),
    );
    assert_eq!(text_at(&tree, "/@.a@"), "label clicks=0 highlighted=false");
}

#[test]
fn internal_state_is_lost_when_key_changes() {
    let mut tree = build(Proxy::new(
        layout(vec![("a", Label::new("label").boxed())]).boxed(),
    ));
    label_mut(&mut tree, "/@.a").clicks = 3;

    rerender_root(
        &mut tree,
        layout(vec![("b", Label::new("label").boxed())]).boxed(),
    );
    assert_eq!(text_at(&tree, "/@.b@"), "label clicks=0 highlighted=false");
}

#[test]
fn unspecified_property_keeps_value_set_by_widget() {
    let mut tree = build(Proxy::new(Label::new("label").boxed()));
    assert!(label_mut(&mut tree, "/@")
        .highlighted
        .set_if_unspecified(true));

    rerender_root(&mut tree, Label::new("label").boxed());
    assert_eq!(text_at(&tree, "/@@"), "label clicks=0 highlighted=true");
}

#[test]
fn specified_property_is_locked_and_reset_when_no_longer_specified() {
    let mut tree = build(Proxy::new(Label::new("label").boxed()));
    assert!(label_mut(&mut tree, "/@")
        .highlighted
        .set_if_unspecified(true));

    // Specified: overrides the value set by the widget and locks it.
    rerender_root(
        &mut tree,
        Label::new("label").with_highlighted(false).boxed(),
    );
    assert_eq!(text_at(&tree, "/@@"), "label clicks=0 highlighted=false");
    assert!(!label_mut(&mut tree, "/@")
        .highlighted
        .set_if_unspecified(true));

    rerender_root(
        &mut tree,
        Label::new("label").with_highlighted(true).boxed(),
    );
    assert_eq!(text_at(&tree, "/@@"), "label clicks=0 highlighted=true");

    // No longer specified: reset to default and unlocked.
    rerender_root(&mut tree, Label::new("label").boxed());
    assert_eq!(text_at(&tree, "/@@"), "label clicks=0 highlighted=false");
    assert!(label_mut(&mut tree, "/@")
        .highlighted
        .set_if_unspecified(true));
}

#[test]
fn expanding_a_nested_widget_updates_only_its_subtree() {
    let mut tree = build(Proxy::new(
        layout(vec![
            ("a", Label::new("A").boxed()),
            ("b", Label::new("B").boxed()),
        ])
        .boxed(),
    ));
    let a = id(&tree, "/@.a");
    label_mut(&mut tree, "/@.a").clicks = 1;
    label_mut(&mut tree, "/@.b").clicks = 1;

    tree.expand(a).unwrap();
    assert_eq!(text_at(&tree, "/@.a@"), "A clicks=1 highlighted=false");
    // "b" was changed too, but it was not rendered.
    assert_eq!(text_at(&tree, "/@.b@"), "B clicks=0 highlighted=false");
}

#[test]
fn nested_children_are_reconciled_level_by_level() {
    let content = |inner: &str| {
        layout(vec![(
            "outer",
            layout(vec![("inner", Label::new(inner).boxed())]).boxed(),
        )])
        .boxed()
    };
    let mut tree = build(Proxy::new(content("old")));
    let inner = id(&tree, "/@.outer.inner");
    label_mut(&mut tree, "/@.outer.inner").clicks = 2;

    rerender_root(&mut tree, content("new"));
    assert_eq!(id(&tree, "/@.outer.inner"), inner);
    assert_eq!(
        text_at(&tree, "/@.outer.inner@"),
        "new clicks=2 highlighted=false"
    );
}

#[test]
fn render_error_leaves_new_widget_without_successor() {
    let tree = build(Proxy::new(
        layout(vec![
            ("ok", Label::new("fine").boxed()),
            ("bad", Flaky::failing("bad").boxed()),
            ("after", Label::new("also fine").boxed()),
        ])
        .boxed(),
    ));
    // The failed widget is stored but has no rendered successor; its siblings are expanded.
    assert_eq!(
        shape(&tree),
        [
            "/ Proxy",
            "/@ Layout",
            "/@.after Label",
            "/@.after@ Text",
            "/@.bad Flaky",
            "/@.ok Label",
            "/@.ok@ Text",
        ]
    );
    assert_eq!(tree.rendered(id(&tree, "/@.bad")).unwrap(), None);
}

#[test]
fn render_error_keeps_previously_derived_widgets() {
    let content = |flaky: Flaky, label: &str| {
        layout(vec![
            ("flaky", Proxy::new(flaky.boxed()).boxed()),
            ("label", Label::new(label).boxed()),
        ])
        .boxed()
    };
    let mut tree = build(Proxy::new(content(Flaky::new("v1"), "old")));
    assert_eq!(text_at(&tree, "/@.flaky@@"), "v1");
    let flaky = id(&tree, "/@.flaky@");
    let leaf = id(&tree, "/@.flaky@@");

    // The widget itself is updated, but everything below it stays as it was.
    rerender_root(&mut tree, content(Flaky::failing("v2"), "new"));
    assert_eq!(id(&tree, "/@.flaky@"), flaky);
    assert_eq!(id(&tree, "/@.flaky@@"), leaf);
    let flaky_widget = tree.widget_at::<Flaky>(&path("/@.flaky@")).unwrap();
    assert_eq!(flaky_widget.text, "v2");
    assert!(flaky_widget.fail);
    assert_eq!(text_at(&tree, "/@.flaky@@"), "v1");
    // The rest of the tree is updated.
    assert_eq!(
        text_at(&tree, "/@.label@"),
        "new clicks=0 highlighted=false"
    );
    assert_eq!(tree.len(), 7);

    // Rendering succeeds again.
    rerender_root(&mut tree, content(Flaky::new("v3"), "new"));
    assert_eq!(id(&tree, "/@.flaky@@"), leaf);
    assert_eq!(text_at(&tree, "/@.flaky@@"), "v3");
}

#[test]
fn render_error_of_start_widget_is_tolerated() {
    let mut tree = build(Flaky::new("v1"));
    let root = tree.root();
    let flaky = tree.widget_mut(root).unwrap();
    flaky.downcast_mut::<Flaky>().unwrap().fail = true;
    tree.expand(root).unwrap();
    assert_eq!(shape(&tree), ["/ Flaky", "/@ Text"]);
    assert_eq!(text_at(&tree, "/@"), "v1");
}

#[test]
fn duplicate_child_key_in_render_is_a_render_error() {
    let tree = build(Proxy::new(layout(vec![("bad", Broken.boxed())]).boxed()));
    assert_eq!(shape(&tree), ["/ Proxy", "/@ Layout", "/@.bad Broken"]);
}

#[traced_test]
#[test]
fn render_error_is_logged_as_warning() {
    let _tree = build(Proxy::new(
        layout(vec![
            ("flaky", Flaky::failing("v1").boxed()),
            ("broken", Broken.boxed()),
        ])
        .boxed(),
    ));
    logs_assert(|lines: &[&str]| {
        let expected = [
            (
                r#"failed to render widget: cannot render "v1""#,
                "path=/@.flaky id=",
            ),
            (
                r#"failed to render widget: duplicate child key "a""#,
                "path=/@.broken id=",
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
    let mut tree = build(Proxy::new(layout(vec![("a", text("A"))]).boxed()));
    let a = id(&tree, "/@.a");
    rerender_root(&mut tree, layout(vec![]).boxed());
    let error = tree.expand(a).unwrap_err();
    assert_eq!(error.to_string(), format!("widget {a} not found"));
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    const DEPTH: usize = 100_000;
    // Each level is a `Nest` and the `Layout` it renders;
    // the last `Nest` renders a `Text` instead.
    let mut tree = build(Nest::new(DEPTH));
    assert_eq!(tree.len(), 2 * DEPTH + 2);
    let root = tree.root();

    // Follow the tree down to the leaf.
    let mut leaf = root;
    let mut steps = 0;
    loop {
        let next = match tree.rendered(leaf).unwrap() {
            Some(rendered) => Some(rendered),
            None => tree.children(leaf).unwrap().values().next().copied(),
        };
        let Some(next) = next else {
            break;
        };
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
        .depth = 2;
    tree.expand(root).unwrap();
    assert_eq!(
        shape(&tree),
        [
            "/ Nest",
            "/@ Layout",
            "/@.next Nest",
            "/@.next@ Layout",
            "/@.next@.next Nest",
            "/@.next@.next@ Text",
        ]
    );
    assert!(!tree.contains(leaf));
}
