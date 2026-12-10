use {
    super::*,
    crate::declarative::widgets::{Layout, Text},
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn builders() {
    assert!(WidgetVec::new().children().is_empty());

    let widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").boxed())
        .unwrap()
        .with_child("b", Text::new("b").boxed())
        .unwrap();
    assert_eq!(keys(widget_vec.children()), ["a", "b"]);
}

#[test]
fn is_atomic() {
    let widget_vec = WidgetVec::new();
    assert!(!widget_vec.can_render());
    let error = widget_vec.render(&mut RenderContext::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "WidgetVec is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_replaces_children() {
    let mut widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    widget_vec
        .update(
            WidgetVec::new()
                .with_child("b", Text::new("b").boxed())
                .unwrap()
                .boxed(),
        )
        .unwrap();
    assert_eq!(keys(widget_vec.children()), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    let rejected = widget_vec.update(Layout::new().boxed()).unwrap_err();
    assert!(rejected.is::<Layout>());
    assert_eq!(keys(widget_vec.children()), ["a"]);
}

#[test]
fn take_children_empties_widget() {
    let mut widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    let children = widget_vec.take_children().unwrap();
    assert_eq!(keys(&children), ["a"]);
    assert!(widget_vec.children().is_empty());

    let children = WidgetVec::new().take_children().unwrap();
    assert!(children.is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = WidgetVec::new()
        .with_child("a", Text::new("a").boxed())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<WidgetVec>().unwrap();
    assert_eq!(keys(copy.children()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = WidgetVec::new()
        .with_child("a", Text::new("first").boxed())
        .unwrap()
        .with_child("a", Text::new("second").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}
