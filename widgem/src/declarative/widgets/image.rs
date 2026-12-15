use crate::declarative::{
    input::{MouseEvents, mouse_events_methods},
    widget::{Render, TypeMismatch, Widget, WidgetBox, WidgetFlags, update_field},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a raster or vector image.
#[derive(Debug, Clone, Render)]
#[flags(atomic)]
pub struct Image {
    source: String,
    mouse_events: MouseEvents,
}

impl Image {
    /// Creates an image loaded from `source` (e.g. a file path).
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            mouse_events: MouseEvents::default(),
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    mouse_events_methods!(mouse_events);
}

impl Widget for Image {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            source,
            mouse_events,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.source, source);
        self.mouse_events.update(mouse_events);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn mouse_events(&self) -> Option<&MouseEvents> {
        Some(&self.mouse_events)
    }
}
