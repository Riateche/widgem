use crate::declarative::{
    input::MouseEvents,
    style::{Style, TextStyle, WidgetWithItemStyle},
    widget::{Render, Widget, WidgetCommon},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a text.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
#[style_computer(TextStyle::compute)]
pub struct Text {
    #[required]
    text: String,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
}

impl WidgetWithItemStyle for Text {}
