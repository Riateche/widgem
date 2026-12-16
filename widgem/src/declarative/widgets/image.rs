use crate::declarative::{
    input::MouseEvents,
    style::{ImageStyle, Style, WidgetWithItemStyle},
    widget::{Render, Widget, WidgetCommon},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a raster or vector image.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
#[style_computer(ImageStyle::compute)]
pub struct Image {
    /// Source of the image (e.g. a file path).
    #[required]
    source: String,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
}

impl WidgetWithItemStyle for Image {}
