use crate::declarative::{
    event::{Event, EventEmitter},
    input::{Action, KeyCode, KeyEvents, KeyboardInput, WidgetWithKeyEvents},
    property::Property,
    render_context::RenderContext,
    render_output::RenderOutput,
    style::{Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle},
    widget::{Render, Widget, WidgetCommon},
    widgets::{Layout, Text},
};

#[cfg(test)]
mod tests;

/// A single-line text editor.
///
/// Renders a `Layout` with the child `text` (a `Text` displaying the value).
///
/// When a key press received by the input changes the text, emits `value_edited` with the new value.
/// If `value` is not specified, the input also keeps the new value itself.
/// If it is specified, the value changes only when a new value is specified,
/// normally by the handler of `value_edited`.
#[derive(Debug, Clone, Default, Widget)]
#[extensions(WidgetWithKeyEvents)]
pub struct TextInput {
    /// The edited text.
    value: Property<String>,
    /// Emitted with the new value when the user edits the text.
    value_edited: EventEmitter<String>,
    key_events: KeyEvents,
    style: Style,
    common: WidgetCommon,
}

impl WidgetWithKeyEvents for TextInput {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.action() != Action::Down {
            return Ok(false);
        }
        let mut value = self.value.get().clone();
        match input.key() {
            Some(KeyCode::Char(char)) => value.push(char),
            Some(KeyCode::Space) => value.push(' '),
            Some(KeyCode::Backspace) => {
                if value.pop().is_none() {
                    return Ok(true);
                }
            }
            Some(KeyCode::Enter) | None => return Ok(false),
        }
        self.value_edited.emit(value.clone());
        self.value.set_if_unspecified(value);
        Ok(true)
    }
}

impl Render for TextInput {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Layout::new()
            .with_child("text", Text::new(self.value()).arc())?
            .arc()
            .into())
    }
}

impl WidgetWithItemStyle for TextInput {}
impl WidgetWithBackground for TextInput {}
impl WidgetWithLayoutStyle for TextInput {}
