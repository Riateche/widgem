use {
    crate::declarative::{
        children::Children,
        key::Key,
        render_context::RenderContext,
        widget::{Widget, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

/// Atomic widget that groups its children without affecting layout or windowing:
/// the children act as if they were direct children of the parent of the `WidgetVec`.
#[derive(Debug, Clone, Default)]
pub struct WidgetVec {
    children: Children,
}

impl WidgetVec {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetBox) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn children(&self) -> &Children {
        &self.children
    }
}

impl Widget for WidgetVec {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        bail!("WidgetVec is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { children } = *new.downcast::<Self>()?;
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
