use crate::declarative::{
    children::Children,
    key::Key,
    widget::{Render, TypeMismatch, Widget, WidgetArc, WidgetBox, WidgetFlags},
};

#[cfg(test)]
mod tests;

/// Atomic widget that groups its children without affecting layout or windowing:
/// the children act as if they were direct children of the parent of the `WidgetVec`.
#[derive(Debug, Clone, Default, Render)]
#[flags(atomic)]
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

impl Widget for WidgetVec {
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::atomic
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
