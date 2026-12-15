use crate::declarative::{
    input::{MouseEvents, mouse_events_methods},
    widget::{Render, TypeMismatch, Widget, WidgetBox, WidgetFlags, update_field},
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a text.
#[derive(Debug, Clone, Render)]
#[flags(atomic)]
pub struct Text {
    text: String,
    mouse_events: MouseEvents,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mouse_events: MouseEvents::default(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    mouse_events_methods!(mouse_events);
}

impl Widget for Text {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self { text, mouse_events } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.text, text);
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
