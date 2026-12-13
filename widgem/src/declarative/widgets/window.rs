use {
    crate::declarative::{
        children::Children,
        key::Key,
        render_context::RenderContext,
        widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

/// Atomic widget backed by an OS window. It delimits layout areas.
#[derive(Debug, Clone)]
pub struct Window {
    title: String,
    children: Children,
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            children: Children::new(),
        }
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

impl Widget for Window {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Window is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { title, children } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.title.clone_from(title);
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
