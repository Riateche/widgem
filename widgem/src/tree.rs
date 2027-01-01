//! Persistent tree of widgets.

#[cfg(test)]
mod tests;

mod change;
mod expand;
mod node_children;

use {
    self::{
        expand::GeometryQuery,
        node_children::{ChildEntry, assign_positions},
    },
    crate::{
        children::Children,
        event::{Event, EventQueueSender, GeometrySource},
        key::{Key, KeyPath},
        system::System,
        types::Rect,
        widget::{TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox},
        widgets::Window,
    },
    anyhow::{Context, bail},
    std::{
        collections::{BTreeMap, BTreeSet, HashMap, hash_map},
        fmt::{self, Display},
        mem,
    },
    tracing::warn,
};
pub(crate) use {
    change::Change,
    node_children::{NodeChildren, OrderPath},
};

#[cfg(test)]
use {
    crate::build_output::BuildOutput,
    std::{any::type_name, fmt::Write},
};

/// Identifies a persistent widget in a `Tree`.
///
/// The id stays the same for as long as the widget persists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId(u64);

impl WidgetId {
    /// The number that identifies the widget outside of the tree,
    /// e.g. in the id of its accessibility node.
    pub(crate) fn as_u64(self) -> u64 {
        self.0
    }

    /// The opposite of `as_u64`. The result may not be an id of an existing widget.
    pub(crate) fn from_u64(value: u64) -> Self {
        Self(value)
    }

    #[cfg(test)]
    pub(crate) fn for_tests(value: u64) -> Self {
        Self(value)
    }
}

impl Display for WidgetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A persistent widget and its position in a `Tree`.
#[derive(Debug)]
pub(crate) struct Node {
    id: WidgetId,
    /// Current persistent state of this widget.
    widget: WidgetBox,
    /// The parent and the key of this widget among its children. `None` for the root widget.
    parent: Option<(WidgetId, Key)>,
    /// Number of steps from the root widget.
    depth: usize,
    /// Whether the output of `build` of the widget has been stored in `children`
    /// at least once.
    is_built: bool,
    /// Children of the widget in their order: the widgets returned by its `build`.
    children: NodeChildren,
    /// The closest `Window` among the widget and its ancestors.
    /// It never changes: a widget cannot be moved to another parent.
    window: Option<WidgetId>,
    /// What the last `build` of the widget has read from its geometry
    /// (see `BuildContext::geometry`), with the answers it has got.
    geometry_queries: Vec<(GeometryQuery, Option<Rect>)>,
}

impl Node {
    pub(crate) fn id(&self) -> WidgetId {
        self.id
    }

    /// Current persistent state of the widget.
    pub(crate) fn widget(&self) -> &WidgetBox {
        &self.widget
    }

    pub(crate) fn parent(&self) -> Option<WidgetId> {
        self.parent.as_ref().map(|(parent, _)| *parent)
    }

    /// Number of steps from the root widget to this widget.
    pub(crate) fn depth(&self) -> usize {
        self.depth
    }

    /// Children of this widget in their order (see `NodeChildren`): the widgets
    /// returned by its `build`.
    pub(crate) fn children(&self) -> &NodeChildren {
        &self.children
    }

    /// The child of this widget with the specified key.
    pub(crate) fn child(&self, key: &Key) -> Option<WidgetId> {
        self.children.get(key).copied()
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget.
    pub(crate) fn key(&self) -> Option<&Key> {
        self.parent.as_ref().map(|(_, key)| key)
    }

    /// The window that contains this widget: the closest `Window` among
    /// the widget and its ancestors.
    pub(crate) fn window(&self) -> Option<WidgetId> {
        self.window
    }

    /// Whether this widget is a `Window`.
    pub(crate) fn is_window(&self) -> bool {
        self.window == Some(self.id)
    }
}

/// Persistent tree of widgets.
///
/// Every widget has keyed children: the widgets returned by its `build` function.
/// They are ordered by sorting key (see `Widget::with_sorting_key`), and the widgets
/// with the same sorting key are in the order in which they were returned.
/// A returned widget without a key has an auto key (see `BuildOutput`).
///
/// The widgets are stored in a flat map, and no operation is recursive,
/// so the depth of the tree is not limited by the size of the call stack.
#[derive(Debug)]
pub(crate) struct Tree {
    nodes: HashMap<WidgetId, Node>,
    root: WidgetId,
    next_id: u64,
    /// Receives handler calls for events emitted by the widgets of this tree.
    event_sender: EventQueueSender,
    /// All `Window` widgets of the tree.
    windows: BTreeSet<WidgetId>,
    /// The widgets whose last `build` has read their geometry
    /// (see `Node::geometry_queries`).
    geometry_users: BTreeSet<WidgetId>,
    /// What has happened to the widgets since the last `take_changes`.
    changes: Vec<Change>,
    hooks: Hooks,
}

/// What happens to a persistent widget, as reported to the `Tree::on_lifecycle` hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LifecycleAction {
    /// The widget is added to the tree (see `Widget::added`).
    Added,
    /// The widget is removed from the tree (see `Widget::removed`).
    Removed,
}

type Hook = Box<dyn FnMut(WidgetId) + Send>;
type LifecycleHook = Box<dyn FnMut(WidgetId, LifecycleAction) + Send>;

/// Callbacks that report what the tree does.
/// See `Tree::on_build`, `Tree::on_event` and `Tree::on_lifecycle`.
#[derive(Default)]
struct Hooks {
    on_build: Option<Hook>,
    on_event: Option<Hook>,
    on_lifecycle: Option<LifecycleHook>,
}

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hooks")
            .field("on_build", &self.on_build.is_some())
            .field("on_event", &self.on_event.is_some())
            .field("on_lifecycle", &self.on_lifecycle.is_some())
            .finish()
    }
}

impl Tree {
    /// Creates a tree containing only the root widget.
    pub(crate) fn new(
        system: &mut System,
        root: WidgetBox,
        event_sender: EventQueueSender,
    ) -> Self {
        let root_id = WidgetId(0);
        // The root can already use the queue when it's added.
        system.set_event_sender(event_sender.clone());
        let mut tree = Self {
            nodes: HashMap::new(),
            root: root_id,
            next_id: 1,
            event_sender,
            windows: BTreeSet::new(),
            geometry_users: BTreeSet::new(),
            changes: Vec::new(),
            hooks: Hooks::default(),
        };
        tree.insert_node(system, root_id, root, None, 0);
        tree
    }

    pub(crate) fn root(&self) -> WidgetId {
        self.root
    }

    /// Sets a function that is called with the id of a widget before each call
    /// of its `build`. It replaces the previous one. Intended for tests and debugging.
    #[cfg(test)]
    pub(crate) fn on_build(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_build = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget before each call
    /// of an event handler on it: a handler of an emitted event or a before or after
    /// handler of a delivered event (see `DeliveredEvent`). It replaces the previous one.
    /// Intended for tests and debugging.
    #[cfg(test)]
    pub(crate) fn on_event(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_event = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget and the action
    /// before each call of its `Widget::added` or `Widget::removed`.
    /// It replaces the previous one. Intended for tests and debugging.
    ///
    /// The root widget is added when the tree is created, before a hook can be set,
    /// so its addition is not reported.
    #[cfg(test)]
    pub(crate) fn on_lifecycle(
        &mut self,
        hook: impl FnMut(WidgetId, LifecycleAction) + Send + 'static,
    ) {
        self.hooks.on_lifecycle = Some(Box::new(hook));
    }

    /// Calls `handler`, which calls an event handler, with the widget and its children
    /// (see `call_handler`). The `on_event` hook is called before that.
    ///
    /// Returns the widget: it must be brought up to date with `expand_many_with_geometry`.
    /// If there is no such widget, `handler` is not called and `None` is returned.
    pub(crate) fn call_event_handler(
        &mut self,
        id: WidgetId,
        handler: impl FnOnce(&mut dyn Widget, &NodeChildren),
    ) -> Option<WidgetId> {
        if !self.nodes.contains_key(&id) {
            return None;
        }
        self.call_event_hook(id);
        self.call_handler(id, |widget, children| {
            handler(widget, children);
            Some(id)
        })
    }

    /// Calls the `on_event` hook, if it's set. To be called before a call
    /// of an event handler on the widget that is not made with `call_event_handler`.
    pub(crate) fn call_event_hook(&mut self, id: WidgetId) {
        if let Some(hook) = &mut self.hooks.on_event {
            hook(id);
        }
    }

    /// Calls `handler` with the widget and its children (see `Node::children`)
    /// and returns its output.
    ///
    /// `handler` returns `None` if it has not called anything that could modify
    /// the widget: for example, if the widget turns out not to receive the event.
    /// Otherwise the widget is recorded as modified (see `Change::Modified`),
    /// and it must be brought up to date with `expand_many_with_geometry`.
    ///
    /// If there is no such widget, `handler` is not called and `None` is returned.
    pub(crate) fn call_handler<R>(
        &mut self,
        id: WidgetId,
        handler: impl FnOnce(&mut dyn Widget, &NodeChildren) -> Option<R>,
    ) -> Option<R> {
        let node = self.nodes.get_mut(&id)?;
        let output = handler(&mut *node.widget, &node.children)?;
        self.changes.push(Change::Modified {
            id,
            flags: UpdateFlags::all(),
        });
        Some(output)
    }

    /// Returns what has happened to the widgets since the previous call,
    /// in the order it happened.
    pub(crate) fn take_changes(&mut self) -> Vec<Change> {
        mem::take(&mut self.changes)
    }

    /// Number of widgets in the tree.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Always `false`: the root widget always exists.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(crate) fn contains(&self, id: WidgetId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// Returns the widget with the specified id together with its position in the tree.
    ///
    /// Prefer this to multiple calls of the accessors below for the same widget.
    pub(crate) fn node(&self, id: WidgetId) -> anyhow::Result<&Node> {
        self.get(id)
            .with_context(|| format!("widget {id} not found"))
    }

    /// Like `node`, but returns `None` if there is no such widget.
    pub(crate) fn get(&self, id: WidgetId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Whether the widget exists and is a `Window`.
    pub(crate) fn is_window(&self, id: WidgetId) -> bool {
        self.windows.contains(&id)
    }

    pub(crate) fn widget(&self, id: WidgetId) -> anyhow::Result<&WidgetBox> {
        Ok(&self.node(id)?.widget)
    }

    /// Gives mutable access to a widget. The widget is recorded as modified
    /// (see `Change::Modified`), and it must be brought up to date with `expand_many_with_geometry`.
    pub(crate) fn widget_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut WidgetBox> {
        let node = self
            .nodes
            .get_mut(&id)
            .with_context(|| format!("widget {id} not found"))?;
        self.changes.push(Change::Modified {
            id,
            flags: UpdateFlags::all(),
        });
        Ok(&mut node.widget)
    }

    /// Returns all `Window` widgets of the tree, ordered by id.
    pub(crate) fn windows(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.windows.iter().copied()
    }

    /// Returns the widgets that have to be built again because of the layout:
    /// their last `build` has read their geometry (see `BuildContext::geometry`),
    /// and it would get something else from `geometry` now. They must be brought
    /// up to date with `expand_many_with_geometry`.
    pub(crate) fn stale_geometry_users(&self, geometry: &dyn GeometrySource) -> Vec<WidgetId> {
        let is_stale = |id: &WidgetId| {
            let Some(node) = self.nodes.get(id) else {
                return false;
            };
            node.geometry_queries
                .iter()
                .any(|(query, answer)| query.answer(*id, &node.children, geometry) != *answer)
        };
        self.geometry_users
            .iter()
            .copied()
            .filter(is_stale)
            .collect()
    }

    /// Returns the window that contains the widget: the closest `Window` among
    /// the widget and its ancestors. A widget without such a window is not shown.
    #[cfg(test)]
    pub(crate) fn window_of(&self, id: WidgetId) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.window)
    }

    #[cfg(test)]
    pub(crate) fn parent(&self, id: WidgetId) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.parent())
    }

    /// Number of steps from the root widget to this widget.
    #[cfg(test)]
    pub(crate) fn depth(&self, id: WidgetId) -> anyhow::Result<usize> {
        Ok(self.node(id)?.depth)
    }

    /// Children of this widget in their order (see `NodeChildren`): the widgets
    /// returned by its `build`.
    #[cfg(test)]
    pub(crate) fn children(&self, id: WidgetId) -> anyhow::Result<&NodeChildren> {
        Ok(self.node(id)?.children())
    }

    /// The child of this widget with the specified key.
    #[cfg(test)]
    pub(crate) fn child(&self, id: WidgetId, key: &Key) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.child(key))
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget.
    #[cfg(test)]
    pub(crate) fn key(&self, id: WidgetId) -> anyhow::Result<Option<&Key>> {
        Ok(self.node(id)?.key())
    }

    /// Reconciles the child widgets of `parent` with `output`, the output of its `build`.
    ///
    /// For each key, an existing child of the same type is updated and keeps its id.
    /// An existing child of another type is replaced, losing its subtree.
    /// Children with keys that are no longer present are removed with their subtrees.
    /// Returns the children of `parent`.
    #[cfg(test)]
    pub(crate) fn reconcile_built(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        output: &BuildOutput,
    ) -> anyhow::Result<&NodeChildren> {
        let mut needs_expand = Vec::new();
        self.reconcile_children(system, parent, output.children(), &mut needs_expand)
    }

    /// Implementation of `reconcile_built`. `new_children` are the widgets
    /// that the children of `parent` are reconciled with.
    ///
    /// The children are processed in the order of their keys. Then they are put
    /// in the order of `new_children`; a child that is kept is moved
    /// (see `Change::Moved`) if its place among the other kept children
    /// is not the same as before.
    ///
    /// The children that need to be expanded (see `reconcile_node`)
    /// are added to `needs_expand` in the order of their keys.
    ///
    /// An error is returned only if `parent` does not exist, before anything is changed.
    fn reconcile_children(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        new_children: &Children,
        needs_expand: &mut Vec<WidgetId>,
    ) -> anyhow::Result<&NodeChildren> {
        let parent_node = self.node_mut(parent)?;
        parent_node.is_built = true;
        let child_depth = parent_node.depth + 1;
        let window = parent_node.window;
        // The children are put back at the end. Nothing in between returns early:
        // that would leave `parent` without its children.
        let old_children = mem::take(&mut parent_node.children).by_key;
        // Both collections are ordered by key, so they are processed in a single merge pass.
        let mut old_children = old_children.into_iter().peekable();
        // The child for each key, with the position it had before if it's the same widget.
        let mut reconciled_children: BTreeMap<&Key, (WidgetId, Option<u64>)> = BTreeMap::new();
        for (key, new_widget) in new_children.iter_by_key() {
            let mut matching = None;
            while let Some((old_key, old)) = old_children.next_if(|(old_key, _)| old_key <= key) {
                if old_key == *key {
                    matching = Some(old);
                } else {
                    // This key is not present in `new_children`.
                    self.delete_subtree(system, old.id);
                }
            }
            let reconciled = match &matching {
                Some(old) => match self.reconcile_node(system, old.id, new_widget) {
                    Ok((id, child_needs_expand)) => Some((id, child_needs_expand)),
                    Err(error) => {
                        // Not expected. Returning the error would leave `parent`
                        // without its children, so the child is created again instead.
                        warn!(%parent, "failed to update a child, creating it again: {error:#}");
                        None
                    }
                },
                None => None,
            };
            let id = match reconciled {
                Some((id, child_needs_expand)) => {
                    if child_needs_expand {
                        needs_expand.push(id);
                    }
                    id
                }
                None => {
                    let id = self.allocate_id();
                    let new_widget = new_widget.clone_box();
                    let parent = Some((parent, key.clone()));
                    self.insert_node(system, id, new_widget, parent, child_depth);
                    needs_expand.push(id);
                    id
                }
            };
            let old_position = matching.filter(|old| old.id == id).map(|old| old.position);
            reconciled_children.insert(key, (id, old_position));
        }
        for (_, old) in old_children {
            self.delete_subtree(system, old.id);
        }
        // The children are put in the order of `new_children`. A child that is kept
        // is only moved if its place among the other kept children is not the same.
        let in_order: Vec<(&Key, WidgetId, Option<u64>)> = new_children
            .keys()
            .filter_map(|key| {
                let (id, old_position) = reconciled_children.get(key)?;
                Some((key, *id, *old_position))
            })
            .collect();
        let old_positions: Vec<Option<u64>> = in_order
            .iter()
            .map(|(_, _, old_position)| *old_position)
            .collect();
        let mut children = NodeChildren::default();
        for ((key, id, old_position), position) in
            in_order.into_iter().zip(assign_positions(&old_positions))
        {
            if old_position.is_some_and(|old_position| old_position != position) {
                self.changes.push(Change::Moved { id, parent, window });
            }
            children
                .by_key
                .insert(key.clone(), ChildEntry { id, position });
            children.ordered.insert(position, (key.clone(), id));
        }
        let parent_node = self.node_mut(parent)?;
        parent_node.children = children;
        Ok(&parent_node.children)
    }

    /// Adds a child to `parent`, at the position decided by the sorting key
    /// that `widget` has. Returns an error if a child with this key already exists.
    #[cfg(test)]
    pub(crate) fn add_child(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        key: impl Into<Key>,
        widget: WidgetBox,
    ) -> anyhow::Result<WidgetId> {
        let key = key.into();
        let id = self.allocate_id();
        let parent_node = self.node_mut(parent)?;
        let depth = parent_node.depth + 1;
        if !parent_node.children.insert(key.clone(), id) {
            bail!("duplicate child key {key}");
        }
        self.insert_node(system, id, widget, Some((parent, key)), depth);
        Ok(id)
    }

    /// Removes a widget and all its successors. The root widget cannot be removed.
    #[cfg(test)]
    pub(crate) fn remove_subtree(
        &mut self,
        system: &mut System,
        id: WidgetId,
    ) -> anyhow::Result<()> {
        if id == self.root {
            bail!("cannot remove the root widget");
        }
        let node = self
            .nodes
            .remove(&id)
            .with_context(|| format!("widget {id} not found"))?;
        let parent = node.parent();
        if let Some((parent, key)) = &node.parent {
            if let Some(parent_node) = self.nodes.get_mut(parent) {
                parent_node.children.remove(key);
            }
        }
        self.drop_subtree(system, node, parent);
        Ok(())
    }

    /// Removes all widgets, notifying each of them (see `Widget::removed`):
    /// the successors of a widget before the widget itself, so the root widget is the last.
    ///
    /// This must be done before the tree is dropped: dropping a tree
    /// that still has widgets doesn't notify them. The tree cannot be used afterwards.
    pub(crate) fn clear(&mut self, system: &mut System) {
        if let Some(root) = self.nodes.remove(&self.root) {
            self.drop_subtree(system, root, None);
        }
    }

    /// Returns the widget at the specified path.
    #[cfg(test)]
    pub(crate) fn find(&self, path: &KeyPath) -> Option<WidgetId> {
        self.node_by_path(path).map(|(id, _)| id)
    }

    /// Returns the path of the specified widget.
    pub(crate) fn path_of(&self, id: WidgetId) -> anyhow::Result<KeyPath> {
        let mut keys = Vec::new();
        let mut node = self.node(id)?;
        while let Some((parent, key)) = &node.parent {
            keys.push(key.clone());
            node = self.node(*parent)?;
        }
        keys.reverse();
        Ok(KeyPath::from(keys))
    }

    /// Returns the position of the specified widget in its window (see `OrderPath`).
    /// For a widget that is not in a window, it's the position in the tree.
    pub(crate) fn order_path(&self, id: WidgetId) -> anyhow::Result<OrderPath> {
        let mut keys = Vec::new();
        let mut node = self.node(id)?;
        while !node.is_window() {
            let Some((parent, key)) = &node.parent else {
                break;
            };
            let parent_node = self.node(*parent)?;
            let entry = parent_node.children.by_key.get(key);
            let entry = entry.with_context(|| format!("widget {id} is not in its parent"))?;
            keys.push(entry.position);
            node = parent_node;
        }
        keys.reverse();
        Ok(OrderPath::from(keys))
    }

    /// Returns the widget at the specified path if it has type `W`.
    #[cfg(test)]
    pub(crate) fn widget_at<W: Widget>(&self, path: &KeyPath) -> anyhow::Result<&W> {
        let (_, node) = self
            .node_by_path(path)
            .with_context(|| format!("no widget at {path}"))?;
        let widget = &node.widget;
        widget
            .downcast_ref()
            .with_context(|| format!("widget at {path} is not {}: {widget:?}", type_name::<W>()))
    }

    /// Returns a text representation of the tree for debugging and tests.
    ///
    /// Contains one line with the key path and the widget for each widget
    /// in depth-first order: a widget is followed by its children in their order.
    #[cfg(test)]
    pub(crate) fn dump(&self) -> String {
        let mut output = String::new();
        // Contains widgets with the paths of their parents.
        let mut stack = vec![(self.root, KeyPath::root())];
        while let Some((id, mut path)) = stack.pop() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            if let Some((_, key)) = &node.parent {
                path.push(key.clone());
            }
            // Writing to a `String` cannot fail.
            let _ = writeln!(output, "{path} {:?}", node.widget);
            for child in node.children.values().rev() {
                stack.push((*child, path.clone()));
            }
        }
        output
    }

    fn node_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut Node> {
        self.nodes
            .get_mut(&id)
            .with_context(|| format!("widget {id} not found"))
    }

    #[cfg(test)]
    fn node_by_path(&self, path: &KeyPath) -> Option<(WidgetId, &Node)> {
        let mut id = self.root;
        let mut node = self.nodes.get(&id)?;
        for key in path.keys() {
            id = node.child(key)?;
            node = self.nodes.get(&id)?;
        }
        Some((id, node))
    }

    fn allocate_id(&mut self) -> WidgetId {
        let id = WidgetId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Stores a new node without registering it in its parent.
    /// Notifies the widget that it is added (see `Widget::added`).
    fn insert_node(
        &mut self,
        system: &mut System,
        id: WidgetId,
        mut widget: WidgetBox,
        parent: Option<(WidgetId, Key)>,
        depth: usize,
    ) {
        let has_size_hint_extension = widget.as_widget_with_size_hint().is_some();
        let has_layout_extension = widget.as_widget_with_layout().is_some();
        let window = if widget.is::<Window>() {
            self.windows.insert(id);
            Some(id)
        } else {
            let parent_node = parent
                .as_ref()
                .and_then(|(parent, _)| self.nodes.get(parent));
            parent_node.and_then(|parent_node| parent_node.window)
        };
        if let Some(hook) = &mut self.hooks.on_lifecycle {
            hook(id, LifecycleAction::Added);
        }
        if let Err(error) = widget.added(Event::new((), system, id)) {
            warn!(%id, "`added` handler failed: {error:#}");
        }
        self.changes.push(Change::Added {
            id,
            parent: parent.as_ref().map(|(parent, _)| *parent),
            window,
            has_size_hint_extension,
            has_layout_extension,
        });
        self.nodes.insert(
            id,
            Node {
                id,
                widget,
                parent,
                depth,
                is_built: false,
                children: NodeChildren::default(),
                window,
                geometry_queries: Vec::new(),
            },
        );
    }

    /// Updates the widget `existing` from the newly built widget `new`.
    ///
    /// If `new` has a different type, `existing` is deleted together with its subtree,
    /// and a node containing a copy of `new` is created in its place (without registering it
    /// in the parent). Returns the id of the resulting node.
    ///
    /// Also returns whether the resulting node needs to be expanded: `true` if the node
    /// was created, if its widget was modified by the update, or if it has never been
    /// built successfully. Otherwise everything below it is already up to date.
    ///
    /// An error is returned only if `existing` does not exist, before anything is changed.
    fn reconcile_node(
        &mut self,
        system: &mut System,
        existing: WidgetId,
        new: &WidgetArc,
    ) -> anyhow::Result<(WidgetId, bool)> {
        let hash_map::Entry::Occupied(mut entry) = self.nodes.entry(existing) else {
            bail!("widget {existing} not found");
        };
        let node = entry.get_mut();
        match node.widget.update(&**new, Event::new((), system, existing)) {
            Ok(flags) => {
                self.changes.push(Change::Modified {
                    id: existing,
                    flags,
                });
                let data_modified = flags.contains(UpdateFlags::data_modified);
                let needs_expand = data_modified || !node.is_built;
                Ok((existing, needs_expand))
            }
            Err(TypeMismatch) => {
                let mut old_node = entry.remove();
                let parent = old_node.parent.take();
                let depth = old_node.depth;
                let parent_id = parent.as_ref().map(|(parent, _)| *parent);
                self.drop_subtree(system, old_node, parent_id);
                let id = self.allocate_id();
                self.insert_node(system, id, new.clone_box(), parent, depth);
                Ok((id, true))
            }
        }
    }

    /// Deletes a node and all its successors without unregistering it from its parent.
    fn delete_subtree(&mut self, system: &mut System, id: WidgetId) {
        if let Some(node) = self.nodes.remove(&id) {
            let parent = node.parent();
            self.drop_subtree(system, node, parent);
        }
    }

    /// Drops a node that is already taken out of the tree and deletes all its successors.
    ///
    /// Each widget is notified that it is removed (see `Widget::removed`) and then dropped.
    /// This is done for the successors of a widget, in their order,
    /// before the widget itself.
    ///
    /// `parent` is the widget that has lost `node` as a child, if it stays in the tree
    /// (see `Change::Removed`).
    fn drop_subtree(&mut self, system: &mut System, mut node: Node, parent: Option<WidgetId>) {
        let take_reversed_children = |node: &mut Node| -> Vec<WidgetId> {
            let children = mem::take(&mut node.children);
            let children = children.ordered.into_values().rev();
            children.map(|(_, id)| id).collect()
        };
        let children = take_reversed_children(&mut node);
        // Contains nodes taken out of the tree with their successors that are still
        // in the tree, in reverse order, and with the parents to report for them.
        let mut stack = vec![(node, children, parent)];
        while let Some((mut node, mut children, parent)) = stack.pop() {
            if let Some(child) = children.pop() {
                stack.push((node, children, parent));
                if let Some(mut child_node) = self.nodes.remove(&child) {
                    let children = take_reversed_children(&mut child_node);
                    stack.push((child_node, children, None));
                }
            } else {
                let id = node.id;
                self.windows.remove(&id);
                self.geometry_users.remove(&id);
                if let Some(hook) = &mut self.hooks.on_lifecycle {
                    hook(id, LifecycleAction::Removed);
                }
                if let Err(error) = node.widget.removed(Event::new((), system, id)) {
                    warn!(%id, "`removed` handler failed: {error:#}");
                }
                self.changes.push(Change::Removed {
                    id,
                    parent,
                    window: node.window,
                });
            }
        }
    }
}

/// Dropping a tree that still has widgets doesn't notify them (see `Tree::clear`).
impl Drop for Tree {
    fn drop(&mut self) {
        if !self.nodes.is_empty() {
            warn!(
                "tree is dropped without `clear`: {} widgets are not notified",
                self.nodes.len()
            );
        }
    }
}
