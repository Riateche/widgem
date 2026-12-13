use {
    super::*,
    crate::declarative::{test_widgets::render_standalone, widgets::Image},
};

#[test]
fn new() {
    assert_eq!(Text::new("hello").text(), "hello");
    assert_eq!(Text::new(String::from("hello")).text(), "hello");
}

#[test]
fn is_atomic() {
    let text = Text::new("hello");
    assert!(!text.can_render());
    let error = render_standalone(&text).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Text is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_text() {
    let mut text = Text::new("old");
    text.update(&Text::new("new")).unwrap();
    assert_eq!(text.text(), "new");
}

#[test]
fn update_rejects_other_type() {
    let mut text = Text::new("old");
    assert_eq!(text.update(&Image::new("icon.png")), Err(TypeMismatch));
    assert_eq!(text.text(), "old");
}

#[test]
fn clone_box() {
    let copy = Text::new("hello").clone_box();
    assert_eq!(copy.downcast_ref::<Text>().unwrap().text(), "hello");
}
