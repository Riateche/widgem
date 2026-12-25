//! What the widgets report to assistive technologies (e.g. screen readers)
//! through accesskit.
//!
//! See `WidgetWithAccessibility`.

use {
    crate::{
        declarative::{
            build_context::BuildContext,
            event::{DeliveredEvent, Event, Handler},
            key::KeyPath,
            widget::{UpdateFlags, Widget},
        },
        types::Size,
    },
    std::{
        fmt::{self, Debug},
        sync::atomic::{AtomicU64, Ordering},
    },
};

#[cfg(test)]
mod tests;

/// Identifies a label slot: the link between labels and the widgets
/// that they describe (see `LabelSlot`).
///
/// A widget that is a label of the slot and a widget that is labelled by the slot
/// (see `WidgetWithAccessibility::with_label`) are linked if they are
/// in the same window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LabelSlotId(u64);

impl LabelSlotId {
    /// Creates an id that differs from all other ids created in this process.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// Accessibility options of a widget: the state required for
/// the `WidgetWithAccessibility` extension trait.
///
/// Widgets that are visible to assistive technologies store this in a field
/// and implement `WidgetWithAccessibility`.
///
/// It also stores the label slots of the widget, which link a label to the widget
/// that it describes (see `LabelSlot`).
#[derive(Clone)]
pub struct Accessibility {
    is_enabled: bool,
    /// The slot that this widget is a label of.
    label_for: Option<LabelSlotId>,
    /// The slot whose labels describe this widget.
    labelled_by: Option<LabelSlotId>,
    /// Handlers of the action requests registered by the parent of the widget
    /// (see `WidgetWithAccessibility::before_action_request`).
    pub action_request: DeliveredEvent<ActionRequest>,
}

impl Accessibility {
    /// Sets whether the widget reports its accessibility nodes.
    /// See `WidgetWithAccessibility::with_accessibility_enabled`.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.is_enabled = enabled;
    }

    /// Whether the widget reports its accessibility nodes.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Sets the slot that the widget is a label of: the widget describes
    /// the widgets that are labelled by the slot. See `LabelSlot::label`.
    pub fn set_label_for(&mut self, slot: Option<LabelSlotId>) {
        self.label_for = slot;
    }

    /// The slot that the widget is a label of.
    pub fn label_for(&self) -> Option<LabelSlotId> {
        self.label_for
    }

    /// Sets the slot whose labels describe the widget.
    /// See `WidgetWithAccessibility::with_label`.
    pub fn set_labelled_by(&mut self, slot: Option<LabelSlotId>) {
        self.labelled_by = slot;
    }

    /// The slot whose labels describe the widget.
    pub fn labelled_by(&self) -> Option<LabelSlotId> {
        self.labelled_by
    }

    /// Replaces the content with the content of `new`.
    /// Returns `UpdateFlags::accessibility_modified` if the content was modified.
    /// Replacing the handlers of the action requests doesn't count as a modification.
    ///
    /// To be called from `Widget::update`, which must include the result in its own result.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        let Self {
            is_enabled,
            label_for,
            labelled_by,
            action_request,
        } = new;
        let _ = self.action_request.update(action_request);
        if self.is_enabled == *is_enabled
            && self.label_for == *label_for
            && self.labelled_by == *labelled_by
        {
            return UpdateFlags::empty();
        }
        self.is_enabled = *is_enabled;
        self.label_for = *label_for;
        self.labelled_by = *labelled_by;
        UpdateFlags::accessibility_modified
    }
}

impl Default for Accessibility {
    /// The widget reports its accessibility nodes.
    fn default() -> Self {
        Self {
            is_enabled: true,
            label_for: None,
            labelled_by: None,
            action_request: DeliveredEvent::new(),
        }
    }
}

/// Shows only what is not the default, e.g. `Accessibility(disabled, labelled_by=7)`.
/// The handlers registered for the action requests are shown as `before_action_request`
/// and `after_action_request`.
impl Debug for Accessibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if !self.is_enabled {
            parts.push("disabled".to_string());
        }
        if let Some(slot) = self.label_for {
            parts.push(format!("label_for={}", slot.0));
        }
        if let Some(slot) = self.labelled_by {
            parts.push(format!("labelled_by={}", slot.0));
        }
        let (before_count, after_count) = self.action_request.handler_counts();
        if before_count > 0 {
            parts.push("before_action_request".to_string());
        }
        if after_count > 0 {
            parts.push("after_action_request".to_string());
        }
        f.write_str("Accessibility")?;
        if !parts.is_empty() {
            write!(f, "({})", parts.join(", "))?;
        }
        Ok(())
    }
}

/// Data of the request for the accessibility nodes of a widget
/// (see `WidgetWithAccessibility::accessibility_nodes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessibilityQuery {
    /// Size of the widget, as calculated by the layout.
    pub size: Size,
}

/// Identifies an additional accessibility node of a widget among the nodes of that widget
/// (see `AccessibilityNodes::with_child`). The widget chooses the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeKey(pub u32);

/// A position in the text of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPosition {
    /// The text run (a node with `accesskit::Role::TextRun`) that contains the position.
    pub node: NodeKey,
    /// Index of a character of the text run, as its `character_lengths` define them.
    /// It can be the number of the characters: the position after the last one.
    pub character_index: usize,
}

/// The selected part of the text of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelection {
    /// Where the selection starts: the end of it that doesn't move
    /// when the selection is extended.
    pub anchor: TextPosition,
    /// The other end of the selection: where the cursor is. It's the same as `anchor`
    /// if nothing is selected.
    pub focus: TextPosition,
}

/// Accessibility nodes of a widget: what an assistive technology knows about it.
///
/// A widget has one *primary* node. It converts into this type:
/// `Ok(Some(node.into()))`. A widget can also have additional nodes, which are
/// children of the primary node, e.g. the text runs of a text.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityNodes {
    primary: accesskit::Node,
    children: Vec<(NodeKey, accesskit::Node)>,
    text_selection: Option<TextSelection>,
}

impl AccessibilityNodes {
    /// Creates the nodes of a widget that has only the primary node.
    pub fn new(primary: accesskit::Node) -> Self {
        Self {
            primary,
            children: Vec::new(),
            text_selection: None,
        }
    }

    /// Adds a node that is a child of the primary node. The additional nodes
    /// precede the nodes of the widgets inside this widget, in the order
    /// in which they are added.
    ///
    /// The bounds of the node, if it has them, must be in the coordinates of the widget.
    ///
    /// Returns an error if the widget already has an additional node with this key.
    pub fn with_child(mut self, key: NodeKey, node: accesskit::Node) -> anyhow::Result<Self> {
        if self.children.iter().any(|(existing, _)| *existing == key) {
            anyhow::bail!("duplicate key of an additional accessibility node: {key:?}");
        }
        self.children.push((key, node));
        Ok(self)
    }

    /// Sets the selected part of the text of the widget, which is reported
    /// as the text selection of the primary node.
    pub fn with_text_selection(mut self, selection: TextSelection) -> Self {
        self.text_selection = Some(selection);
        self
    }

    pub fn primary(&self) -> &accesskit::Node {
        &self.primary
    }

    /// The additional nodes, in the order in which they were added.
    pub fn children(&self) -> &[(NodeKey, accesskit::Node)] {
        &self.children
    }

    pub fn text_selection(&self) -> Option<TextSelection> {
        self.text_selection
    }
}

impl From<accesskit::Node> for AccessibilityNodes {
    fn from(primary: accesskit::Node) -> Self {
        Self::new(primary)
    }
}

/// Data of the `action_request` event: an assistive technology asks a widget
/// to do something (see `WidgetWithAccessibility::action_request`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActionRequest {
    pub action: accesskit::Action,
    /// The additional node of the widget that the action is requested for.
    /// `None` if it's the primary node.
    pub target: Option<NodeKey>,
    pub data: Option<ActionData>,
}

/// Data of an action requested by an assistive technology.
#[derive(Debug, Clone, PartialEq)]
pub enum ActionData {
    /// Data of `accesskit::Action::SetTextSelection`: the nodes are the additional nodes
    /// of the widget that receives the request.
    SetTextSelection(TextSelection),
    /// Data of any other action.
    Other(accesskit::ActionData),
}

/// Widget extension trait for widgets that are visible to assistive technologies.
///
/// The widget describes itself with accesskit nodes (see `accessibility_nodes`),
/// and handles the actions that an assistive technology requests (see `action_request`).
/// A widget that doesn't implement the trait is not visible to assistive technologies,
/// but the widgets inside it can be.
///
/// The widget stores the state required for this trait (`Accessibility`) in a field
/// and provides access to it with `AsRef` and `AsMut`.
/// `Widget::as_widget_with_accessibility` and `Widget::as_widget_with_accessibility_mut`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `Accessibility::update`. `#[derive(Widget)]` does all of this for a field of type
/// `Accessibility` marked with `#[provide_extension]`; the trait itself is always implemented by hand.
pub trait WidgetWithAccessibility: Widget + AsRef<Accessibility> + AsMut<Accessibility> {
    /// Returns the accessibility nodes of the widget. `Ok(None)` means
    /// that the widget is not visible to assistive technologies.
    ///
    /// The nodes may only depend on the data of the widget, on the data of the event
    /// (the size of the widget) and on its style (see `Event::style`).
    /// They are requested again when the widget is modified
    /// (like `build`) and when its size or its style changes. They are not requested
    /// at all while no assistive technology is in use, for a widget that is not shown,
    /// and for a widget that has turned them off (see `with_accessibility_enabled`).
    ///
    /// The widget cannot be changed by this. If something has to be kept between calls,
    /// the widget stores it in a field with interior mutability.
    ///
    /// The widget doesn't report its position, its style, the widgets inside it or
    /// its focus: the system sets the following properties of the primary node.
    ///
    /// - The children: the additional nodes of the widget, then the primary nodes
    ///   of the closest widgets inside it that have them.
    /// - The bounds: the position and the size of the widget in its window,
    ///   or of the widget that names this widget as its delegate
    ///   (see `accessibility_delegate`).
    /// - Whether it's disabled.
    /// - `accesskit::Action::Focus`, if the widget can receive the keyboard focus
    ///   or is a key event delegate of a widget that can
    ///   (see `WidgetWithKeyEvents::key_event_delegate`).
    /// - The text selection (see `AccessibilityNodes::with_text_selection`).
    /// - The nodes that label it (`accesskit::Node::set_labelled_by`), if labels
    ///   are linked to the widget (see `with_label`).
    ///
    /// If an error is returned, it is logged as a warning, and the widget
    /// has no nodes.
    fn accessibility_nodes(
        &self,
        event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>>;

    /// Called when an assistive technology requests an action for a node of the widget.
    ///
    /// Only the actions that the node declares (`accesskit::Node::add_action`)
    /// are expected. `accesskit::Action::Focus` is not passed to the widget:
    /// the system gives the keyboard focus to the widget
    /// (see `FocusReason::Accessibility`). A disabled widget doesn't receive requests.
    ///
    /// The widget must return an error if it doesn't support the action, or if
    /// the data of the request is not what the action requires, instead of ignoring
    /// the request. The error is logged as a warning.
    ///
    /// The handlers that the parent has registered with `before_action_request`
    /// and `after_action_request` are called before and after it (see `DeliveredEvent`).
    /// If a before handler consumes the request, this function is not called.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()>;

    /// Returns the path, relative to this widget, of the widget inside it that
    /// describes this widget to assistive technologies. `None` (the default) means
    /// that there is no such widget.
    ///
    /// The delegate reports the nodes and handles the actions as usual, but the bounds
    /// of its primary node are the position and the size of this widget instead
    /// of its own. This widget normally returns `Ok(None)` from `accessibility_nodes`.
    /// E.g. a text input is described by the node of the text inside it,
    /// which has the bounds of the whole input.
    ///
    /// If this widget is a delegate itself, the bounds are taken from the widget
    /// that names it. The delegate is not used if this widget has turned
    /// its nodes off (see `with_accessibility_enabled`). A path that is empty
    /// or that doesn't lead to a widget inside this widget is ignored
    /// with a warning.
    fn accessibility_delegate(&self) -> Option<KeyPath> {
        None
    }

    /// Sets whether the widget reports its accessibility nodes. It does by default.
    ///
    /// A widget that doesn't report them is not visible to assistive technologies,
    /// as if `accessibility_nodes` returned `Ok(None)`. The widgets inside it
    /// are not affected. It's meant for a widget that is already described
    /// by the widget that builds it, e.g. the text of a button.
    fn with_accessibility_enabled(mut self, enabled: bool) -> Self
    where
        Self: Sized,
    {
        self.as_mut().set_enabled(enabled);
        self
    }

    /// Links the widget to the labels of a slot (see `LabelSlot`): the labels
    /// in the same window that were created from the slot describe this widget.
    ///
    /// The node of this widget (or of its `accessibility_delegate`) reports the nodes
    /// of the labels as `labelled_by`, and a mouse press on a label gives
    /// the keyboard focus to this widget, if it can receive it.
    ///
    /// A node that reports its own label (`accesskit::Node::set_label`),
    /// e.g. the node of a button, keeps it as its name.
    fn with_label(mut self, slot: impl Into<LabelSlotId>) -> Self
    where
        Self: Sized,
    {
        self.as_mut().set_labelled_by(Some(slot.into()));
        self
    }

    /// Registers a handler that is called when an assistive technology requests an action
    /// for a node of this widget, before `action_request` of the widget. If the handler
    /// returns `true`, the request is consumed: `action_request` of the widget
    /// and the handlers registered with `after_action_request` are not called.
    fn before_action_request<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ActionRequest, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .action_request
            .add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when an assistive technology requests an action
    /// for a node of this widget, after `action_request` of the widget. It's not called
    /// if the request was consumed by a handler registered with `before_action_request`.
    fn after_action_request<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ActionRequest>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().action_request.add_after_handler(ctx, handler);
        self
    }
}
