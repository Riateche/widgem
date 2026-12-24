use {
    crate::{
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            draw::{DrawContext, WidgetWithDraw},
            event::Event,
            input::{MouseEvents, WidgetWithMouseEvents},
            layout::WidgetWithSizeHint,
            property::Property,
            style::{
                ImageStyle, InheritedStyle, Style, StyleChange, StyleComputer, StyleUrl,
                WidgetWithItemStyle, WidgetWithStyle,
            },
            system::System,
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon},
        },
        pixmap::Pixmap,
        types::{PhysicalPixels, Point, Size},
    },
    anyhow::bail,
    tiny_skia::Transform,
    tracing::warn,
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
    mouse_events: MouseEvents,
    style: Style,
    /// The image specified by the stylesheet. `None` if it's not specified.
    css_content: Option<CssContent>,
    common: WidgetCommon,
}

/// An image specified by a stylesheet.
#[derive(Debug, Clone)]
struct CssContent {
    url: StyleUrl,
    /// The number of pixels of `pixmap` in a logical pixel.
    scale: f32,
    /// The image rendered with `scale`. `None` if it couldn't be loaded.
    pixmap: Option<Pixmap>,
}

impl CssContent {
    /// Loads the image. If it fails, a warning is logged.
    fn new(url: &StyleUrl, scale: f32) -> Self {
        let pixmap = match load_image(url, scale) {
            Ok(pixmap) => Some(pixmap),
            Err(error) => {
                warn!("failed to load image {:?}: {error:#}", url.path());
                None
            }
        };
        Self {
            url: url.clone(),
            scale,
            pixmap,
        }
    }
}

fn load_image(url: &StyleUrl, scale: f32) -> anyhow::Result<Pixmap> {
    if !url.path().ends_with(".svg") {
        bail!("only SVG images are supported");
    }
    Pixmap::from_svg(&url.load()?, scale)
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
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            css_content: None,
            common: WidgetCommon::default(),
        }
    }

    /// The image specified by the widget. The stylesheet can replace it with another one.
    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.pixmap.get().as_ref()
    }

    /// Returns the displayed image and the scale that it must be drawn with.
    /// `style` is the inherited style of the widget.
    fn displayed(&self, style: &InheritedStyle) -> Option<(&Pixmap, f32)> {
        let content = self.css_content.as_ref();
        if let Some(pixmap) = content.and_then(|content| content.pixmap.as_ref()) {
            // It's rendered with the right scale already.
            return Some((pixmap, 1.0));
        }
        Some((self.pixmap()?, style.total_scale()))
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
            mouse_events,
            style,
            css_content: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.pixmap.update(pixmap);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// Loads the image specified by the stylesheet, if the image or its scale has changed.
    fn style_changed(&mut self, event: Event<'_, StyleChange<'_>>) -> anyhow::Result<()> {
        let change = event.data();
        let scale = change.inherited().total_scale();
        let url = change
            .style::<ImageStyle>()
            .and_then(|style| style.content.as_ref());
        let Some(url) = url else {
            self.css_content = None;
            return Ok(());
        };
        let is_loaded = self
            .css_content
            .as_ref()
            .is_some_and(|content| content.url == *url && content.scale == scale);
        if !is_loaded {
            self.css_content = Some(CssContent::new(url, scale));
        }
        Ok(())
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

    fn as_widget_with_size_hint(&mut self) -> Option<&mut dyn WidgetWithSizeHint> {
        Some(self)
    }

    fn as_widget_with_draw(&mut self) -> Option<&mut dyn WidgetWithDraw> {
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
    /// Returns the size of the image scaled by the zoom and the window scale of `style`,
    /// rounded up. The image is not scaled to fit into `width`.
    fn size_hint(
        &mut self,
        _system: &mut System,
        style: &InheritedStyle,
        _width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        let Some((pixmap, scale)) = self.displayed(style) else {
            return Ok(Size::default());
        };
        Ok(Size::new(
            pixmap.size_x().mul_f32_ceil(scale),
            pixmap.size_y().mul_f32_ceil(scale),
        ))
    }
}

impl WidgetWithDraw for Image {
    /// Draws the image scaled by the zoom and the window scale of the style,
    /// so it takes the size returned by `size_hint`.
    fn draw(&mut self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()> {
        if let Some((pixmap, scale)) = self.displayed(ctx.style()) {
            ctx.painter().draw_pixmap(
                Point::default(),
                pixmap.as_tiny_skia_ref(),
                Transform::from_scale(scale, scale),
            );
        }
        Ok(())
    }
}
