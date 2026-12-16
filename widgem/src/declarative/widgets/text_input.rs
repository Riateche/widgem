use crate::declarative::{
    event::{Event, EventEmitter},
    input::{Action, KeyCode, KeyboardInput, WidgetWithKeyEvents},
    property::Property,
    render_context::RenderContext,
    style::Style,
    widget::{Render, Widget, WidgetArc, WidgetCommon},
    widgets::{Direction, Layout, Line, Orientation, Text},
};

#[cfg(test)]
mod tests;

/// A single-line text editor.
///
/// Renders a `Layout` with the children `text` (a `Text` displaying the value)
/// and `cursor` (a vertical `Line`).
///
/// When a key press changes the text, emits `value_edited` with the new value.
/// If `value` is not specified, the input also keeps the new value itself.
/// If it is specified, the value changes only when a new value is specified,
/// normally by the handler of `value_edited`.
#[derive(Debug, Clone, Default, Widget)]
pub struct TextInput {
    /// The edited text.
    value: Property<String>,
    /// Emitted with the new value when the user edits the text.
    value_edited: EventEmitter<String>,
    style: Style,
    common: WidgetCommon,
}

impl TextInput {
    fn layout_keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.action != Action::Down {
            return Ok(());
        }
        let mut value = self.value.get().clone();
        match input.key {
            KeyCode::Char(char) => value.push(char),
            KeyCode::Space => value.push(' '),
            KeyCode::Backspace => {
                if value.pop().is_none() {
                    return Ok(());
                }
            }
            KeyCode::Enter => return Ok(()),
        }
        self.value_edited.emit(value.clone());
        self.value.set_if_unspecified(value);
        Ok(())
    }
}

impl Render for TextInput {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Layout::new()
            .with_direction(Direction::Row)
            .with_child("text", Text::new(self.value()).arc())?
            .with_child(
                "cursor",
                Line::new().with_orientation(Orientation::Vertical).arc(),
            )?
            .on_keyboard_input(ctx, Self::layout_keyboard_input)
            .arc())
    }
}
