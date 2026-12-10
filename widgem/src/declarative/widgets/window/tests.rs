use {
    super::*,
    crate::declarative::widgets::{Layout, Text},
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn builders() {
    let window = Window::new("title");
    assert_eq!(window.title(), "title");
    assert!(window.children().is_empty());

    let window = window
        .with_child("content", Layout::new().boxed())
        .unwrap()
        .with_child("status", Text::new("ready").boxed())
        .unwrap();
    assert_eq!(keys(window.children()), ["content", "status"]);
}

#[test]
fn is_atomic() {
    let window = Window::new("title");
    assert!(!window.can_render());
    let error = window.render(&mut RenderContext::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Window is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_title_and_children() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    window
        .update(
            Window::new("new")
                .with_child("b", Text::new("b").boxed())
                .unwrap()
                .boxed(),
        )
        .unwrap();
    assert_eq!(window.title(), "new");
    assert_eq!(keys(window.children()), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    let rejected = window.update(Layout::new().boxed()).unwrap_err();
    assert!(rejected.is::<Layout>());
    assert_eq!(window.title(), "old");
    assert_eq!(keys(window.children()), ["a"]);
}

#[test]
fn take_children_empties_widget() {
    let mut window = Window::new("title")
        .with_child("a", Text::new("a").boxed())
        .unwrap();
    let children = window.take_children().unwrap();
    assert_eq!(keys(&children), ["a"]);
    assert!(window.children().is_empty());
    assert_eq!(window.title(), "title");
}

#[test]
fn clone_box_copies_children() {
    let copy = Window::new("title")
        .with_child("a", Text::new("a").boxed())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<Window>().unwrap();
    assert_eq!(copy.title(), "title");
    assert_eq!(keys(copy.children()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Window::new("title")
        .with_child("a", Text::new("first").boxed())
        .unwrap()
        .with_child("a", Text::new("second").boxed())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}
