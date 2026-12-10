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

    /// Appends a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetBox) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn children(&self) -> &Children {
        &self.children
    }
}

impl Widget for Window {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        bail!("Window is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { title, children } = *new.downcast::<Self>()?;
        self.title = title;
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
