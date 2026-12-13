use crate::declarative::{
    event::{Event, EventEmitter, Handler},
    input::{Action, KeyCode, KeyboardInput},
    property::Property,
    render_context::RenderContext,
    widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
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
#[derive(Debug, Clone, Default)]
pub struct TextInput {
    value: Property<String>,
    value_edited: EventEmitter<String>,
}

impl TextInput {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the edited text.
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Property::specified(value.into());
        self
    }

    /// Registers a handler called with the new value when the user edits the text.
    pub fn on_value_edited<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self {
        self.value_edited.add_handler(ctx, handler);
        self
    }

    pub fn value(&self) -> &str {
        self.value.get()
    }

    fn layout_keyboard_input(&mut self, event: Event<KeyboardInput>) -> anyhow::Result<()> {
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

impl Widget for TextInput {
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

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            value,
            value_edited,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let modified = self.value.reconcile(value.clone());
        self.value_edited.update(value_edited);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
