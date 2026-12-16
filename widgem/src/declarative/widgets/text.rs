use crate::declarative::{
    input::MouseEvents,
    style::StyleProperties,
    widget::{Render, Widget, WidgetCommon},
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
    style: StyleProperties,
    common: WidgetCommon,
}
