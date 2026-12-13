use {
    super::*,
    crate::declarative::{
        test_widgets::render_standalone,
        widgets::{Layout, Text},
    },
};

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn builders() {
    let window = Window::new("title");
    assert_eq!(window.title(), "title");
    assert!(window.children().unwrap().is_empty());

    let window = window
        .with_child("content", Layout::new().arc())
        .unwrap()
        .with_child("status", Text::new("ready").arc())
        .unwrap();
    assert_eq!(keys(&window.children().unwrap()), ["content", "status"]);
}

#[test]
fn is_atomic() {
    let window = Window::new("title");
    assert!(!window.can_render());
    let error = render_standalone(&window).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Window is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_title_and_children() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    window
        .update(
            &Window::new("new")
                .with_child("b", Text::new("b").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(window.title(), "new");
    assert_eq!(keys(&window.children().unwrap()), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut window = Window::new("old")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert_eq!(window.update(&Layout::new()), Err(TypeMismatch));
    assert_eq!(window.title(), "old");
    assert_eq!(keys(&window.children().unwrap()), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap();
    let first = widget.children().unwrap();
    let second = widget.children().unwrap();
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&widget.children().unwrap()), ["a"]);

    assert!(Window::new("title").children().unwrap().is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = Window::new("title")
        .with_child("a", Text::new("a").arc())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<Window>().unwrap();
    assert_eq!(copy.title(), "title");
    assert_eq!(keys(&copy.children().unwrap()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Window::new("title")
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}
