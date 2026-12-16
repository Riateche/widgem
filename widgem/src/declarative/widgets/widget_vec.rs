use crate::declarative::{
    children::Children,
    key::Key,
    widget::{
        Render, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon, WidgetFlags,
    },
};

#[cfg(test)]
mod tests;

/// Atomic widget that groups its children without affecting layout or windowing:
/// the children act as if they were direct children of the parent of the `WidgetVec`.
#[derive(Debug, Clone, Default, Render)]
#[flags(atomic)]
pub struct WidgetVec {
    children: Children,
    common: WidgetCommon,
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

    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self { children, common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.children.update(children);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn children(&self) -> Option<Children> {
        Some(self.children.clone())
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}
