use crate::declarative::{
    children::Children,
    input::{KeyEvents, MouseEvents, WidgetWithKeyEvents, WidgetWithMouseEvents},
    key::Key,
    render_context::RenderContext,
    render_output::RenderOutput,
    style::{
        Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle, WidgetWithStyle,
    },
    widget::{Render, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
};

#[cfg(test)]
mod tests;

/// A widget that arranges its children and clips them to its area.
///
/// The children are arranged vertically by default. Use `with_grid_auto_flow`
/// (or `grid-auto-flow` in CSS) to arrange them horizontally.
#[derive(Debug, Clone, Default)]
pub struct Layout {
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

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }
}

impl Render for Layout {
    /// Returns the children.
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Layout {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            children,
            mouse_events,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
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

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_key_events_mut(&mut self) -> Option<&mut dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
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
