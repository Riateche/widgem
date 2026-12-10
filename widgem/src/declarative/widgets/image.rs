use {
    crate::declarative::{
        render_context::RenderContext,
        widget::{Widget, WidgetBox},
    },
    anyhow::bail,
};

#[cfg(test)]
mod tests;

/// Atomic widget that displays a raster or vector image.
#[derive(Debug, Clone)]
pub struct Image {
    source: String,
}

impl Image {
    /// Creates an image loaded from `source` (e.g. a file path).
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }
}

impl Widget for Image {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        bail!("Image is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { source } = *new.downcast::<Self>()?;
        self.source = source;
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
