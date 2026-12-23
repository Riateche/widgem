use crate::declarative::{
    accessibility::{
        Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
        WidgetWithAccessibility,
    },
    event::{Event, EventEmitter},
    input::{KeyEvents, WidgetWithKeyEvents},
    key::KeyPath,
    property::Property,
    render_context::RenderContext,
    render_output::RenderOutput,
    style::{Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle},
    widget::{Render, Widget, WidgetCommon},
    widgets::Text,
};

#[cfg(test)]
mod tests;

/// A text editor for a text of many lines.
///
/// Renders the child `text`: an editable `Text` that shows the value.
/// The widget receives the keyboard focus, and the `Text` is its key event delegate:
/// it handles the keys and the events of the input method.
/// Enter starts a new line. Tab is not consumed, so it moves the focus
/// to the next widget.
///
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// When the user changes the text, emits `value_edited` with the new value.
/// If `value` is not specified, the widget also keeps the new value itself.
/// If it is specified, the value changes only when a new value is specified,
/// normally by the handler of `value_edited`.
#[derive(Debug, Clone, Default, Widget)]
#[extensions(WidgetWithKeyEvents, WidgetWithAccessibility)]
pub struct TextArea {
    /// The edited text.
    value: Property<String>,
    /// Emitted with the new value when the user edits the text.
    value_edited: EventEmitter<String>,
    key_events: KeyEvents,
    style: Style,
    accessibility: Accessibility,
    common: WidgetCommon,
}

impl TextArea {
    /// Handles the text changed by the user in the `Text`.
    fn text_edited(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.value_edited.emit(value.clone());
        self.value.set_if_unspecified(value);
        Ok(())
    }
}

impl WidgetWithKeyEvents for TextArea {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn key_event_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child("text"))
    }
}

impl WidgetWithAccessibility for TextArea {
    fn accessibility(&self) -> &Accessibility {
        &self.accessibility
    }

    fn accessibility_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }

    /// Returns no nodes: the widget is described by the node of its `Text`.
    fn accessibility_nodes(
        &mut self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(None)
    }

    /// Returns an error: the widget has no nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        anyhow::bail!(
            "unsupported action of a text area: {:?}",
            event.data().action
        )
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child("text"))
    }
}

impl Render for TextArea {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let text = Text::new(self.value())
            .with_editable(true)
            .with_multiline(true)
            .on_text_edited(ctx, Self::text_edited);
        RenderOutput::new().with_child("text", text.arc())
    }
}

impl WidgetWithItemStyle for TextArea {}
impl WidgetWithBackground for TextArea {}
impl WidgetWithLayoutStyle for TextArea {}
