use crate::declarative::{
    event::{Event, EventEmitter},
    input::{Action, KeyCode, KeyboardInput, MouseButton, MouseInput},
    property::Property,
    render_context::RenderContext,
    style::StyleProperties,
    widget::{Render, Widget, WidgetArc, WidgetCommon},
    widgets::{Direction, Image, Layout, Text},
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
/// Renders a `Layout` with the children `icon` (an `Image`, if the icon is set)
/// and `text` (a `Text`). Emits `triggered` when the left mouse button is pressed
/// over the button or the Space key is pressed. While the mouse button or the key
/// is held down, the button has the `:active` pseudo-class.
#[derive(Debug, Clone, Widget)]
pub struct Button {
    #[required]
    text: String,
    /// The source of the image displayed before the text.
    icon: Property<Option<String>>,
    /// Whether `triggered` is emitted repeatedly while the button is held down.
    ///
    /// The value is only stored: repeating needs a timer, which does not exist yet.
    auto_repeat: Property<bool>,
    /// Whether the button is displayed. A button that is not visible
    /// renders an empty `Layout` and cannot be triggered.
    #[property(default = true)]
    visible: Property<bool>,
    /// Emitted when the button is pressed.
    triggered: EventEmitter<()>,
    style: StyleProperties,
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
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let mut layout = Layout::new().with_direction(Direction::Row);
        if !self.visible() {
            return Ok(layout.arc());
        }
        if let Some(icon) = self.icon() {
            layout = layout.with_child("icon", Image::new(icon).arc())?;
        }
        Ok(layout
            .with_child("text", Text::new(&self.text).arc())?
            .on_mouse_input(ctx, Self::layout_mouse_input)
            .on_keyboard_input(ctx, Self::layout_keyboard_input)
            .arc())
    }
}
