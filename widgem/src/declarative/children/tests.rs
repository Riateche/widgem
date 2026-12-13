use {
    super::*,
    crate::declarative::{
        widget::Widget,
        widgets::{Image, Text},
    },
};

fn sample() -> Children {
    let mut children = Children::new();
    children.add("b", Text::new("first").boxed()).unwrap();
    children.add("a", Image::new("second.png").boxed()).unwrap();
    children
        .add(String::from("c"), Text::new("third").boxed())
        .unwrap();
    children
}

fn keys(children: &Children) -> Vec<&str> {
    children.keys().map(Key::as_str).collect()
}

#[test]
fn new_is_empty() {
    let children = Children::new();
    assert!(children.is_empty());
    assert_eq!(children.len(), 0);
    assert_eq!(children.iter().count(), 0);
}

#[test]
fn children_are_ordered_by_key() {
    // Added in the order "b", "a", "c".
    let children = sample();
    assert!(!children.is_empty());
    assert_eq!(children.len(), 3);
    assert_eq!(keys(&children), ["a", "b", "c"]);
}

#[test]
fn iter() {
    let children = sample();
    let (key, widget) = children.iter().next().unwrap();
    assert_eq!(key.as_str(), "a");
    assert_eq!(
        widget.downcast_ref::<Image>().unwrap().source(),
        "second.png"
    );

    let mut count = 0;
    for (_key, _widget) in &children {
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn get() {
    let children = sample();
    let widget = children.get(&Key::new("a")).unwrap();
    assert_eq!(
        widget.downcast_ref::<Image>().unwrap().source(),
        "second.png"
    );
    assert!(children.get(&Key::new("missing")).is_none());
}

#[test]
fn contains_key() {
    let children = sample();
    assert!(children.contains_key(&Key::new("a")));
    assert!(!children.contains_key(&Key::new("missing")));
}

#[test]
fn add_rejects_duplicate_key() {
    let mut children = Children::new();
    children.add("a", Text::new("first").boxed()).unwrap();
    children.add("b", Text::new("other").boxed()).unwrap();
    let error = children.add("a", Text::new("second").boxed()).unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);

    // The existing children are unchanged.
    assert_eq!(keys(&children), ["a", "b"]);
    let widget = children.get(&Key::new("a")).unwrap();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "first");
}

#[test]
fn key_can_be_reused_after_take() {
    let mut children = sample();
    let _taken = children.take();
    assert!(!children.contains_key(&Key::new("a")));
    children.add("a", Text::new("again").boxed()).unwrap();
    assert_eq!(keys(&children), ["a"]);
}

#[test]
fn take_leaves_empty() {
    let mut children = sample();
    let taken = children.take();
    assert!(children.is_empty());
    assert_eq!(keys(&taken), ["a", "b", "c"]);
}

#[test]
fn into_iter_yields_owned_pairs() {
    let pairs: Vec<(Key, WidgetBox)> = sample().into_iter().collect();
    assert_eq!(pairs.len(), 3);
    assert_eq!(pairs[2].0.as_str(), "c");
    assert!(pairs[2].1.is::<Text>());
}

#[test]
fn clone_is_independent() {
    let mut original = sample();
    let copy = original.clone();
    original.add("d", Text::new("fourth").boxed()).unwrap();
    assert_eq!(original.len(), 4);
    assert_eq!(keys(&copy), ["a", "b", "c"]);
    assert!(!copy.contains_key(&Key::new("d")));
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", Children::new()), "{}");
    let mut children = Children::new();
    children.add("b", Text::new("first").boxed()).unwrap();
    children.add("a", Text::new("second").boxed()).unwrap();
    assert_eq!(
        format!("{children:?}"),
        r#"{"a": Text { text: "second" }, "b": Text { text: "first" }}"#
    );
}
