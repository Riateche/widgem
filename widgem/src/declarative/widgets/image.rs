use {
    crate::{
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            draw::{DrawContext, WidgetWithDraw},
            input::MouseEvents,
            layout::WidgetWithSizeHint,
            style::{ImageStyle, InheritedStyle, Style},
            system::System,
            widget::{Build, Widget, WidgetCommon},
        },
        pixmap::Pixmap,
        types::{PhysicalPixels, Point, Size},
    },
    tiny_skia::Transform,
};

#[cfg(test)]
mod tests;

/// A widget that displays an image.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle)]
#[style_computer(ImageStyle::compute)]
#[provide_extensions(WidgetWithSizeHint, WidgetWithDraw)]
pub struct Image {
    /// The image to display. The widget is modified by an update only if the new pixmap
    /// is not a clone of the current one (see `Pixmap`).
    #[required]
    pixmap: Pixmap,
    #[derive_extension]
    mouse_events: MouseEvents,
    #[derive_extension]
    style: Style,
    common: WidgetCommon,
}

impl Build for Image {
    /// Returns nothing: the widget displays the image itself.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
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

impl WidgetWithDraw for Image {
    /// Draws the pixmap scaled by the zoom and the window scale of the style,
    /// so it takes the size returned by `size_hint`.
    fn draw(&mut self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()> {
        let scale = ctx.style().total_scale();
        ctx.painter().draw_pixmap(
            Point::default(),
            self.pixmap.as_tiny_skia_ref(),
            Transform::from_scale(scale, scale),
        );
        Ok(())
    }
}
