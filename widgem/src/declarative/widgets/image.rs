use {
    crate::{
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            draw::{DrawContext, WidgetWithDraw},
            event::Event,
            input::{MouseEvents, WidgetWithMouseEvents},
            layout::{SizeHint, SizeHintRequest, WidgetWithSizeHint},
            property::Property,
            style::{
                ImageStyle, Style, StyleComputer, WidgetStyle, WidgetWithItemStyle, WidgetWithStyle,
            },
            system::System,
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon},
        },
        pixmap::Pixmap,
        types::Size,
    },
    derive_more::Debug,
    tiny_skia::Transform,
};

#[cfg(test)]
mod tests;

/// A widget that displays an image.
///
/// The image is specified by the widget (see `new`) or by the stylesheet
/// (`content: url('image.svg')`), which takes priority. The stylesheet can only
/// specify an SVG image. If it cannot be loaded, a warning is logged,
/// and the image specified by the widget is displayed.
///
/// If there is no image, the widget displays nothing and its size is zero,
/// so it doesn't take any space in the grid of the parent, unless its style specifies a size.
#[derive(Debug, Clone)]
pub struct Image {
    pixmap: Property<Option<Pixmap>>,
    /// See `with_prescaled`.
    prescaled: Property<bool>,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Image {
    /// Creates a widget that displays `pixmap`, unless the stylesheet specifies another image.
    pub fn new(pixmap: Pixmap) -> Self {
        Self {
            pixmap: Property::specified(Some(pixmap)),
            ..Self::from_style()
        }
    }

    /// Creates a widget that only displays the image specified by the stylesheet.
    pub fn from_style() -> Self {
        Self {
            pixmap: Property::unspecified(None),
            prescaled: Property::unspecified(false),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
        }
    }

    /// Sets whether the image specified by the widget is already in physical pixels:
    /// it's displayed as it is, without being scaled by the zoom and the scale
    /// of the window. It's not by default.
    ///
    /// This is for an image that the application renders itself for the scale
    /// of the widget. The image specified by the stylesheet is not affected.
    pub fn with_prescaled(mut self, prescaled: bool) -> Self {
        self.prescaled.specify(prescaled);
        self
    }

    /// Whether the image specified by the widget is displayed without scaling
    /// (see `with_prescaled`).
    pub fn is_prescaled(&self) -> bool {
        *self.prescaled.get()
    }

    /// The image specified by the widget. The stylesheet can replace it with another one.
    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.pixmap.get().as_ref()
    }

    /// Returns the displayed image and the scale that it must be drawn with.
    /// `style` is the style of the widget.
    ///
    /// The image specified by the stylesheet is taken from `system`,
    /// which loads it once (see `System::style_image`).
    fn displayed(&self, system: &mut System, style: WidgetStyle<'_>) -> Option<(Pixmap, f32)> {
        let scale = style.inherited().total_scale();
        let url = style
            .style::<ImageStyle>()
            .and_then(|style| style.content.as_ref());
        if let Some(pixmap) = url.and_then(|url| system.style_image(url, scale)) {
            // It's rendered with the right scale already.
            return Some((pixmap, 1.0));
        }
        let scale = if self.is_prescaled() { 1.0 } else { scale };
        Some((self.pixmap()?.clone(), scale))
    }
}

impl Widget for Image {
    /// The widget is modified only if the new pixmap is not a clone
    /// of the current one (see `Pixmap`).
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            pixmap,
            prescaled,
            mouse_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.pixmap.update(pixmap);
        flags |= self.prescaled.update(prescaled);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn style_computer(&self) -> Option<StyleComputer> {
        Some(ImageStyle::compute)
    }

    fn as_widget_with_size_hint(&self) -> Option<&dyn WidgetWithSizeHint> {
        Some(self)
    }

    fn as_widget_with_draw(&self) -> Option<&dyn WidgetWithDraw> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<MouseEvents> for Image {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Image {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Image {}

impl AsRef<Style> for Image {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Image {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Image {}

impl WidgetWithItemStyle for Image {}

impl Build for Image {
    /// Returns nothing: the widget displays the image itself.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl WidgetWithSizeHint for Image {
    /// Returns the size of the image scaled by the zoom and the window scale of `style`
    /// (unless it's prescaled, see `Image::with_prescaled`), rounded up. The image is not scaled to fit into the requested width.
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let style = request.style();
        let Some((pixmap, scale)) = self.displayed(request.system(), style) else {
            return Ok(SizeHint::default());
        };
        let size = Size::new(
            pixmap.size_x().mul_f32_ceil(scale),
            pixmap.size_y().mul_f32_ceil(scale),
        );
        Ok(size.into())
    }
}

impl WidgetWithDraw for Image {
    /// Draws the image scaled by the zoom and the window scale of the style
    /// (unless it's prescaled, see `Image::with_prescaled`), so it takes the size returned by `size_hint`. It's inside the paddings
    /// and the border of the widget.
    fn draw(&self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()> {
        let style = ctx.style();
        let top_left = ctx.content_rect().top_left();
        if let Some((pixmap, scale)) = self.displayed(ctx.system(), style) {
            ctx.painter().draw_pixmap(
                top_left,
                pixmap.as_tiny_skia_ref(),
                Transform::from_scale(scale, scale),
            );
        }
        Ok(())
    }
}
