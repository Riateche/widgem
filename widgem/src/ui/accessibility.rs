//! Accessibility trees of the windows: what assistive technologies are told
//! about the widgets through accesskit.
//!
//! See `WidgetWithAccessibility`.

use {
    crate::{
        accessibility::{
            AccessibilityNodes, AccessibilityQuery, ActionData, ActionRequest, NodeKey,
            TextPosition, TextSelection,
        },
        event::{Event, EventContext},
        system::System,
        tree::{Change, Tree, WidgetId},
        types::Size,
        ui::{
            dispatch::{UiView, ViewPosition},
            focus::Focus,
            keyboard::key_event_delegate,
            labels::LabelLinks,
            layout::Layout,
            style::StyleUpdate,
            style::Styles,
        },
        widget::UpdateFlags,
        widget_ref::WidgetRefId,
    },
    accesskit::{Action, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate},
    std::{
        collections::{HashMap, HashSet},
        ops::Range,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// The bit that the ids of the additional nodes of the widgets have and the ids
/// of the primary nodes (the ids of the widgets) don't.
const ADDITIONAL_NODE_BIT: u64 = 1 << 63;

/// The bit that the ids of the nodes of the radio groups have and the other ids don't
/// (see `Accessibility::set_radio_group`).
const GROUP_NODE_BIT: u64 = 1 << 62;

/// Returns the id of the primary accessibility node of a widget.
pub(super) fn primary_node_id(id: WidgetId) -> NodeId {
    NodeId(id.as_u64())
}

/// Accessibility trees of the windows that have assistive technologies
/// working with them.
///
/// Nothing is stored and nothing is asked from the widgets of the other windows.
#[derive(Debug, Default)]
pub(super) struct AccessibilityTrees {
    /// The windows whose accessibility trees are requested.
    windows: HashMap<WidgetId, WindowState>,
    /// Number of the ids given to the additional nodes of the widgets
    /// and to the nodes of the radio groups.
    additional_node_count: u64,
}

/// Accessibility tree of a `Window`.
#[derive(Debug)]
struct WindowState {
    /// What the widgets of the window have reported. A widget is here
    /// if it has been asked for its nodes and can still have them.
    entries: HashMap<WidgetId, Entry>,
    /// The widgets that the additional nodes belong to.
    additional_owners: HashMap<NodeId, (WidgetId, NodeKey)>,
    /// Ids of the nodes of the radio groups that have a node
    /// (see `Accessibility::set_radio_group`). A group keeps the id while it has a node.
    group_node_ids: HashMap<WidgetRefId, NodeId>,
    /// The widgets that must be asked for their nodes again.
    requery: HashSet<WidgetId>,
    /// Whether something that the nodes depend on could have changed
    /// since `sent` was made.
    is_changed: bool,
    /// The nodes as they were returned by `take_update` last.
    sent: HashMap<NodeId, Node>,
    /// The focused node that was returned by `take_update` last.
    sent_focus: Option<NodeId>,
    /// The mapping from a focus delegate to the focusable widget at the end of the delegate chain.
    /// A focusable widget always maps to itself.
    focus_owners: HashMap<WidgetId, WidgetId>,
    /// The mapping from an accessibility delegate to the widget whose bounds
    /// its primary node has (see `WidgetWithAccessibility::accessibility_delegate`).
    bounds_owners: HashMap<WidgetId, WidgetId>,
}

impl WindowState {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            additional_owners: HashMap::new(),
            group_node_ids: HashMap::new(),
            requery: HashSet::new(),
            is_changed: true,
            sent: HashMap::new(),
            sent_focus: None,
            focus_owners: HashMap::new(),
            bounds_owners: HashMap::new(),
        }
    }

    fn remove_entry(&mut self, id: WidgetId) {
        if let Some(entry) = self.entries.remove(&id) {
            for node_id in entry.additional_ids.values() {
                self.additional_owners.remove(node_id);
            }
        }
    }
}

/// What a widget has reported.
#[derive(Debug)]
struct Entry {
    /// The size of the widget that the nodes were requested for.
    size: Size,
    nodes: Option<AccessibilityNodes>,
    /// Ids of the additional nodes. A node keeps its id while the widget reports
    /// a node with the same key.
    additional_ids: HashMap<NodeKey, NodeId>,
}

/// What an action requested by an assistive technology is for.
pub(super) enum ResolvedAction {
    /// The keyboard focus is requested for this widget.
    Focus(WidgetId),
    /// The action is for the widget to handle.
    Widget(WidgetId, ActionRequest),
}

/// What `AccessibilityTrees::take_update` reads the state of the widgets from.
pub(super) struct UpdateContext<'a> {
    /// The widgets are only asked for their nodes: the tree is not changed.
    pub tree: &'a Tree,
    pub styles: &'a Styles,
    pub layout: &'a Layout,
    pub focus: &'a Focus,
    pub labels: LabelLinks<'a>,
    pub system: &'a mut System,
}

impl AccessibilityTrees {
    /// See `Ui::set_accessibility_active`.
    pub(super) fn set_active(&mut self, window: WidgetId, is_active: bool) {
        if is_active {
            // A tree that is requested again is sent as a whole.
            self.windows.insert(window, WindowState::new());
        } else {
            self.windows.remove(&window);
        }
    }

    /// See `Ui::is_accessibility_active`.
    #[cfg(test)]
    pub(super) fn is_active(&self, window: WidgetId) -> bool {
        self.windows.contains_key(&window)
    }

    /// Takes note of what has happened in the tree.
    pub(super) fn apply_changes(&mut self, tree: &Tree, changes: &[Change]) {
        if self.windows.is_empty() {
            return;
        }
        for change in changes {
            match change {
                Change::Added { window, .. } => {
                    // The widget is asked for its nodes when the tree is built.
                    if let Some(state) = window.and_then(|window| self.windows.get_mut(&window)) {
                        state.is_changed = true;
                    }
                }
                Change::Modified { id, flags } => {
                    let affects_nodes = flags.intersects(
                        UpdateFlags::data_modified | UpdateFlags::accessibility_modified,
                    );
                    if affects_nodes {
                        self.request_nodes(tree, *id);
                    }
                }
                Change::Removed { id, window, .. } => {
                    if *window == Some(*id) {
                        self.windows.remove(id);
                    } else if let Some(state) =
                        window.and_then(|window| self.windows.get_mut(&window))
                    {
                        state.remove_entry(*id);
                        state.requery.remove(id);
                        state.is_changed = true;
                    }
                }
                Change::Moved { window, .. } => {
                    // The nodes of the widgets go in the order of the widgets.
                    if let Some(state) = window.and_then(|window| self.windows.get_mut(&window)) {
                        state.is_changed = true;
                    }
                }
            }
        }
    }

    /// Reacts to the results of a calculation of the styles (see `Styles::update`):
    /// the content of a widget can depend on its style, and the style tells
    /// whether the widget is shown and enabled.
    pub(super) fn styles_updated(&mut self, tree: &Tree, checked: &[StyleUpdate]) {
        if self.windows.is_empty() {
            return;
        }
        for checked in checked {
            self.request_nodes(tree, checked.id);
        }
    }

    /// Reacts to a change of the size or the position of any widget.
    pub(super) fn geometry_changed(&mut self) {
        for state in self.windows.values_mut() {
            state.is_changed = true;
        }
    }

    /// Makes the widget be asked for its nodes again.
    fn request_nodes(&mut self, tree: &Tree, id: WidgetId) {
        let window = tree.get(id).and_then(|node| node.window());
        if let Some(state) = window.and_then(|window| self.windows.get_mut(&window)) {
            state.requery.insert(id);
            state.is_changed = true;
        }
    }

    /// See `Ui::accessibility_update`.
    pub(super) fn take_update(
        &mut self,
        cx: &mut UpdateContext<'_>,
        window: WidgetId,
    ) -> Option<TreeUpdate> {
        let state = self.windows.get_mut(&window)?;
        let root = primary_node_id(window);
        let is_first = state.sent.is_empty();
        let mut nodes = Vec::new();
        if state.is_changed {
            state.is_changed = false;
            let (order, built) = build_nodes(state, &mut self.additional_node_count, cx, window);
            for id in order {
                let node = built.get(&id);
                if let Some(node) = node.filter(|node| state.sent.get(&id) != Some(*node)) {
                    nodes.push((id, node.clone()));
                }
            }
            state.sent = built;
        }
        // The focus is on the last of the widgets that have it that has a node:
        // the innermost key event delegate, e.g. the current tab of a tab bar.
        let focus = cx
            .focus
            .focused_delegates(window)
            .iter()
            .rev()
            .map(|id| primary_node_id(*id))
            .find(|id| state.sent.contains_key(id))
            .unwrap_or(root);
        if nodes.is_empty() && state.sent_focus == Some(focus) && !is_first {
            return None;
        }
        state.sent_focus = Some(focus);
        Some(TreeUpdate {
            nodes,
            tree: is_first.then(|| TreeInfo::new(root)),
            tree_id: TreeId::ROOT,
            focus,
        })
    }

    /// Finds out what an action requested by an assistive technology for a node
    /// of a window is for. Returns `None` and logs a warning if the request
    /// cannot be fulfilled.
    pub(super) fn resolve_action(
        &self,
        window: WidgetId,
        request: accesskit::ActionRequest,
    ) -> Option<ResolvedAction> {
        let Some(state) = self.windows.get(&window) else {
            warn!(%window, "accessibility action for a window without an accessibility tree");
            return None;
        };
        let node = request.target_node;
        let (id, target) = match state.additional_owners.get(&node) {
            Some((id, key)) => (*id, Some(*key)),
            None => (WidgetId::from_u64(node.0), None),
        };
        let has_nodes = state
            .entries
            .get(&id)
            .is_some_and(|entry| entry.nodes.is_some());
        if !has_nodes {
            warn!(?request, "accessibility action for an unknown node");
            return None;
        }
        if request.action == Action::Focus {
            let Some(owner) = state.focus_owners.get(&id) else {
                warn!(%id, "focus is requested for a widget that cannot receive it");
                return None;
            };
            return Some(ResolvedAction::Focus(*owner));
        }
        // The nodes in the data must be nodes of the same widget.
        let key_of = |node: NodeId| match state.additional_owners.get(&node) {
            Some((owner, key)) => {
                if *owner == id {
                    Some(*key)
                } else {
                    None
                }
            }
            None => None,
        };
        let data = match request.data {
            Some(accesskit::ActionData::SetTextSelection(selection)) => {
                let anchor = key_of(selection.anchor.node);
                let focus = key_of(selection.focus.node);
                let (Some(anchor), Some(focus)) = (anchor, focus) else {
                    warn!(%id, "text selection is requested with nodes of another widget");
                    return None;
                };
                Some(ActionData::SetTextSelection(TextSelection {
                    anchor: TextPosition {
                        node: anchor,
                        character_index: selection.anchor.character_index,
                    },
                    focus: TextPosition {
                        node: focus,
                        character_index: selection.focus.character_index,
                    },
                }))
            }
            Some(data) => Some(ActionData::Other(data)),
            None => None,
        };
        let request = ActionRequest {
            action: request.action,
            target,
            data,
        };
        Some(ResolvedAction::Widget(id, request))
    }
}

/// Brings what the widget has reported up to date: asks the widget for its nodes
/// if it has not been asked yet, if it was requested (see `WindowState::requery`),
/// or if its size has changed.
///
/// A widget has no nodes if it doesn't implement `WidgetWithAccessibility`,
/// has turned the nodes off, or is not shown.
fn refresh_entry(
    state: &mut WindowState,
    additional_node_count: &mut u64,
    cx: &mut UpdateContext<'_>,
    id: WidgetId,
) {
    let is_requested = state.requery.remove(&id);
    let has_nodes = cx.tree.get(id).is_some_and(|node| {
        let widget = node.widget().as_widget_with_accessibility();
        widget.is_some_and(|widget| widget.as_ref().is_enabled())
    });
    let is_shown = cx.styles.inherited(id).is_ok_and(|style| !style.is_hidden);
    let size = cx.layout.geometry(id).map(|geometry| geometry.size);
    let (true, true, Some(size)) = (has_nodes, is_shown, size) else {
        state.remove_entry(id);
        return;
    };
    let is_up_to_date = state
        .entries
        .get(&id)
        .is_some_and(|entry| entry.size == size);
    if is_up_to_date && !is_requested {
        return;
    }
    let node = cx.tree.get(id);
    let Some((node, widget)) =
        node.and_then(|node| Some((node, node.widget().as_widget_with_accessibility()?)))
    else {
        state.remove_entry(id);
        return;
    };
    let view = UiView {
        id,
        children: node.children(),
        styles: cx.styles,
        layout: cx.layout,
        position: ViewPosition::new(cx.tree, cx.layout, id),
    };
    let context = EventContext {
        system: cx.system,
        view: Some(&view),
    };
    let event = Event::with_context(AccessibilityQuery { size }, context, id);
    let nodes = match widget.accessibility_nodes(event) {
        Ok(nodes) => nodes,
        Err(error) => {
            warn!(%id, "failed to get accessibility nodes: {error:#}");
            None
        }
    };
    // The nodes that are still reported keep their ids.
    let old_entry = state.entries.remove(&id);
    let mut old_additional_ids = old_entry.map_or_else(HashMap::new, |entry| entry.additional_ids);
    let mut new_additional_ids = HashMap::new();
    for (key, _) in nodes.iter().flat_map(|nodes| nodes.children()) {
        if new_additional_ids.contains_key(key) {
            warn!(%id, ?key, "duplicate key of an accessibility node");
            continue;
        }
        let node_id = old_additional_ids.remove(key).unwrap_or_else(|| {
            *additional_node_count += 1;
            let node_id = NodeId(ADDITIONAL_NODE_BIT | *additional_node_count);
            state.additional_owners.insert(node_id, (id, *key));
            node_id
        });
        new_additional_ids.insert(*key, node_id);
    }
    // Remaining `old_additional_ids` entries don't exist in the new output.
    for node_id in old_additional_ids.values() {
        state.additional_owners.remove(node_id);
    }
    let entry = Entry {
        size,
        nodes,
        additional_ids: new_additional_ids,
    };
    state.entries.insert(id, entry);
}

/// Returns the widget inside the widget that describes it to assistive technologies
/// (see `WidgetWithAccessibility::accessibility_delegate`).
///
/// Returns `None` if the widget has turned its nodes off. Returns `None` and logs
/// a warning if the widget names a delegate, but the path is empty
/// or there is no widget at that path relative to the widget.
fn accessibility_delegate(tree: &Tree, id: WidgetId) -> Option<WidgetId> {
    let node = tree.get(id)?;
    let widget = node.widget().as_widget_with_accessibility()?;
    if !widget.as_ref().is_enabled() {
        return None;
    }
    let path = widget.accessibility_delegate()?;
    if path.is_root() {
        warn!(%id, "accessibility delegate of the widget is the widget itself");
        return None;
    }
    let mut delegate = id;
    for key in path.keys() {
        let child = tree.get(delegate).and_then(|node| node.child(key));
        let Some(child) = child else {
            warn!(%id, "accessibility delegate `{path}` is not a descendant of the widget");
            return None;
        };
        delegate = child;
    }
    Some(delegate)
}

/// Returns the widget whose primary node describes the widget `id`: the last
/// of its accessibility delegates (see `accessibility_delegate`),
/// or the widget itself if it has none.
fn describing_widget(tree: &Tree, id: WidgetId) -> WidgetId {
    let mut describing = id;
    while let Some(delegate) = accessibility_delegate(tree, describing) {
        describing = delegate;
    }
    describing
}

/// Returns the closest node that all `members` are inside of, or `None` if there is none.
fn common_ancestor(parents: &HashMap<NodeId, NodeId>, members: &[NodeId]) -> Option<NodeId> {
    let ancestors = |id: &NodeId| {
        let mut ancestors = Vec::new();
        let mut next = parents.get(id);
        while let Some(parent) = next {
            ancestors.push(*parent);
            next = parents.get(parent);
        }
        ancestors
    };
    let (first, others) = members.split_first()?;
    let others: Vec<Vec<NodeId>> = others.iter().map(ancestors).collect();
    ancestors(first)
        .into_iter()
        .find(|ancestor| others.iter().all(|other| other.contains(ancestor)))
}

/// Returns the smallest range of the children of the node `container` that has
/// all `members` inside, or `None` if a member is not inside `container`.
fn group_range(
    parents: &HashMap<NodeId, NodeId>,
    children: &HashMap<NodeId, Vec<NodeId>>,
    container: NodeId,
    members: &[NodeId],
) -> Option<Range<usize>> {
    let content = children.get(&container)?;
    let mut range: Option<Range<usize>> = None;
    for member in members {
        // The child of the container that the member is inside of.
        let mut child = *member;
        loop {
            let parent = *parents.get(&child)?;
            if parent == container {
                break;
            }
            child = parent;
        }
        let index = content.iter().position(|id| *id == child)?;
        range = Some(match range {
            Some(range) => range.start.min(index)..range.end.max(index + 1),
            None => index..index + 1,
        });
    }
    range
}

/// Returns whether one of the nodes `roots` or a node inside one of them
/// has `Role::RadioButton` and is not one of `members`.
fn has_other_radio_button(
    nodes: &HashMap<NodeId, Node>,
    children: &HashMap<NodeId, Vec<NodeId>>,
    roots: &[NodeId],
    members: &[NodeId],
) -> bool {
    let mut stack = roots.to_vec();
    while let Some(id) = stack.pop() {
        let is_radio_button = nodes
            .get(&id)
            .is_some_and(|node| node.role() == Role::RadioButton);
        if is_radio_button && !members.contains(&id) {
            return true;
        }
        stack.extend(children.get(&id).into_iter().flatten());
    }
    false
}

/// Builds the nodes of a window as an assistive technology should see them:
/// the nodes that the widgets report with everything that the system adds to them.
/// See `WidgetWithAccessibility::accessibility_nodes`.
///
/// The root is the node of the `Window`. If the window reports no node,
/// the root is an empty node with the role of a window. The widgets
/// of a nested `Window` inside the window are not included: they are in its own tree.
///
/// The nodes of the radio groups are added (see `Accessibility::set_radio_group`).
///
/// Returns the nodes and their ids in the order of the tree:
/// a node precedes its children.
fn build_nodes(
    state: &mut WindowState,
    additional_node_count: &mut u64,
    cx: &mut UpdateContext<'_>,
    window: WidgetId,
) -> (Vec<NodeId>, HashMap<NodeId, Node>) {
    let mut order = Vec::new();
    let mut nodes = HashMap::new();
    let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    // The node that each node is a child of.
    let mut parents: HashMap<NodeId, NodeId> = HashMap::new();
    // The nodes that describe labelled widgets with the nodes that describe their labels.
    let mut labelled_by: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    // The radio groups with the primary nodes of their widgets, in the order of the tree.
    let mut radio_groups: Vec<(WidgetRefId, Vec<NodeId>)> = Vec::new();
    state.focus_owners.clear();
    state.bounds_owners.clear();
    // Contains widgets with the closest nodes above them. The tree is walked
    // in depth-first order, so the children of a node are found in their order.
    let mut stack = vec![(window, None)];
    while let Some((id, mut parent)) = stack.pop() {
        if cx.focus.can_receive_focus(id) {
            let mut next = Some(id);
            while let Some(delegate) = next {
                state.focus_owners.entry(delegate).or_insert(id);
                next = key_event_delegate(cx.tree, delegate);
            }
        }
        // A widget precedes the widgets inside it, so the owner of this widget
        // is already known.
        let bounds_owner = state.bounds_owners.get(&id).copied().unwrap_or(id);
        if let Some(delegate) = accessibility_delegate(cx.tree, id) {
            state.bounds_owners.insert(delegate, bounds_owner);
        }
        let mut labels = cx.labels.labels_of(id).peekable();
        if labels.peek().is_some() {
            let labelled = primary_node_id(describing_widget(cx.tree, id));
            let labels = labels.map(|label| primary_node_id(describing_widget(cx.tree, label)));
            labelled_by.entry(labelled).or_default().extend(labels);
        }
        refresh_entry(state, additional_node_count, cx, id);
        let entry = state.entries.get(&id);
        let mut reported = entry.and_then(|entry| entry.nodes.clone());
        if id == window && reported.is_none() {
            reported = Some(Node::new(Role::Window).into());
        }
        if let Some(reported) = reported {
            let node_id = primary_node_id(id);
            if let Some(parent) = parent {
                children.entry(parent).or_default().push(node_id);
                parents.insert(node_id, parent);
            }
            parent = Some(node_id);
            order.push(node_id);
            let widget = cx.tree.get(id);
            let widget = widget.and_then(|node| node.widget().as_widget_with_accessibility());
            if let Some(group) = widget.and_then(|widget| widget.as_ref().radio_group()) {
                match radio_groups.iter_mut().find(|(other, _)| *other == group) {
                    Some((_, members)) => members.push(node_id),
                    None => radio_groups.push((group, vec![node_id])),
                }
            }
            let rect = cx.layout.rect_in_window(cx.tree, id);
            let mut primary = reported.primary().clone();
            // The node of a window has no bounds: the OS knows where the window is,
            // and its frame and its title bar belong to it too.
            if id != window {
                if let Some(rect) = cx.layout.rect_in_window(cx.tree, bounds_owner) {
                    primary.set_bounds(rect.into());
                }
            }
            // A widget that is entirely cut off (e.g. it's scrolled out of view)
            // is not shown to the user.
            let geometry = cx.layout.geometry(bounds_owner);
            let is_cut_off = geometry
                .is_some_and(|geometry| !geometry.rect().is_empty() && geometry.clip.is_empty());
            if id != window && is_cut_off {
                primary.set_hidden();
            }
            if !cx.styles.is_enabled(id).unwrap_or(true) {
                primary.set_disabled();
            }
            if state.focus_owners.contains_key(&id) {
                primary.add_action(Action::Focus);
            }
            let additional_ids = entry.map(|entry| &entry.additional_ids);
            let additional_id =
                |key: NodeKey| additional_ids.and_then(|ids| ids.get(&key).copied());
            if let Some(selection) = reported.text_selection() {
                let anchor = additional_id(selection.anchor.node);
                let focus = additional_id(selection.focus.node);
                if let (Some(anchor), Some(focus)) = (anchor, focus) {
                    primary.set_text_selection(accesskit::TextSelection {
                        anchor: accesskit::TextPosition {
                            node: anchor,
                            character_index: selection.anchor.character_index,
                        },
                        focus: accesskit::TextPosition {
                            node: focus,
                            character_index: selection.focus.character_index,
                        },
                    });
                } else {
                    warn!(%id, "text selection refers to a node that the widget doesn't have");
                }
            }
            nodes.insert(node_id, primary);
            let origin: Option<accesskit::Rect> = rect.map(Into::into);
            for (key, node) in reported.children() {
                let Some(additional_id) = additional_id(*key) else {
                    continue;
                };
                if nodes.contains_key(&additional_id) {
                    // A duplicate key.
                    continue;
                }
                let mut node = node.clone();
                // The widget reports the bounds in its own coordinates.
                if let (Some(bounds), Some(origin)) = (node.bounds(), origin) {
                    node.set_bounds(accesskit::Rect {
                        x0: bounds.x0 + origin.x0,
                        y0: bounds.y0 + origin.y0,
                        x1: bounds.x1 + origin.x0,
                        y1: bounds.y1 + origin.y0,
                    });
                }
                children.entry(node_id).or_default().push(additional_id);
                parents.insert(additional_id, node_id);
                order.push(additional_id);
                nodes.insert(additional_id, node);
            }
        }
        let Some(node) = cx.tree.get(id) else {
            continue;
        };
        for child in node.children().values().rev() {
            // A window is the root of its own tree.
            if !cx.tree.is_window(*child) {
                stack.push((*child, parent));
            }
        }
    }
    for (id, labels) in labelled_by {
        // A label in another window, a hidden label and a label that has turned
        // its nodes off have no node here.
        let labels: Vec<NodeId> = labels
            .into_iter()
            .filter(|label| *label != id && nodes.contains_key(label))
            .collect();
        if labels.is_empty() {
            continue;
        }
        if let Some(node) = nodes.get_mut(&id) {
            node.set_labelled_by(labels);
        }
    }
    let mut groups_with_nodes = HashSet::new();
    for (group, members) in &radio_groups {
        for (index, member) in members.iter().enumerate() {
            if let Some(node) = nodes.get_mut(member) {
                node.set_radio_group(members.clone());
                node.set_position_in_set(index + 1);
                node.set_size_of_set(members.len());
            }
        }
        // The node of the group is put around the children of the closest common
        // ancestor that have the members inside, with everything between them.
        let Some(container) = common_ancestor(&parents, members) else {
            continue;
        };
        let Some(range) = group_range(&parents, &children, container, members) else {
            continue;
        };
        let wrapped = children
            .get(&container)
            .map(|content| content[range.clone()].to_vec())
            .unwrap_or_default();
        if has_other_radio_button(&nodes, &children, &wrapped, members) {
            continue;
        }
        let group_node = *state.group_node_ids.entry(*group).or_insert_with(|| {
            *additional_node_count += 1;
            NodeId(GROUP_NODE_BIT | *additional_node_count)
        });
        groups_with_nodes.insert(*group);
        if let Some(content) = children.get_mut(&container) {
            content.splice(range, [group_node]);
        }
        let content = wrapped;
        for child in &content {
            parents.insert(*child, group_node);
        }
        parents.insert(group_node, container);
        children.insert(group_node, content);
        nodes.insert(group_node, Node::new(Role::RadioGroup));
        // A node precedes its children.
        let position = order.iter().position(|id| *id == container);
        order.insert(position.map_or(0, |position| position + 1), group_node);
    }
    state
        .group_node_ids
        .retain(|group, _| groups_with_nodes.contains(group));
    for (id, node) in &mut nodes {
        match children.remove(id) {
            Some(children) => node.set_children(children),
            None => node.clear_children(),
        }
    }
    (order, nodes)
}
