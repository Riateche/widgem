use {
    super::*,
    crate::declarative::widgets::{Image, Line, Text},
};

fn text_of(widget: &dyn Widget) -> &str {
    widget.downcast_ref::<Text>().unwrap().text()
}

#[test]
fn is() {
    let widget: &dyn Widget = &Text::new("a");
    assert!(widget.is::<Text>());
    assert!(!widget.is::<Image>());
    assert!(!widget.is::<Line>());
}

#[test]
fn downcast_ref() {
    let widget: &dyn Widget = &Text::new("a");
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn downcast_mut() {
    let mut text = Text::new("a");
    let widget: &mut dyn Widget = &mut text;
    assert!(widget.downcast_mut::<Image>().is_none());
    let downcasted = widget.downcast_mut::<Text>().unwrap();
    downcasted.update(&Text::new("b")).unwrap();
    assert_eq!(text.text(), "b");
}

#[test]
fn type_mismatch() {
    let mut text = Text::new("a");
    let error = text.update(&Image::new("a.png")).unwrap_err();
    assert_eq!(error, TypeMismatch);
    assert_eq!(error.to_string(), "widget type mismatch");
}

#[test]
fn leaf_widgets_have_no_children() {
    assert!(Text::new("a").children().is_none());
    assert!(Image::new("a.png").children().is_none());
    assert!(Line::new().children().is_none());
}

#[test]
fn box_gives_access_to_widget() {
    let mut widget = Text::new("a").boxed();
    assert!(widget.is::<Text>());
    assert!(!widget.can_render());
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());

    // A persistent widget is mutable.
    widget.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*widget), "b");
    widget
        .downcast_mut::<Text>()
        .unwrap()
        .update(&Text::new("c"))
        .unwrap();
    assert_eq!(text_of(&*widget), "c");
}

#[test]
fn box_clone_is_independent() {
    let mut original = Text::new("a").boxed();
    let copy = original.clone();
    original.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*original), "b");
    assert_eq!(text_of(&*copy), "a");
}

#[test]
fn box_debug_shows_inner_widget() {
    let text = Text::new("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.boxed()), expected);
    assert!(expected.starts_with("Text"));
}

#[test]
fn arc_gives_access_to_widget() {
    let widget = Text::new("a").arc();
    assert!(widget.is::<Text>());
    assert!(!widget.can_render());
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn arc_clone_refers_to_same_widget() {
    let original = Text::new("a").arc();
    let copy = original.clone();
    assert!(copy.ptr_eq(&original));
    assert_eq!(text_of(&*copy), "a");

    // Equal but separately created widgets are different.
    assert!(!Text::new("a").arc().ptr_eq(&original));
}

#[test]
fn arc_debug_shows_inner_widget() {
    let text = Text::new("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.arc()), expected);
}

#[test]
fn persistent_widget_is_created_from_rendered_one() {
    let rendered = Text::new("a").arc();
    let mut persistent = rendered.clone_box();
    persistent.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*persistent), "b");
    // The rendered widget is not affected.
    assert_eq!(text_of(&*rendered), "a");

    // A persistent widget is updated from a rendered one.
    persistent.update(&*rendered).unwrap();
    assert_eq!(text_of(&*persistent), "a");
}

#[test]
fn update_field_reports_modification() {
    let mut value = String::from("a");
    assert!(!update_field(&mut value, &String::from("a")));
    assert!(update_field(&mut value, &String::from("b")));
    assert_eq!(value, "b");
    assert!(!update_field(&mut value, &String::from("b")));
}
