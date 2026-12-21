use {
    super::{RenderOutput, SINGLE_CHILD_KEY},
    crate::declarative::{children::Children, key::Key, widget::Widget, widgets::Text},
};

#[test]
fn new_is_empty() {
    assert!(RenderOutput::new().children().is_empty());
    assert!(RenderOutput::default().children().is_empty());
}

#[test]
fn single_widget_has_key_zero() {
    let widget = Text::new("a").arc();
    let output = RenderOutput::from(widget.clone());
    assert_eq!(*SINGLE_CHILD_KEY, Key::from(0));
    assert_eq!(output.children().len(), 1);
    let child = output.children().get(&Key::from(0)).unwrap();
    assert!(child.ptr_eq(&widget));
}

#[test]
fn children_convert_without_copying() {
    let mut children = Children::new();
    children.add("a", Text::new("first").arc()).unwrap();
    let output = RenderOutput::from(children.clone());
    assert!(output.children().ptr_eq(&children));

    // Adding a widget to the output doesn't change the original children.
    let output = output.with_child("b", Text::new("second").arc()).unwrap();
    assert_eq!(output.children().len(), 2);
    assert_eq!(children.len(), 1);
}

#[test]
fn children_are_ordered_by_key() {
    let output = RenderOutput::new()
        .with_child("b", Text::new("second").arc())
        .unwrap()
        .with_child("a", Text::new("first").arc())
        .unwrap();
    let keys: Vec<String> = output.children().keys().map(Key::to_string).collect();
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn duplicate_key_is_an_error() {
    let error = RenderOutput::new()
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");

    let error = RenderOutput::from(Text::new("first").arc())
        .with_child(0, Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key 0");
}
