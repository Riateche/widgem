use {
    crate::declarative::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::{KeyEvents, WidgetWithKeyEvents},
        key::KeyPath,
        property::ObservableProperty,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{ScrollArea, Text},
    },
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// A text editor for a text of many lines.
///
/// Builds a `ScrollArea` that contains an editable `Text`
/// that shows the value. The text is wrapped at the width of the scroll area.
/// A text that is higher is scrolled vertically: with the scroll bar,
/// with the mouse wheel and when its cursor has to be shown (see `Text`).
///
/// The widget receives the keyboard focus, and the `Text` is its key event delegate:
/// it handles the keys and the events of the input method.
/// Enter starts a new line. Tab is not consumed, so it moves the focus
/// to the next widget.
///
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// When the user changes the text, the widget changes `value` or, if it's specified,
/// emits `value_change_requested` (see `ObservableProperty`).
#[derive(Debug, Clone, Default, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct TextArea {
    /// The edited text.
    value: ObservableProperty<String>,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl TextArea {
    /// Handles the text changed by the user in the `Text`.
    fn text_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.value.set_or_emit(event.into_data());
        Ok(())
    }

    /// Path of the `Text` relative to the widget.
    fn text_path() -> KeyPath {
        // The scroll area has the default key of a single child.
        KeyPath::root().child(0).child(ScrollArea::content_key())
    }
}

impl WidgetWithKeyEvents for TextArea {
    fn key_event_delegate(&self) -> Option<KeyPath> {
        Some(Self::text_path())
    }
}

impl WidgetWithAccessibility for TextArea {
    /// Returns no nodes: the widget is described by the node of its `Text`.
    fn accessibility_nodes(
        &self,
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
        Some(Self::text_path())
    }
}

impl Build for TextArea {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_text(self.value())
            .with_editable(true)
            .with_multiline(true)
            .on_text_change_requested(ctx, Self::text_change_requested);
        // The text adapts to the width of the scroll area.
        let scroll_area = ScrollArea::new(text.arc()).with_allow_expand_x(false);
        Ok(scroll_area.arc().into())
    }
}
