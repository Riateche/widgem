use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        key::KeyPath,
        property::Property,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::Text,
    },
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// A text that describes another widget or a part of the interface.
///
/// Builds the child `text`: a `Text` that shows the text of the label.
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// A label is not linked to anything by default. To make it describe another widget,
/// e.g. a text input, attach a reference to the label (see `Widget::with_ref`)
/// and pass the reference to that widget
/// (see `WidgetWithAccessibility::with_labelled_by`): the node of that widget reports
/// the node of the label as `labelled_by`, and a mouse press on the label
/// gives the keyboard focus to that widget.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct Label {
    /// The text of the label.
    #[property(required)]
    text: Property<String>,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl WidgetWithAccessibility for Label {
    /// Returns no nodes: the widget is described by the node of its `Text`.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(None)
    }

    /// Returns an error: the widget has no nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        anyhow::bail!("unsupported action of a label: {:?}", event.data().action)
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child("text"))
    }
}

impl Build for Label {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new().with_child(Text::new().with_text(self.text()).with_key("text").arc())
    }
}
