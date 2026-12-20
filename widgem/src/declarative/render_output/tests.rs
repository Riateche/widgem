use {
    super::{RenderOutput, SINGLE_CHILD_KEY},
    crate::declarative::{key::Key, widget::Widget, widgets::Text},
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
    assert_eq!(SINGLE_CHILD_KEY, "0");
    assert_eq!(output.children().len(), 1);
    assert!(output.children()[&Key::new("0")].ptr_eq(&widget));
}

#[test]
fn children_are_ordered_by_key() {
    let output = RenderOutput::new()
        .with_child("b", Text::new("second").arc())
        .unwrap()
        .with_child("a", Text::new("first").arc())
        .unwrap();
    let keys: Vec<&str> = output.children().keys().map(Key::as_str).collect();
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn duplicate_key_is_an_error() {
    let error = RenderOutput::new()
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key \"a\"");

    let error = RenderOutput::from(Text::new("first").arc())
        .with_child("0", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key \"0\"");
}
