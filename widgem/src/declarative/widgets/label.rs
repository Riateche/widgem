use crate::declarative::{
    accessibility::{
        Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest, LabelSlotId,
        WidgetWithAccessibility,
    },
    build_context::BuildContext,
    build_output::BuildOutput,
    event::Event,
    key::KeyPath,
    style::{Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle},
    widget::{Build, Widget, WidgetCommon},
    widgets::Text,
};

#[cfg(test)]
mod tests;

/// A text that describes another widget or a part of the interface.
///
/// Builds the child `text`: a `Text` that shows the text of the label.
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// A label created with `Label::new` is not linked to anything. A label created
/// from a `LabelSlot` (see `LabelSlot::label`) describes the widgets that are
/// labelled by the slot: their nodes report the node of the label as `labelled_by`,
/// and a mouse press on the label gives the keyboard focus to the labelled widget.
#[derive(Debug, Clone, Widget)]
#[extensions(WidgetWithAccessibility)]
pub struct Label {
    /// The text of the label.
    #[required]
    text: String,
    style: Style,
    accessibility: Accessibility,
    common: WidgetCommon,
}

impl WidgetWithAccessibility for Label {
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
        anyhow::bail!("unsupported action of a label: {:?}", event.data().action)
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child("text"))
    }
}

impl Build for Label {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new().with_child("text", Text::new(self.text()).arc())
    }
}

impl WidgetWithItemStyle for Label {}
impl WidgetWithBackground for Label {}
impl WidgetWithLayoutStyle for Label {}

/// Links a label to the widget that it describes, e.g. to a text input.
///
/// The widget that builds both of them creates a slot, creates the label from it
/// (see `label`), and passes the slot to the described widget
/// (see `WidgetWithAccessibility::with_label`):
///
/// ```ignore
/// let username = LabelSlot::new("Username");
/// Layout::new()
///     .with_child("label_username", username.label().arc())?
///     .with_child("input_username", TextInput::new().with_label(username).arc())?
/// ```
///
/// The node of the described widget then reports the node of the label
/// (`accesskit::Node::set_labelled_by`), and a mouse press on the label
/// gives the keyboard focus to the described widget.
///
/// The slot stores an id (see `LabelSlotId`) that is unique for each call of `new`.
/// The label and the described widget don't have to be built by the same widget:
/// they are linked if they are anywhere in the same window and have the id
/// of the same slot. If a slot has multiple labels, all of them describe the widget.
/// If multiple widgets are labelled by a slot, a mouse press on a label gives
/// the focus to the first of them that can receive it.
///
/// A slot can be created in `build`. It gets a new id each time, but that doesn't
/// cause the label or the described widget to be built again: the link only refers
/// to the widgets, which stay the same. If a widget between the creator of the slot
/// and one of the linked widgets fails to build, that widget keeps the old id,
/// and the link is lost until the next successful build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelSlot {
    id: LabelSlotId,
    text: String,
}

impl LabelSlot {
    /// Creates a slot with a new id and the text of its labels.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            id: LabelSlotId::new(),
            text: text.into(),
        }
    }

    pub fn id(&self) -> LabelSlotId {
        self.id
    }

    /// The text of the labels of the slot.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Creates a label that describes the widgets labelled by the slot.
    pub fn label(&self) -> Label {
        let mut label = Label::new(self.text());
        label.accessibility.set_label_for(Some(self.id));
        label
    }
}

impl From<LabelSlot> for LabelSlotId {
    fn from(slot: LabelSlot) -> Self {
        slot.id
    }
}

impl From<&LabelSlot> for LabelSlotId {
    fn from(slot: &LabelSlot) -> Self {
        slot.id
    }
}
