use {
    crate::declarative::{
        property::Property,
        render_context::RenderContext,
        widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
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
}

impl Widget for Line {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Line is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { orientation } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.orientation.reconcile(*orientation);
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
