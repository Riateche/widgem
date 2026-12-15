use {
    crate::declarative::{
        children::Children,
        key::Key,
        render_context::RenderContext,
        widget::{Render, TypeMismatch, Widget, WidgetArc, WidgetBox},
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

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }
}

impl Render for WidgetVec {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("WidgetVec is an atomic widget and cannot be rendered")
    }
}

impl Widget for WidgetVec {
    fn can_render(&self) -> bool {
        false
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self { children } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(self.children.update(children))
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn children(&self) -> Option<Children> {
        Some(self.children.clone())
    }
}
