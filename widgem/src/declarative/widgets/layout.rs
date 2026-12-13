use {
    crate::declarative::{
        children::Children,
        key::Key,
        property::Property,
        render_context::RenderContext,
        widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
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
}

impl Widget for Layout {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Layout is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self {
            direction,
            padding,
            children,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.direction.reconcile(*direction);
        self.padding.reconcile(*padding);
        self.children = children.clone();
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn children(&self) -> Option<Children> {
        Some(self.children.clone())
    }
}
