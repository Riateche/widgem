use {
    super::*,
    crate::declarative::{
        test_widgets::render_standalone,
        widgets::{Image, Text},
    },
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn new_uses_defaults() {
    let layout = Layout::new();
    assert_eq!(layout.direction(), Direction::Column);
    assert!(!layout.direction.is_specified());
    assert_eq!(layout.padding(), 0);
    assert!(!layout.padding.is_specified());
    assert!(layout.children().unwrap().is_empty());
}

#[test]
fn builders() {
    let layout = Layout::new()
        .with_direction(Direction::Row)
        .with_padding(10)
        .with_child("b", Text::new("text").arc())
        .unwrap()
        .with_child("a", Image::new("icon.png").arc())
        .unwrap();
    assert_eq!(layout.direction(), Direction::Row);
    assert!(layout.direction.is_specified());
    assert_eq!(layout.padding(), 10);
    assert!(layout.padding.is_specified());
    // Ordered by key, not by insertion.
    assert_eq!(keys(&layout.children().unwrap()), ["a", "b"]);
}

#[test]
fn nested_children_are_plain_values() {
    let layout = Layout::new()
        .with_child(
            "outer",
            Layout::new()
                .with_child("inner", Text::new("text").arc())
                .unwrap()
                .arc(),
        )
        .unwrap();
    let children = layout.children().unwrap();
    let outer = children.get(&Key::new("outer")).unwrap();
    let outer = outer.downcast_ref::<Layout>().unwrap();
    assert_eq!(keys(&outer.children().unwrap()), ["inner"]);
}

#[test]
fn is_atomic() {
    let layout = Layout::new();
    assert!(!layout.can_render());
    let error = render_standalone(&layout).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Layout is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_reconciles_properties() {
    let mut layout = Layout::new().with_padding(10);
    assert!(layout.direction.set_if_unspecified(Direction::Row));

    layout.update(&Layout::new()).unwrap();
    // Previously specified: reset to default.
    assert_eq!(layout.padding(), 0);
    assert!(!layout.padding.is_specified());
    // Unspecified: retained.
    assert_eq!(layout.direction(), Direction::Row);

    layout
        .update(
            &Layout::new()
                .with_direction(Direction::Column)
                .with_padding(5),
        )
        .unwrap();
    assert_eq!(layout.direction(), Direction::Column);
    assert!(layout.direction.is_specified());
    assert_eq!(layout.padding(), 5);
    assert!(layout.padding.is_specified());
}

#[test]
fn update_replaces_children() {
    let mut layout = Layout::new()
        .with_child("a", Text::new("old a").arc())
        .unwrap()
        .with_child("b", Text::new("old b").arc())
        .unwrap();
    layout
        .update(
            &Layout::new()
                .with_child("c", Text::new("new c").arc())
                .unwrap()
                .with_child("a", Image::new("new a.png").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(keys(&layout.children().unwrap()), ["a", "c"]);
    let children = layout.children().unwrap();
    assert!(children.get(&Key::new("a")).unwrap().is::<Image>());

    layout.update(&Layout::new()).unwrap();
    assert!(layout.children().unwrap().is_empty());
}

#[test]
fn update_rejects_other_type() {
    let mut layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").arc())
        .unwrap();
    assert_eq!(layout.update(&Text::new("other")), Err(TypeMismatch));
    assert_eq!(layout.padding(), 10);
    assert_eq!(keys(&layout.children().unwrap()), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Layout::new().with_child("a", Text::new("a").arc()).unwrap();
    let first = widget.children().unwrap();
    let second = widget.children().unwrap();
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&widget.children().unwrap()), ["a"]);

    assert!(Layout::new().children().unwrap().is_empty());
}

#[test]
fn clone_box_copies_children() {
    let layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").arc())
        .unwrap();
    let copy = layout.clone_box();
    let copy = copy.downcast_ref::<Layout>().unwrap();
    assert_eq!(copy.padding(), 10);
    assert_eq!(keys(&copy.children().unwrap()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Layout::new()
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}
