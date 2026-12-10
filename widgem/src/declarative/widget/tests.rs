use {
    super::*,
    crate::declarative::widgets::{Image, Line, Text},
};

#[test]
fn is() {
    let widget = Text::new("a").boxed();
    assert!(widget.is::<Text>());
    assert!(!widget.is::<Image>());
    assert!(!widget.is::<Line>());
}

#[test]
fn downcast_ref() {
    let widget = Text::new("a").boxed();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn downcast_mut() {
    let mut widget = Text::new("a").boxed();
    assert!(widget.downcast_mut::<Image>().is_none());
    let text = widget.downcast_mut::<Text>().unwrap();
    text.update(Text::new("b").boxed()).unwrap();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "b");
}

#[test]
fn downcast() {
    let widget = Text::new("a").boxed();
    let text = widget.downcast::<Text>().unwrap();
    assert_eq!(text.text(), "a");
}

#[test]
fn downcast_mismatch_returns_widget() {
    let widget = Text::new("a").boxed();
    let widget = widget.downcast::<Image>().unwrap_err();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "a");
}

#[test]
fn deref_calls_widget_methods() {
    let mut widget = Text::new("a").boxed();
    assert!(!widget.can_render());
    widget.update(Text::new("b").boxed()).unwrap();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "b");
}

#[test]
fn clone_is_independent() {
    let mut original = Text::new("a").boxed();
    let copy = original.clone();
    original.update(Text::new("b").boxed()).unwrap();
    assert_eq!(original.downcast_ref::<Text>().unwrap().text(), "b");
    assert_eq!(copy.downcast_ref::<Text>().unwrap().text(), "a");
}

#[test]
fn debug_shows_inner_widget() {
    let text = Text::new("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.boxed()), expected);
    assert!(expected.starts_with("Text"));
}

#[test]
fn leaf_widgets_have_no_children() {
    assert!(Text::new("a").take_children().is_none());
    assert!(Image::new("a.png").take_children().is_none());
    assert!(Line::new().take_children().is_none());
}
