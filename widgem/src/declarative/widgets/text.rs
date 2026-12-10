use {
    crate::declarative::{
        render_context::RenderContext,
        widget::{Widget, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a text.
#[derive(Debug, Clone)]
pub struct Text {
    text: String,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl Widget for Text {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        bail!("Text is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { text } = *new.downcast::<Self>()?;
        self.text = text;
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
