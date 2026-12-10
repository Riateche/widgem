use {
    crate::declarative::{
        children::Children,
        key::Key,
        property::Property,
        render_context::RenderContext,
        widget::{Widget, WidgetBox},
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

    /// Appends a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetBox) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn direction(&self) -> Direction {
        *self.direction.get()
    }

    pub fn padding(&self) -> u32 {
        *self.padding.get()
    }

    pub fn children(&self) -> &Children {
        &self.children
    }
}

impl Widget for Layout {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        bail!("Layout is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self {
            direction,
            padding,
            children,
        } = *new.downcast::<Self>()?;
        self.direction.reconcile(direction);
        self.padding.reconcile(padding);
        self.children = children;
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn take_children(&mut self) -> Option<Children> {
        Some(self.children.take())
    }
}
