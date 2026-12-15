use {
    crate::declarative::{
        input::{MouseEvents, mouse_events_methods},
        property::Property,
        render_context::RenderContext,
        widget::{Render, TypeMismatch, Widget, WidgetArc, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Atomic widget that displays a straight line.
#[derive(Debug, Clone, Default)]
pub struct Line {
    orientation: Property<Orientation>,
    mouse_events: MouseEvents,
}

impl Line {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = Property::specified(orientation);
        self
    }

    pub fn orientation(&self) -> Orientation {
        *self.orientation.get()
    }

    mouse_events_methods!(mouse_events);
}

impl Render for Line {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Line is an atomic widget and cannot be rendered")
    }
}

impl Widget for Line {
    fn can_render(&self) -> bool {
        false
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            orientation,
            mouse_events,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= self.orientation.reconcile(*orientation);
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
