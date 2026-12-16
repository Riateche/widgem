use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        input::{Action, MouseButton, MouseInput, WidgetWithMouseEvents},
        render_context::RenderContext,
        test_widgets::render_standalone,
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetFlags},
        widgets::Text,
    },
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
    assert!(line.flags().contains(WidgetFlags::atomic));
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

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Line, _: Event<'_, MouseInput>| Ok(());
    assert_eq!(
        Line::new()
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Line::new();
    assert!(
        !persistent
            .update(&Line::new().on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent
        .as_widget_with_mouse_events()
        .unwrap()
        .mouse_events();
    assert_ne!(events.mouse_input.receiver_count(), 0);
    // Emitting schedules a call of the handler on the widget of the context.
    events
        .mouse_input
        .emit(MouseInput::new(MouseButton::Left, Action::Down));
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update(&Line::new().on_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update(&Line::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
}

#[test]
fn has_no_key_events() {
    assert!(Line::new().as_widget_with_key_events().is_none());
}

#[test]
fn update_reports_modification() {
    let mut line = Line::new();
    assert!(
        !line
            .update(&Line::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let vertical = Line::new().with_orientation(Orientation::Vertical);
    assert!(
        line.update(&vertical)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !line
            .update(&vertical)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    // The property is reset to the default value.
    assert!(
        line.update(&Line::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !line
            .update(&Line::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}
