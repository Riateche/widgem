//! Input events.

pub use self::{
    key::{
        FocusEvent, FocusReason, InputMethodEvent, KeyCode, KeyEvents, KeyboardInput,
        WidgetWithKeyEvents,
    },
    mouse::{
        MouseEnterEvent, MouseEvents, MouseGrabLostEvent, MouseInputEvent, MouseLeaveEvent,
        MouseMoveEvent, MouseScrollEvent, WidgetWithMouseEvents,
    },
};

#[cfg(test)]
mod tests;

mod key;
mod mouse;

/// What happened to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Down,
    Up,
}
