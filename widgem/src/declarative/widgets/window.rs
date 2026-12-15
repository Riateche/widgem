use crate::declarative::{
    children::Children,
    input::{KeyEvents, MouseEvents, key_events_methods, mouse_events_methods},
    key::Key,
    widget::{Render, TypeMismatch, Widget, WidgetArc, WidgetBox, WidgetFlags, update_field},
};

#[cfg(test)]
mod tests;

/// Atomic widget backed by an OS window. It delimits layout areas.
#[derive(Debug, Clone, Render)]
#[flags(atomic)]
pub struct Window {
    title: String,
    children: Children,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            children: Children::new(),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
        }
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    mouse_events_methods!(mouse_events);
    key_events_methods!(key_events);
}

impl Widget for Window {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            title,
            children,
            mouse_events,
            key_events,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.title, title);
        modified |= self.children.update(children);
        self.mouse_events.update(mouse_events);
        self.key_events.update(key_events);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn children(&self) -> Option<Children> {
        Some(self.children.clone())
    }

    fn mouse_events(&self) -> Option<&MouseEvents> {
        Some(&self.mouse_events)
    }

    fn key_events(&self) -> Option<&KeyEvents> {
        Some(&self.key_events)
    }
}
