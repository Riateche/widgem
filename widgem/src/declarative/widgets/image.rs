use crate::{
    declarative::{
        input::MouseEvents,
        style::{ImageStyle, Style, WidgetWithItemStyle},
        widget::{Render, Widget, WidgetCommon},
    },
    pixmap::Pixmap,
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays an image.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
#[style_computer(ImageStyle::compute)]
pub struct Image {
    /// The image to display. The widget is modified by an update only if the new pixmap
    /// is not a clone of the current one (see `Pixmap`).
    #[required]
    pixmap: Pixmap,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
}

impl WidgetWithItemStyle for Image {}
