//! What the widgets report to assistive technologies (e.g. screen readers)
//! through accesskit.
//!
//! See `WidgetWithAccessibility`.

use {
    crate::{
        build_context::BuildContext,
        event::{DeliveredEvent, Event, Handler},
        key::KeyPath,
        types::Size,
        widget::{UpdateFlags, Widget},
        widget_ref::{DynWidgetRef, WidgetRefId},
    },
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// Accessibility options of a widget: the state required for
/// the `WidgetWithAccessibility` extension trait.
///
/// Widgets that are visible to assistive technologies store this in a field
/// and implement `WidgetWithAccessibility`.
///
/// It also stores the references to the labels of the widget
/// (see `WidgetWithAccessibility::with_labelled_by`) and the radio group
/// of the widget (see `set_radio_group`).
#[derive(Debug, Clone)]
pub struct Accessibility {
    is_enabled: bool,
    /// The references to the widgets that describe this widget.
    labelled_by: Vec<WidgetRefId>,
    /// The reference that identifies the radio group of this widget.
    radio_group: Option<WidgetRefId>,
    /// Handlers of the action requests registered by the parent of the widget
    /// (see `WidgetWithAccessibility::before_action_request`).
    #[debug(skip)]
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

    /// Adds a reference to a widget that describes this widget.
    /// See `WidgetWithAccessibility::with_labelled_by`.
    pub fn add_labelled_by(&mut self, label: DynWidgetRef) {
        let id = label.id();
        if !self.labelled_by.contains(&id) {
            self.labelled_by.push(id);
        }
    }

    /// The references to the widgets that describe this widget.
    pub(crate) fn labelled_by(&self) -> &[WidgetRefId] {
        &self.labelled_by
    }

    /// Makes the widget a part of a radio group: the widgets that have the same reference
    /// are the radio buttons of one group. The reference only identifies the group:
    /// it doesn't matter what it's attached to, if anything. `RadioButton` uses it.
    ///
    /// The system tells assistive technologies which radio buttons are in the group
    /// of each of them, and its number among them:
    /// `radio_group`, `position_in_set` and `size_of_set` of the primary nodes
    /// of the widgets are set. The widgets are ordered as they are in the tree;
    /// a widget without a node is left out.
    ///
    /// The system also adds a node with `accesskit::Role::RadioGroup` for the group.
    /// It is inserted into the closest node that contains all radio buttons of the group,
    /// around the nodes directly inside that node that are or contain these radio buttons,
    /// and the nodes between them. The other nodes stay next to it.
    /// It's not added if one of the nodes that it would be around is or contains
    /// a node with `accesskit::Role::RadioButton` that is not in the group.
    pub fn set_radio_group(&mut self, group: DynWidgetRef) {
        self.radio_group = Some(group.id());
    }

    /// The reference that identifies the radio group of the widget, if it's in one.
    pub(crate) fn radio_group(&self) -> Option<WidgetRefId> {
        self.radio_group
    }

    /// Replaces the content with the content of `new`.
    /// Returns `UpdateFlags::accessibility_modified` if the content was modified.
    /// Replacing the handlers of the action requests doesn't count as a modification.
    ///
    /// To be called from `Widget::update`, which must include the result in its own result.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        let Self {
            is_enabled,
            labelled_by,
            radio_group,
            action_request,
        } = new;
        let _ = self.action_request.update(action_request);
        if self.is_enabled == *is_enabled
            && self.labelled_by == *labelled_by
            && self.radio_group == *radio_group
        {
            return UpdateFlags::empty();
        }
        self.is_enabled = *is_enabled;
        self.labelled_by.clone_from(labelled_by);
        self.radio_group = *radio_group;
        UpdateFlags::accessibility_modified
    }
}

impl Default for Accessibility {
    /// The widget reports its accessibility nodes.
    fn default() -> Self {
        Self {
            is_enabled: true,
            labelled_by: Vec::new(),
            radio_group: None,
            action_request: DeliveredEvent::new(),
        }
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
    ///   are linked to the widget (see `with_labelled_by`).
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

    /// Links the widget to its label: the widget in the same window that the reference
    /// is attached to (see `Widget::with_ref`) describes this widget.
    ///
    /// ```ignore
    /// let username_label_ref = ctx.new_ref();
    /// BuildOutput::new()
    ///     .with_child("username_label", Label::new("Username").with_ref(username_label_ref).arc())?
    ///     .with_child("username", TextInput::new().with_labelled_by(username_label_ref).arc())
    /// ```
    ///
    /// The node of this widget (or of its `accessibility_delegate`) reports the node
    /// of the label (or of its `accessibility_delegate`) as `labelled_by`,
    /// and a mouse press on the label gives the keyboard focus to this widget,
    /// if it can receive it. If multiple widgets are labelled by the same widget,
    /// the press gives the focus to the first of them that can receive it.
    ///
    /// It can be used multiple times to link the widget to multiple labels:
    /// all of them describe it. Any widget can be a label, and the label
    /// doesn't name the widgets that it describes: that follows from this link.
    ///
    /// A node that reports its own label (`accesskit::Node::set_label`),
    /// e.g. the node of a button, keeps it as its name.
    fn with_labelled_by(mut self, label: impl Into<DynWidgetRef>) -> Self
    where
        Self: Sized,
    {
        self.as_mut().add_labelled_by(label.into());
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
