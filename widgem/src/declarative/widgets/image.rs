use crate::{
    declarative::{
        input::MouseEvents,
        layout::WidgetWithSizeHint,
        render_context::RenderContext,
        render_output::RenderOutput,
        style::{ImageStyle, InheritedStyle, Style, WidgetWithItemStyle},
        system::System,
        widget::{Render, Widget, WidgetCommon},
    },
    pixmap::Pixmap,
    types::{PhysicalPixels, Size},
};

#[cfg(test)]
mod tests;

/// A widget that displays an image.
#[derive(Debug, Clone, Widget)]
#[style_computer(ImageStyle::compute)]
#[extensions(WidgetWithSizeHint)]
pub struct Image {
    /// The image to display. The widget is modified by an update only if the new pixmap
    /// is not a clone of the current one (see `Pixmap`).
    #[required]
    pixmap: Pixmap,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
}

impl Render for Image {
    /// Returns nothing: the widget displays the image itself.
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(RenderOutput::new())
    }
}

impl WidgetWithSizeHint for Image {
    /// Returns the size of the image: the size of the pixmap scaled by the zoom
    /// and the window scale of `style`, rounded up. The image is not scaled to fit into `width`.
    fn size_hint(
        &mut self,
        _system: &mut System,
        style: &InheritedStyle,
        _width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        let size = self.pixmap.size();
        Ok(Size::new(
            size.x().mul_f32_ceil(style.total_scale()),
            size.y().mul_f32_ceil(style.total_scale()),
        ))
    }
}

impl WidgetWithItemStyle for Image {}
