use {
    crate::{
        declarative::{
            draw::{DrawContext, WidgetWithDraw},
            event::Event,
            input::{MouseEvents, WidgetWithMouseEvents},
            layout::WidgetWithSizeHint,
            render_context::RenderContext,
            render_output::RenderOutput,
            style::{
                InheritedStyle, Style, StyleChange, StyleComputer, TextStyle, WidgetWithItemStyle,
                WidgetWithStyle,
            },
            system::System,
            widget::{
                Render, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon, update_field,
            },
        },
        text::{
            edit::Edit,
            editor::{Editor, EditorDrawStyle},
            unrestricted_text_size,
        },
        types::{LogicalPixels, PhysicalPixels, Point, PpxSuffix, Size},
    },
    anyhow::{Context, bail},
    cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping},
    std::fmt::{self, Debug},
    tiny_skia::{Color, Paint, Pixmap, Shader, Transform},
};

#[cfg(test)]
mod tests;

/// A widget that displays a text.
#[derive(Clone)]
pub struct Text {
    text: String,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
    /// Shaped text. It exists only in a persistent widget: it's created by `added`.
    editor: Option<Editor<'static>>,
    /// Image of the text that was drawn last. It exists only in a persistent widget.
    image: Option<TextImage>,
}

/// Image of a text and what it depends on, apart from the content of the buffer.
#[derive(Clone)]
struct TextImage {
    pixmap: Pixmap,
    colors: TextColors,
}

/// Colors that a text is drawn with.
#[derive(Clone, Copy, PartialEq)]
struct TextColors {
    text: Color,
    selected_text: Color,
    selection_background: Color,
}

impl TextColors {
    fn new(style: &InheritedStyle) -> Self {
        Self {
            text: style.color,
            selected_text: style.selection_color.unwrap_or(style.color),
            selection_background: style.selection_background.unwrap_or(Color::TRANSPARENT),
        }
    }

    fn editor_style(&self) -> EditorDrawStyle {
        EditorDrawStyle {
            text_color: to_cosmic_color(self.text),
            cursor_color: to_cosmic_color(self.text),
            selection_color: to_cosmic_color(self.selection_background),
            selected_text_color: to_cosmic_color(self.selected_text),
        }
    }
}

fn to_cosmic_color(color: Color) -> cosmic_text::Color {
    let color = color.to_color_u8();
    cosmic_text::Color::rgba(color.red(), color.green(), color.blue(), color.alpha())
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
            editor: None,
            image: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the size of the text when its height is not restricted.
    ///
    /// If `width` is specified, the text is wrapped at that width. Otherwise, its width
    /// is not restricted either.
    ///
    /// Returns an error if this is not a persistent widget: only a widget
    /// that has been added to a tree can be measured. Also returns an error
    /// if `font_system` has no fonts: a text cannot be shaped without them.
    pub fn unrestricted_text_size(
        &mut self,
        font_system: &mut FontSystem,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        let editor = self
            .editor
            .as_mut()
            .context("Text is not added to a tree")?;
        if font_system.db().is_empty() {
            bail!("no fonts are loaded");
        }
        Ok(editor.with_buffer_mut(|buffer| {
            unrestricted_text_size(
                &mut buffer.borrow_with(font_system),
                width.map(|width| width.to_i32() as f32),
            )
        }))
    }
}

/// Font size and line height of a text with the specified style, in physical pixels.
fn metrics(style: &InheritedStyle) -> Metrics {
    let to_physical = |value: LogicalPixels| {
        let value = value.to_physical(style.total_scale()).to_i32();
        // `cosmic_text` doesn't support zero values.
        value.max(1) as f32
    };
    Metrics {
        font_size: to_physical(style.font_size),
        line_height: to_physical(style.line_height()),
    }
}

fn set_buffer_text(buffer: &mut Buffer, text: &str) {
    buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
}

impl Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            text,
            mouse_events,
            style,
            common,
            editor: _,
            image: _,
        } = self;
        f.debug_struct("Text")
            .field("text", text)
            .field("mouse_events", mouse_events)
            .field("style", style)
            .field("common", common)
            .finish()
    }
}

impl Render for Text {
    /// Returns nothing: the widget displays the text itself.
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(RenderOutput::new())
    }
}

impl Widget for Text {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            text,
            mouse_events,
            style,
            common,
            editor: _,
            image: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        let text_flags = update_field(&mut self.text, text);
        if text_flags.contains(UpdateFlags::data_modified) {
            if let Some(editor) = &mut self.editor {
                // The text is shaped when it's measured.
                editor.with_buffer_mut(|buffer| set_buffer_text(buffer, &self.text));
            }
        }
        flags |= text_flags;
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn added(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        // The metrics are replaced when the style is calculated.
        let mut buffer = Buffer::new_empty(metrics(&InheritedStyle::default()));
        set_buffer_text(&mut buffer, &self.text);
        let mut editor = Editor::new(buffer);
        editor.set_cursor_hidden(true);
        self.editor = Some(editor);
        Ok(())
    }

    fn style_changed(&mut self, event: Event<'_, StyleChange<'_>>) -> anyhow::Result<()> {
        let editor = self
            .editor
            .as_mut()
            .context("Text is not added to a tree")?;
        let metrics = metrics(event.data().inherited());
        editor.with_buffer_mut(|buffer| {
            if buffer.metrics() != metrics {
                buffer.set_metrics(metrics);
            }
        });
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

    fn as_widget_with_size_hint(&mut self) -> Option<&mut dyn WidgetWithSizeHint> {
        Some(self)
    }

    fn as_widget_with_draw(&mut self) -> Option<&mut dyn WidgetWithDraw> {
        Some(self)
    }

    fn style_computer(&self) -> Option<StyleComputer> {
        Some(TextStyle::compute)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl WidgetWithMouseEvents for Text {
    fn mouse_events(&self) -> &MouseEvents {
        &self.mouse_events
    }

    fn mouse_events_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithStyle for Text {
    fn style(&self) -> &Style {
        &self.style
    }

    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithItemStyle for Text {}

impl WidgetWithSizeHint for Text {
    fn size_hint(
        &mut self,
        system: &mut System,
        _style: &InheritedStyle,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        // The font size and the line height of `_style` are already applied
        // by `style_changed`.
        let width = width.map(|width| width.max(PhysicalPixels::ZERO));
        self.unrestricted_text_size(system.font_system_mut(), width)
    }
}

impl WidgetWithDraw for Text {
    /// Draws the text wrapped at the width of the widget, with the text color
    /// of the style. The text that doesn't fit into the size of the widget is not drawn.
    ///
    /// The image of the text is stored and drawn again while the text, the size
    /// and the style stay the same.
    ///
    /// Nothing is drawn if the application has no fonts. Returns an error
    /// if this is not a persistent widget.
    fn draw(&mut self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()> {
        let editor = self
            .editor
            .as_mut()
            .context("Text is not added to a tree")?;
        let size = ctx.size();
        if size.x() <= 0.ppx() || size.y() <= 0.ppx() {
            return Ok(());
        }
        let colors = TextColors::new(ctx.style());
        let (font_system, swash_cache) = ctx.system().font_system_and_swash_cache_mut();
        if font_system.db().is_empty() {
            return Ok(());
        }
        let buffer_size = (
            Some(size.x().to_i32() as f32),
            Some(size.y().to_i32() as f32),
        );
        editor.with_buffer_mut(|buffer| {
            // Changing the size sets the redraw flag of the buffer.
            if buffer.size() != buffer_size {
                buffer
                    .borrow_with(font_system)
                    .set_size(buffer_size.0, buffer_size.1);
            }
        });
        let pixmap_width = size.x().to_i32() as u32;
        let pixmap_height = size.y().to_i32() as u32;
        let is_image_valid = !editor.redraw()
            && self.image.as_ref().is_some_and(|image| {
                image.colors == colors
                    && image.pixmap.width() == pixmap_width
                    && image.pixmap.height() == pixmap_height
            });
        if !is_image_valid {
            editor.with_buffer_mut(|buffer| {
                buffer.borrow_with(font_system).shape_until_scroll(false);
            });
            let mut pixmap =
                Pixmap::new(pixmap_width, pixmap_height).context("failed to create pixmap")?;
            editor.draw(
                font_system,
                swash_cache,
                &colors.editor_style(),
                |x, y, width, height, color| {
                    let Some(rect) =
                        tiny_skia::Rect::from_xywh(x as f32, y as f32, width as f32, height as f32)
                    else {
                        return;
                    };
                    let color = Color::from_rgba8(color.r(), color.g(), color.b(), color.a());
                    let paint = Paint {
                        shader: Shader::SolidColor(color),
                        anti_alias: false,
                        ..Paint::default()
                    };
                    pixmap.fill_rect(rect, &paint, Transform::default(), None);
                },
            );
            editor.set_redraw(false);
            self.image = Some(TextImage { pixmap, colors });
        }
        if let Some(image) = &self.image {
            ctx.painter().draw_pixmap(
                Point::default(),
                image.pixmap.as_ref(),
                Transform::default(),
            );
        }
        Ok(())
    }
}
