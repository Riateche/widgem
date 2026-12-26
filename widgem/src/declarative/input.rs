//! Input events.

pub use self::{
    key::{
        FocusEvent, FocusReason, InputMethodEvent, KeyEvents, KeyboardInput, WidgetWithKeyEvents,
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
