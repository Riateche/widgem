//! Pressing of the widgets that are held down and released like a button.

use {
    crate::input::{FocusEvent, KeyboardInput, MouseInputEvent},
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    },
};

#[cfg(test)]
mod tests;

/// Whether a widget is pressed with the left mouse button or with the Space key.
///
/// The widget passes its mouse, keyboard and focus events to the functions of this type.
/// Each of them returns how the pressed state has changed, if it has.
///
/// - The left mouse button presses the widget and releases it.
/// - The Space key works like the mouse button. The events repeated by the OS
///   while the key is held down are ignored.
/// - The mouse takes over a widget that is held down with the Space key.
///   The key is ignored while the mouse holds the widget.
/// - A widget that is held down with the mouse can stop being pressed when
///   the mouse pointer leaves it, and is pressed again when the pointer returns
///   (see `mouse_move`).
/// - The widget is released if it's held down and the release of the mouse button
///   or of the key cannot reach it any more (see `mouse_grab_lost` and `focus_event`).
#[derive(Debug, Clone, Default)]
pub(super) struct PressState {
    /// Whether the widget is pressed with the mouse or with the Space key.
    is_pressed: bool,
    /// Whether the widget is pressed and it was the Space key that pressed it.
    is_pressed_by_key: bool,
    /// Whether the widget was pressed with the mouse and stopped being pressed
    /// because the pointer left it.
    was_pressed_but_moved_out: bool,
}

/// A change of the pressed state of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PressChange {
    /// Whether the widget is pressed now.
    pub is_pressed: bool,
    /// Whether the user has pressed or released the mouse button or the Space key
    /// to make this change, so it's a part of a click. It's `false` if the pointer
    /// has left the widget or returned to it, and if the widget was released
    /// because the release of the button or of the key cannot reach it.
    pub is_click: bool,
}

/// Returns whether the input is a press or a release of the Space key.
pub(super) fn is_space_key(input: &KeyboardInput) -> bool {
    input.logical_key == Key::Named(NamedKey::Space)
        || input.physical_key == PhysicalKey::Code(KeyCode::Space)
}

impl PressState {
    pub(super) fn is_pressed(&self) -> bool {
        self.is_pressed
    }

    fn set_pressed(&mut self, value: bool, is_click: bool) -> Option<PressChange> {
        if self.is_pressed == value {
            return None;
        }
        self.is_pressed = value;
        if !value {
            self.is_pressed_by_key = false;
        }
        Some(PressChange {
            is_pressed: value,
            is_click,
        })
    }

    /// Handles a press or a release of the Space key (see `is_space_key`).
    pub(super) fn space_key_input(&mut self, input: &KeyboardInput) -> Option<PressChange> {
        if input.is_pressed() {
            if self.is_pressed || input.is_repeat {
                return None;
            }
            self.is_pressed_by_key = true;
            self.set_pressed(true, true)
        } else if self.is_pressed_by_key {
            self.set_pressed(false, true)
        } else {
            None
        }
    }

    /// Releases the widget if it's held down with the Space key and it loses the focus
    /// or its window becomes inactive: the release of the key would not reach it.
    pub(super) fn focus_event(&mut self, event: &FocusEvent) -> Option<PressChange> {
        let is_lost = match event {
            FocusEvent::Out | FocusEvent::WindowFocusChanged(false) => true,
            FocusEvent::In(_) | FocusEvent::WindowFocusChanged(true) => false,
        };
        if is_lost && self.is_pressed_by_key {
            self.set_pressed(false, false)
        } else {
            None
        }
    }

    /// Handles a press or a release of a mouse button. Only the left button
    /// changes the state.
    pub(super) fn mouse_input(&mut self, input: &MouseInputEvent) -> Option<PressChange> {
        if input.button() != MouseButton::Left {
            return None;
        }
        match input.state() {
            ElementState::Pressed => {
                // The mouse takes over a widget that is held down with the Space key.
                self.is_pressed_by_key = false;
                self.set_pressed(true, true)
            }
            ElementState::Released => {
                self.was_pressed_but_moved_out = false;
                if self.is_pressed_by_key {
                    None
                } else {
                    self.set_pressed(false, true)
                }
            }
        }
    }

    /// Handles a movement of the mouse pointer. `is_inside` is whether the pointer
    /// is over the widget.
    ///
    /// If `is_leave_sensitive` is set, a widget that is held down with the mouse
    /// stops being pressed when the pointer leaves it. In any case, it's pressed again
    /// when the pointer returns.
    pub(super) fn mouse_move(
        &mut self,
        is_inside: bool,
        is_leave_sensitive: bool,
    ) -> Option<PressChange> {
        if is_inside {
            if !self.was_pressed_but_moved_out {
                return None;
            }
            self.was_pressed_but_moved_out = false;
            self.set_pressed(true, false)
        } else if self.is_pressed && !self.is_pressed_by_key && is_leave_sensitive {
            self.was_pressed_but_moved_out = true;
            self.set_pressed(false, false)
        } else {
            None
        }
    }

    /// Releases the widget if it's still held down with the mouse:
    /// it hasn't received the release of the mouse button.
    pub(super) fn mouse_grab_lost(&mut self) -> Option<PressChange> {
        self.was_pressed_but_moved_out = false;
        if self.is_pressed_by_key {
            None
        } else {
            self.set_pressed(false, false)
        }
    }
}
