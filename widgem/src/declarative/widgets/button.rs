use crate::{
    declarative::{
        event::{Event, EventEmitter},
        input::{
            Action, KeyCode, KeyboardInput, MouseButton, MouseInput, WidgetWithKeyEvents,
            WidgetWithMouseEvents,
        },
        property::Property,
        render_context::RenderContext,
        render_output::RenderOutput,
        style::{
            Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle,
            values::GridAutoFlow,
        },
        widget::{Render, Widget, WidgetCommon},
        widgets::{Image, Layout, Text},
    },
    pixmap::Pixmap,
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
/// Renders a `Layout` with the children `icon` (an `Image`, if the icon is set)
/// and `text` (a `Text`), arranged horizontally. Emits `triggered` when the left mouse button is pressed
/// over the button or the Space key is pressed. While the mouse button or the key
/// is held down, the button has the `:active` pseudo-class.
#[derive(Debug, Clone, Widget)]
pub struct Button {
    #[required]
    text: String,
    /// The image displayed before the text.
    icon: Property<Option<Pixmap>>,
    /// Whether `triggered` is emitted repeatedly while the button is held down.
    ///
    /// The value is only stored: repeating needs a timer, which does not exist yet.
    auto_repeat: Property<bool>,
    /// Emitted when the button is pressed.
    triggered: EventEmitter<()>,
    style: Style,
    #[hidden]
    #[pseudoclass(active)]
    is_active: bool,
    common: WidgetCommon,
}

impl Button {
    fn layout_mouse_input(&mut self, event: Event<'_, MouseInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.button == MouseButton::Left {
            match input.action {
                Action::Down => {
                    self.is_active = true;
                    self.triggered.emit(());
                }
                Action::Up => self.is_active = false,
            }
        }
        Ok(())
    }

    fn layout_keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.key == KeyCode::Space {
            match input.action {
                Action::Down => {
                    self.is_active = true;
                    self.triggered.emit(());
                }
                Action::Up => self.is_active = false,
            }
        }
        Ok(())
    }
}

impl Render for Button {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut layout = Layout::new().with_grid_auto_flow(GridAutoFlow::Column);
        if let Some(icon) = self.icon() {
            layout = layout.with_child("icon", Image::new(icon.clone()).arc())?;
        }
        Ok(layout
            .with_child("text", Text::new(&self.text).arc())?
            .on_mouse_input(ctx, Self::layout_mouse_input)
            .on_keyboard_input(ctx, Self::layout_keyboard_input)
            .arc()
            .into())
    }
}

impl WidgetWithItemStyle for Button {}
impl WidgetWithBackground for Button {}
impl WidgetWithLayoutStyle for Button {}
