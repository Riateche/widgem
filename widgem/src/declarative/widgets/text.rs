use {
    crate::declarative::{
        render_context::RenderContext,
        widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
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

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Text is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { text } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.text.clone_from(text);
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
