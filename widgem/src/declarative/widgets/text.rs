use crate::declarative::{
    input::MouseEvents,
    widget::{Render, Widget},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a text.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
pub struct Text {
    #[required]
    text: String,
    mouse_events: MouseEvents,
}
