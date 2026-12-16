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
    assert!(WidgetVec::new().children().unwrap().is_empty());

    let widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap()
        .with_child("b", Text::new("b").arc())
        .unwrap();
    assert_eq!(keys(&widget_vec.children().unwrap()), ["a", "b"]);
}

#[test]
fn is_atomic() {
    let widget_vec = WidgetVec::new();
    assert!(widget_vec.flags().contains(WidgetFlags::atomic));
    let error = render_standalone(&widget_vec).unwrap_err();
    assert_eq!(
        error.to_string(),
        "WidgetVec is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_replaces_children() {
    let mut widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap();
    widget_vec
        .update(
            &WidgetVec::new()
                .with_child("b", Text::new("b").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(keys(&widget_vec.children().unwrap()), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut widget_vec = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert_eq!(widget_vec.update(&Layout::new()), Err(TypeMismatch));
    assert_eq!(keys(&widget_vec.children().unwrap()), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap();
    let first = widget.children().unwrap();
    let second = widget.children().unwrap();
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&widget.children().unwrap()), ["a"]);

    assert!(WidgetVec::new().children().unwrap().is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<WidgetVec>().unwrap();
    assert_eq!(keys(&copy.children().unwrap()), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = WidgetVec::new()
        .with_child("a", Text::new("first").arc())
        .unwrap()
        .with_child("a", Text::new("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate child key "a""#);
}

#[test]
fn has_no_events() {
    assert!(WidgetVec::new().as_widget_with_mouse_events().is_none());
    assert!(WidgetVec::new().as_widget_with_key_events().is_none());
}

#[test]
fn update_reports_modification() {
    let mut widget_vec = WidgetVec::new();
    assert!(
        !widget_vec
            .update(&WidgetVec::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let new = WidgetVec::new()
        .with_child("a", Text::new("a").arc())
        .unwrap();
    assert!(
        widget_vec
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !widget_vec
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        widget_vec
            .update(&WidgetVec::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn enabled_state_change_is_style_modification() {
    let mut widget = WidgetVec::new();
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update(&WidgetVec::new().with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update(&WidgetVec::new()),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    // Nothing changes.
    assert_eq!(widget.update(&WidgetVec::new()), Ok(UpdateFlags::empty()));
}
