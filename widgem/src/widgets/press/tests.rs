use {
    super::*,
    crate::{
        input::FocusReason,
        test_widgets::{self, key_input},
        types::Point,
    },
    winit::event::DeviceId,
};

const PRESS: Option<PressChange> = Some(PressChange {
    is_pressed: true,
    is_click: true,
});
const RELEASE: Option<PressChange> = Some(PressChange {
    is_pressed: false,
    is_click: true,
});
/// The widget is pressed again because the pointer has returned.
const PRESS_WITHOUT_CLICK: Option<PressChange> = Some(PressChange {
    is_pressed: true,
    is_click: false,
});
/// The widget is released without the release of the button or of the key.
const RELEASE_WITHOUT_CLICK: Option<PressChange> = Some(PressChange {
    is_pressed: false,
    is_click: false,
});

fn mouse(state: ElementState, button: MouseButton) -> MouseInputEvent {
    let pos = Point::default();
    MouseInputEvent::new(DeviceId::dummy(), state, button, 1, pos, pos, true)
}

fn mouse_press() -> MouseInputEvent {
    mouse(ElementState::Pressed, MouseButton::Left)
}

fn mouse_release() -> MouseInputEvent {
    mouse(ElementState::Released, MouseButton::Left)
}

fn space(state: ElementState) -> KeyboardInput {
    key_input(test_widgets::KeyCode::Space, state)
}

fn space_press() -> KeyboardInput {
    space(ElementState::Pressed)
}

fn space_release() -> KeyboardInput {
    space(ElementState::Released)
}

#[test]
fn is_not_pressed_by_default() {
    assert!(!PressState::default().is_pressed());
}

#[test]
fn left_mouse_button_presses_and_releases() {
    let mut state = PressState::default();
    assert_eq!(state.mouse_input(&mouse_press()), PRESS);
    assert!(state.is_pressed());
    // A second press without a release changes nothing.
    assert_eq!(state.mouse_input(&mouse_press()), None);
    assert_eq!(state.mouse_input(&mouse_release()), RELEASE);
    assert!(!state.is_pressed());
    assert_eq!(state.mouse_input(&mouse_release()), None);
}

#[test]
fn other_mouse_buttons_are_ignored() {
    let mut state = PressState::default();
    for button in [MouseButton::Right, MouseButton::Middle] {
        assert_eq!(
            state.mouse_input(&mouse(ElementState::Pressed, button)),
            None
        );
        assert!(!state.is_pressed());
        assert_eq!(
            state.mouse_input(&mouse(ElementState::Released, button)),
            None
        );
    }
    // They don't release a widget that the left button holds either.
    state.mouse_input(&mouse_press());
    assert_eq!(
        state.mouse_input(&mouse(ElementState::Released, MouseButton::Right)),
        None
    );
    assert!(state.is_pressed());
}

#[test]
fn space_key_is_recognized_by_logical_and_physical_key() {
    assert!(is_space_key(&space_press()));
    assert!(is_space_key(&space_release()));
    let physical = key_input(test_widgets::KeyCode::Char('x'), ElementState::Pressed)
        .with_physical_key(KeyCode::Space);
    assert!(is_space_key(&physical));
    for other in [
        test_widgets::KeyCode::Char(' '),
        test_widgets::KeyCode::Char('a'),
        test_widgets::KeyCode::Enter,
        test_widgets::KeyCode::Backspace,
    ] {
        assert!(!is_space_key(&key_input(other, ElementState::Pressed)));
    }
}

#[test]
fn space_key_presses_and_releases() {
    let mut state = PressState::default();
    assert_eq!(state.space_key_input(&space_press()), PRESS);
    assert!(state.is_pressed());
    // The events repeated by the OS are ignored.
    assert_eq!(
        state.space_key_input(&space_press().with_repeat(true)),
        None
    );
    assert!(state.is_pressed());
    assert_eq!(state.space_key_input(&space_release()), RELEASE);
    assert!(!state.is_pressed());
}

#[test]
fn space_key_release_or_repeat_without_press_does_nothing() {
    let mut state = PressState::default();
    assert_eq!(state.space_key_input(&space_release()), None);
    assert_eq!(
        state.space_key_input(&space_press().with_repeat(true)),
        None
    );
    assert!(!state.is_pressed());
}

#[test]
fn leaving_releases_and_returning_presses_without_click() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    assert_eq!(state.mouse_move(true, true), None);
    assert_eq!(state.mouse_move(false, true), RELEASE_WITHOUT_CLICK);
    assert!(!state.is_pressed());
    assert_eq!(state.mouse_move(false, true), None);
    assert_eq!(state.mouse_move(true, true), PRESS_WITHOUT_CLICK);
    assert!(state.is_pressed());
    assert_eq!(state.mouse_move(true, true), None);
    // The release after the return is a click.
    assert_eq!(state.mouse_input(&mouse_release()), RELEASE);
}

#[test]
fn release_outside_is_not_a_click() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    state.mouse_move(false, true);
    assert_eq!(state.mouse_input(&mouse_release()), None);
    // The widget is not pressed again when the pointer returns.
    assert_eq!(state.mouse_move(true, true), None);
    assert!(!state.is_pressed());
}

#[test]
fn leaving_does_nothing_if_widget_is_not_leave_sensitive() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    assert_eq!(state.mouse_move(false, false), None);
    assert!(state.is_pressed());
    assert_eq!(state.mouse_move(true, false), None);
    assert_eq!(state.mouse_move(false, false), None);
    assert_eq!(state.mouse_input(&mouse_release()), RELEASE);
}

#[test]
fn movement_does_nothing_if_widget_is_not_pressed() {
    let mut state = PressState::default();
    assert_eq!(state.mouse_move(true, true), None);
    assert_eq!(state.mouse_move(false, true), None);
    assert_eq!(state.mouse_move(true, true), None);
    assert!(!state.is_pressed());
}

#[test]
fn space_key_is_ignored_while_mouse_holds() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    assert_eq!(state.space_key_input(&space_press()), None);
    assert_eq!(state.space_key_input(&space_release()), None);
    assert!(state.is_pressed());
    assert_eq!(state.mouse_input(&mouse_release()), RELEASE);
}

#[test]
fn mouse_takes_over_widget_held_with_space_key() {
    let mut state = PressState::default();
    state.space_key_input(&space_press());
    assert_eq!(state.mouse_input(&mouse_press()), None);
    // The key doesn't hold the widget any more.
    assert_eq!(state.space_key_input(&space_release()), None);
    assert!(state.is_pressed());
    assert_eq!(state.mouse_input(&mouse_release()), RELEASE);
}

#[test]
fn mouse_does_not_release_widget_held_with_space_key() {
    let mut state = PressState::default();
    state.space_key_input(&space_press());
    // A release of the mouse button that was not pressed over the widget.
    assert_eq!(state.mouse_input(&mouse_release()), None);
    // The pointer leaving the widget.
    assert_eq!(state.mouse_move(false, true), None);
    assert_eq!(state.mouse_grab_lost(), None);
    assert!(state.is_pressed());
    assert_eq!(state.space_key_input(&space_release()), RELEASE);
}

#[test]
fn losing_focus_releases_widget_held_with_space_key() {
    for event in [FocusEvent::Out, FocusEvent::WindowFocusChanged(false)] {
        let mut state = PressState::default();
        state.space_key_input(&space_press());
        assert_eq!(state.focus_event(&event), RELEASE_WITHOUT_CLICK);
        assert!(!state.is_pressed());
        // The release of the key is not a click any more.
        assert_eq!(state.space_key_input(&space_release()), None);
    }
}

#[test]
fn other_focus_events_do_not_release() {
    let mut state = PressState::default();
    state.space_key_input(&space_press());
    for event in [
        FocusEvent::In(FocusReason::Keyboard),
        FocusEvent::WindowFocusChanged(true),
    ] {
        assert_eq!(state.focus_event(&event), None);
    }
    assert!(state.is_pressed());
}

#[test]
fn losing_focus_does_not_release_widget_held_with_mouse() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    assert_eq!(state.focus_event(&FocusEvent::Out), None);
    assert!(state.is_pressed());
    // Nothing to release.
    let mut state = PressState::default();
    assert_eq!(state.focus_event(&FocusEvent::Out), None);
}

#[test]
fn losing_mouse_grab_releases_without_click() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    assert_eq!(state.mouse_grab_lost(), RELEASE_WITHOUT_CLICK);
    assert!(!state.is_pressed());
    assert_eq!(state.mouse_input(&mouse_release()), None);
    assert_eq!(state.mouse_grab_lost(), None);
}

#[test]
fn losing_mouse_grab_outside_prevents_pressing_on_return() {
    let mut state = PressState::default();
    state.mouse_input(&mouse_press());
    state.mouse_move(false, true);
    assert_eq!(state.mouse_grab_lost(), None);
    assert_eq!(state.mouse_move(true, true), None);
    assert!(!state.is_pressed());
}
