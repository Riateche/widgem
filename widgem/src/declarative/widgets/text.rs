use {
    crate::{
        declarative::{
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
        text::{edit::Edit, editor::Editor, unrestricted_text_size},
        types::{LogicalPixels, PhysicalPixels, Size},
    },
    anyhow::{Context, bail},
    cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping},
    std::fmt::{self, Debug},
};

#[cfg(test)]
mod tests;

/// Number of physical pixels in a logical pixel at `zoom: 1`.
// TODO: use the scale factor of the window.
const SCALE: f32 = 1.0;

/// Atomic widget that displays a text.
#[derive(Clone)]
pub struct Text {
    text: String,
    mouse_events: MouseEvents,
    style: Style,
    common: WidgetCommon,
    /// Shaped text. It exists only in a persistent widget: it's created by `added`.
    editor: Option<Editor<'static>>,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
            editor: None,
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
        let value = value.to_physical(style.zoom * SCALE).to_i32();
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

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn as_widget_with_size_hint(&mut self) -> Option<&mut dyn WidgetWithSizeHint> {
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
