use {
    crate::declarative::{
        children::Children,
        input::{KeyEvents, MouseEvents, key_events_methods, mouse_events_methods},
        key::Key,
        property::Property,
        render_context::RenderContext,
        widget::{Render, TypeMismatch, Widget, WidgetArc, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

/// Direction in which a `Layout` arranges its children.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    Row,
    #[default]
    Column,
}

/// Atomic widget that arranges its children and clips them to its area.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    direction: Property<Direction>,
    padding: Property<u32>,
    children: Children,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
}

impl Layout {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_direction(mut self, direction: Direction) -> Self {
        self.direction = Property::specified(direction);
        self
    }

    pub fn with_padding(mut self, padding: u32) -> Self {
        self.padding = Property::specified(padding);
        self
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn direction(&self) -> Direction {
        *self.direction.get()
    }

    pub fn padding(&self) -> u32 {
        *self.padding.get()
    }

    mouse_events_methods!(mouse_events);
    key_events_methods!(key_events);
}

impl Render for Layout {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Layout is an atomic widget and cannot be rendered")
    }
}

impl Widget for Layout {
    fn can_render(&self) -> bool {
        false
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            direction,
            padding,
            children,
            mouse_events,
            key_events,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= self.direction.reconcile(*direction);
        modified |= self.padding.reconcile(*padding);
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
