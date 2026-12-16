use crate::declarative::{
    children::Children,
    input::{KeyEvents, MouseEvents, key_events_methods, mouse_events_methods},
    key::Key,
    property::Property,
    style::{LayoutStyle, StyleComputer, StyleProperties, style_properties_methods},
    widget::{
        Render, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon, WidgetFlags,
    },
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
#[derive(Debug, Clone, Default, Render)]
#[flags(atomic)]
pub struct Layout {
    direction: Property<Direction>,
    padding: Property<u32>,
    children: Children,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
    style: StyleProperties,
    common: WidgetCommon,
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
    style_properties_methods!(style);
}

impl Widget for Layout {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
    }

    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            direction,
            padding,
            children,
            mouse_events,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.direction.reconcile(*direction);
        flags |= self.padding.reconcile(*padding);
        flags |= self.children.update(children);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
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

    fn style_properties(&self) -> Option<&StyleProperties> {
        Some(&self.style)
    }

    fn style_computer(&self) -> Option<StyleComputer> {
        Some(LayoutStyle::compute)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}
