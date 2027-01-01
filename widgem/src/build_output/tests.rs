use {
    super::BuildOutput,
    crate::{children::Children, key::Key, widget::Widget, widgets::Text},
};

#[test]
fn new_is_empty() {
    assert!(BuildOutput::new().children().is_empty());
    assert!(BuildOutput::default().children().is_empty());
}

#[test]
fn single_widget_has_auto_key() {
    let widget = Text::new().with_text("a").arc();
    let output = BuildOutput::from(widget.clone());
    assert_eq!(output.children().len(), 1);
    let child = output.children().get(&Key::auto(0)).unwrap();
    assert!(child.ptr_eq(&widget));
}

#[test]
fn single_widget_keeps_its_key() {
    let widget = Text::new().with_text("a").with_key("a").arc();
    let output = BuildOutput::from(widget.clone());
    assert_eq!(output.children().len(), 1);
    let child = output.children().get(&Key::from("a")).unwrap();
    assert!(child.ptr_eq(&widget));
}

#[test]
fn children_convert_without_copying() {
    let mut children = Children::new();
    children
        .add(Text::new().with_text("first").with_key("a").arc())
        .unwrap();
    let output = BuildOutput::from(children.clone());
    assert!(output.children().ptr_eq(&children));

    // Adding a widget to the output doesn't change the original children.
    let output = output
        .with_child(Text::new().with_text("second").with_key("b").arc())
        .unwrap();
    assert_eq!(output.children().len(), 2);
    assert_eq!(children.len(), 1);
}

#[test]
fn children_are_in_the_order_in_which_they_were_added() {
    let output = BuildOutput::new()
        .with_child(Text::new().with_text("second").with_key("b").arc())
        .unwrap()
        .with_child(Text::new().with_text("first").with_key("a").arc())
        .unwrap();
    let keys: Vec<String> = output.children().keys().map(Key::to_string).collect();
    assert_eq!(keys, ["b", "a"]);
}

#[test]
fn duplicate_key_is_an_error() {
    let error = BuildOutput::new()
        .with_child(Text::new().with_text("first").with_key("a").arc())
        .unwrap()
        .with_child(Text::new().with_text("second").with_key("a").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");

    let error = BuildOutput::from(Text::new().with_text("first").with_key(0).arc())
        .with_child(Text::new().with_text("second").with_key(0).arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key 0");
}
