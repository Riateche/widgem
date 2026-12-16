use crate::declarative::{
    children::Children,
    input::{KeyEvents, MouseEvents, WidgetWithKeyEvents, WidgetWithMouseEvents},
    key::Key,
    property::Property,
    style::{
        LayoutStyle, Style, StyleComputer, WidgetWithBackground, WidgetWithItemStyle,
        WidgetWithLayoutStyle, WidgetWithStyle,
    },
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
    children: Children,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
    style: Style,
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

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn direction(&self) -> Direction {
        *self.direction.get()
    }
}

impl Widget for Layout {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
    }

    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            direction,
            children,
            mouse_events,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.direction.reconcile(*direction);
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

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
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

impl WidgetWithMouseEvents for Layout {
    fn mouse_events(&self) -> &MouseEvents {
        &self.mouse_events
    }

    fn mouse_events_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithKeyEvents for Layout {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl WidgetWithStyle for Layout {
    fn style(&self) -> &Style {
        &self.style
    }

    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithItemStyle for Layout {}
impl WidgetWithBackground for Layout {}
impl WidgetWithLayoutStyle for Layout {}
