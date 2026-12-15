use crate::declarative::{
    input::MouseEvents,
    widget::{Render, Widget},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a raster or vector image.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
pub struct Image {
    /// Source of the image (e.g. a file path).
    #[required]
    source: String,
    mouse_events: MouseEvents,
}
