use {
    super::*,
    crate::declarative::widgets::{Image, Text},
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
    assert!(layout.children().is_empty());
}

#[test]
fn builders() {
    let layout = Layout::new()
        .with_direction(Direction::Row)
        .with_padding(10)
        .with_child("b", Text::new("text").boxed())
        .unwrap()
        .with_child("a", Image::new("icon.png").boxed())
        .unwrap();
    assert_eq!(layout.direction(), Direction::Row);
    assert!(layout.direction.is_specified());
    assert_eq!(layout.padding(), 10);
    assert!(layout.padding.is_specified());
    // Ordered by key, not by insertion.
    assert_eq!(keys(layout.children()), ["a", "b"]);
}

#[test]
fn nested_children_are_plain_values() {
    let layout = Layout::new()
        .with_child(
            "outer",
            Layout::new()
                .with_child("inner", Text::new("text").boxed())
                .unwrap()
                .boxed(),
        )
        .unwrap();
    let outer = layout.children().get(&Key::new("outer")).unwrap();
    let outer = outer.downcast_ref::<Layout>().unwrap();
    assert_eq!(keys(outer.children()), ["inner"]);
}

#[test]
fn is_atomic() {
    let layout = Layout::new();
    assert!(!layout.can_render());
    let error = layout.render(&mut RenderContext::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Layout is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_reconciles_properties() {
    let mut layout = Layout::new().with_padding(10);
    assert!(layout.direction.set_if_unspecified(Direction::Row));

    layout.update(Layout::new().boxed()).unwrap();
    // Previously specified: reset to default.
    assert_eq!(layout.padding(), 0);
    assert!(!layout.padding.is_specified());
    // Unspecified: retained.
    assert_eq!(layout.direction(), Direction::Row);

    layout
        .update(
            Layout::new()
                .with_direction(Direction::Column)
                .with_padding(5)
                .boxed(),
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
        .with_child("a", Text::new("old a").boxed())
        .unwrap()
        .with_child("b", Text::new("old b").boxed())
        .unwrap();
    layout
        .update(
            Layout::new()
                .with_child("c", Text::new("new c").boxed())
                .unwrap()
                .with_child("a", Image::new("new a.png").boxed())
                .unwrap()
                .boxed(),
        )
        .unwrap();
    assert_eq!(keys(layout.children()), ["a", "c"]);
    assert!(layout.children().get(&Key::new("a")).unwrap().is::<Image>());

    layout.update(Layout::new().boxed()).unwrap();
    assert!(layout.children().is_empty());
}

#[test]
fn update_rejects_other_type() {
    let mut layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").boxed())
        .unwrap();
    let rejected = layout.update(Text::new("other").boxed()).unwrap_err();
    assert!(rejected.is::<Text>());
    assert_eq!(layout.padding(), 10);
    assert_eq!(keys(layout.children()), ["a"]);
}

#[test]
fn take_children_empties_widget() {
    let mut layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").boxed())
        .unwrap()
        .with_child("b", Image::new("icon.png").boxed())
        .unwrap();
    let children = layout.take_children().unwrap();
    assert_eq!(keys(&children), ["a", "b"]);
    assert!(layout.children().is_empty());
    assert_eq!(layout.padding(), 10);

    let children = layout.take_children().unwrap();
    assert!(children.is_empty());
}

#[test]
fn clone_box_copies_children() {
    let layout = Layout::new()
        .with_padding(10)
        .with_child("a", Text::new("text").boxed())
        .unwrap();
    let copy = layout.clone_box();
    let copy = copy.downcast_ref::<Layout>().unwrap();
    assert_eq!(copy.padding(), 10);
    assert_eq!(keys(copy.children()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Layout::new()
        .with_child("a", Text::new("first").boxed())
        .unwrap()
        .with_child("a", Text::new("second").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}
