use {
    super::*,
    crate::declarative::{test_widgets::render_standalone, widgets::Text},
};

#[test]
fn new_uses_defaults() {
    let line = Line::new();
    assert_eq!(line.orientation(), Orientation::Horizontal);
    assert!(!line.orientation.is_specified());
}

#[test]
fn with_orientation() {
    let line = Line::new().with_orientation(Orientation::Vertical);
    assert_eq!(line.orientation(), Orientation::Vertical);
    assert!(line.orientation.is_specified());
}

#[test]
fn is_atomic() {
    let line = Line::new();
    assert!(!line.can_render());
    let error = render_standalone(&line).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Line is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_takes_specified_orientation() {
    let mut line = Line::new();
    line.update(&Line::new().with_orientation(Orientation::Vertical))
        .unwrap();
    assert_eq!(line.orientation(), Orientation::Vertical);
    assert!(line.orientation.is_specified());
}

#[test]
fn update_resets_orientation_that_is_no_longer_specified() {
    let mut line = Line::new().with_orientation(Orientation::Vertical);
    line.update(&Line::new()).unwrap();
    assert_eq!(line.orientation(), Orientation::Horizontal);
    assert!(!line.orientation.is_specified());
}

#[test]
fn update_retains_unspecified_orientation() {
    let mut line = Line::new();
    assert!(line.orientation.set_if_unspecified(Orientation::Vertical));
    line.update(&Line::new()).unwrap();
    assert_eq!(line.orientation(), Orientation::Vertical);
    assert!(!line.orientation.is_specified());
}

#[test]
fn update_rejects_other_type() {
    let mut line = Line::new().with_orientation(Orientation::Vertical);
    assert_eq!(line.update(&Text::new("text")), Err(TypeMismatch));
    assert_eq!(line.orientation(), Orientation::Vertical);
}

#[test]
fn clone_box() {
    let copy = Line::new()
        .with_orientation(Orientation::Vertical)
        .clone_box();
    let copy = copy.downcast_ref::<Line>().unwrap();
    assert_eq!(copy.orientation(), Orientation::Vertical);
    assert!(copy.orientation.is_specified());
}
