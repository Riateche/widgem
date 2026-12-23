//! Persistent tree of widgets.

#[cfg(test)]
mod tests;

mod change;
mod expand;
mod focus;
mod keyboard;
mod layout;
mod mouse;
mod style;

use {
    crate::{
        declarative::{
            event::{Event, EventQueueSender, QueuedCall},
            key::{Key, KeyPath},
            render_output::RenderOutput,
            style::StyleComputer,
            system::System,
            tree::{
                focus::FocusState,
                layout::{LayoutQueue, NodeLayout},
                mouse::MouseState,
                style::RestyleQueue,
            },
            widget::{TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox},
            widgets::{Text, Window},
        },
        types::{PhysicalPixels, Size},
    },
    anyhow::{Context, bail},
    std::{
        any::type_name,
        collections::{BTreeMap, BTreeSet, HashMap, HashSet, btree_map, hash_map},
        fmt::{self, Display, Write},
        mem,
        sync::OnceLock,
    },
    tracing::{debug, warn},
};
pub use {
    change::Change,
    layout::{Geometry, SizeHints},
};

/// Identifies a persistent widget in a `Tree`.
///
/// The id stays the same for as long as the widget persists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId(u64);

impl WidgetId {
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
pub struct Node {
    id: WidgetId,
    /// Current persistent state of this widget.
    widget: WidgetBox,
    /// The parent and the key of this widget among its children. `None` for the root widget.
    parent: Option<(WidgetId, Key)>,
    /// Number of steps from the root widget.
    depth: usize,
    /// Whether the output of `render` of the widget has been stored in `children`
    /// at least once.
    is_rendered: bool,
    /// Children of the widget, ordered by key: the widgets returned by its `render`.
    children: BTreeMap<Key, WidgetId>,
    /// `Widget::tag` of the widget.
    tag: &'static str,
    /// `Widget::style_computer` of the widget.
    style_computer: Option<StyleComputer>,
    /// Whether the widget can contain other widgets (the widgets it renders),
    /// so it has a `ContainerStyle`: it doesn't have content of its own
    /// (see `WidgetWithSizeHint`).
    is_container: bool,
    /// Result of the last style calculation. `None` if the widget is new.
    style: Option<style::NodeStyle>,
    layout: NodeLayout,
    /// Whether the mouse pointer has entered the widget and not left it,
    /// so the widget has the `:hover` pseudo-class.
    is_hovered: bool,
    /// Whether the widget has the keyboard focus of its window or is a key event delegate
    /// of the widget that has it, so the widget has the `:focus` pseudo-class.
    is_focused: bool,
    /// Whether the widget is in the list of focusable widgets of its window.
    /// Its key in that list is `path`.
    is_registered_focusable: bool,
    /// The closest `Window` among the widget and its ancestors.
    /// It never changes: a widget cannot be moved to another parent.
    window: Option<WidgetId>,
    /// The path of the widget in the tree. It's constructed when it's first needed
    /// (see `Tree::path`), so it's empty until then. The path of a widget
    /// never changes.
    path: OnceLock<KeyPath>,
}

impl Node {
    pub fn id(&self) -> WidgetId {
        self.id
    }

    /// Current persistent state of the widget.
    pub fn widget(&self) -> &WidgetBox {
        &self.widget
    }

    pub fn parent(&self) -> Option<WidgetId> {
        self.parent.as_ref().map(|(parent, _)| *parent)
    }

    /// Number of steps from the root widget to this widget.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Children of this widget, ordered by key: the widgets returned by its `render`.
    pub fn children(&self) -> &BTreeMap<Key, WidgetId> {
        &self.children
    }

    /// The child of this widget with the specified key.
    pub fn child(&self, key: &Key) -> Option<WidgetId> {
        self.children.get(key).copied()
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget.
    pub fn key(&self) -> Option<&Key> {
        self.parent.as_ref().map(|(_, key)| key)
    }

    /// The window that contains this widget: the closest `Window` among
    /// the widget and its ancestors.
    pub fn window(&self) -> Option<WidgetId> {
        self.window
    }

    /// Whether this widget is a `Window`.
    pub fn is_window(&self) -> bool {
        self.window == Some(self.id)
    }
}

/// Persistent tree of widgets.
///
/// Every widget has keyed children, ordered by key: the widgets returned
/// by its `render` function. A single returned widget has the key `0`
/// (see `RenderOutput`).
///
/// The widgets are stored in a flat map, and no operation is recursive,
/// so the depth of the tree is not limited by the size of the call stack.
#[derive(Debug)]
pub struct Tree {
    nodes: HashMap<WidgetId, Node>,
    root: WidgetId,
    next_id: u64,
    /// Receives handler calls for events emitted by the widgets of this tree.
    event_sender: EventQueueSender,
    /// Widgets whose styles may be out of date.
    restyle_queue: RestyleQueue,
    /// All `Window` widgets of the tree.
    windows: BTreeSet<WidgetId>,
    /// What has happened to the widgets since the last `take_changes`.
    changes: Vec<Change>,
    /// Widgets whose layout may be out of date.
    layout_queue: LayoutQueue,
    /// State of the mouse in the windows that have received mouse events.
    mouse: HashMap<WidgetId, MouseState>,
    /// State of the keyboard focus in the windows that have focusable widgets
    /// or have received keyboard events.
    focus: HashMap<WidgetId, FocusState>,
    /// The windows whose widgets have called `System::cancel_ime_preedit`
    /// (see `take_ime_reset_request`).
    ime_reset_requests: HashSet<WidgetId>,
    hooks: Hooks,
}

/// What happens to a persistent widget, as reported to the `Tree::on_lifecycle` hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LifecycleAction {
    /// The widget is added to the tree (see `Widget::added`).
    Added,
    /// The widget is removed from the tree (see `Widget::removed`).
    Removed,
}

type Hook = Box<dyn FnMut(WidgetId) + Send>;
type LifecycleHook = Box<dyn FnMut(WidgetId, LifecycleAction) + Send>;
type SizeHintHook = Box<dyn FnMut(WidgetId, Option<PhysicalPixels>) + Send>;

/// Callbacks that report what the tree does.
/// See `Tree::on_render`, `Tree::on_event`, `Tree::on_style`, `Tree::on_lifecycle`,
/// `Tree::on_size_hint` and `Tree::on_layout`.
#[derive(Default)]
struct Hooks {
    on_render: Option<Hook>,
    on_event: Option<Hook>,
    on_style: Option<Hook>,
    on_lifecycle: Option<LifecycleHook>,
    on_size_hint: Option<SizeHintHook>,
    on_layout: Option<Hook>,
}

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hooks")
            .field("on_render", &self.on_render.is_some())
            .field("on_event", &self.on_event.is_some())
            .field("on_style", &self.on_style.is_some())
            .field("on_lifecycle", &self.on_lifecycle.is_some())
            .field("on_size_hint", &self.on_size_hint.is_some())
            .field("on_layout", &self.on_layout.is_some())
            .finish()
    }
}

impl Tree {
    /// Creates a tree containing only the root widget.
    pub fn new(system: &mut System, root: WidgetBox, event_sender: EventQueueSender) -> Self {
        let root_id = WidgetId(0);
        let mut tree = Self {
            nodes: HashMap::new(),
            root: root_id,
            next_id: 1,
            event_sender,
            restyle_queue: RestyleQueue::default(),
            windows: BTreeSet::new(),
            changes: Vec::new(),
            layout_queue: LayoutQueue::default(),
            mouse: HashMap::new(),
            focus: HashMap::new(),
            ime_reset_requests: HashSet::new(),
            hooks: Hooks::default(),
        };
        tree.insert_node(system, root_id, root, None, 0);
        tree
    }

    pub fn root(&self) -> WidgetId {
        self.root
    }

    /// Sets a function that is called with the id of a widget before each call
    /// of its `render`. It replaces the previous one. Intended for tests and debugging.
    pub fn on_render(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_render = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget before each call
    /// of an event handler on it. It replaces the previous one.
    /// Intended for tests and debugging.
    pub fn on_event(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_event = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget each time
    /// its style is calculated. It replaces the previous one.
    /// Intended for tests and debugging.
    pub fn on_style(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_style = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget and the action
    /// before each call of its `Widget::added` or `Widget::removed`.
    /// It replaces the previous one. Intended for tests and debugging.
    ///
    /// The root widget is added when the tree is created, before a hook can be set,
    /// so its addition is not reported.
    pub fn on_lifecycle(&mut self, hook: impl FnMut(WidgetId, LifecycleAction) + Send + 'static) {
        self.hooks.on_lifecycle = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget each time
    /// a size hint of the widget is calculated: with `None` for the horizontal hint,
    /// and with a width for the vertical hint of the widget that has this width.
    /// It replaces the previous one. Intended for tests and debugging.
    pub fn on_size_hint(
        &mut self,
        hook: impl FnMut(WidgetId, Option<PhysicalPixels>) + Send + 'static,
    ) {
        self.hooks.on_size_hint = Some(Box::new(hook));
    }

    /// Sets a function that is called with the id of a widget each time
    /// the widget arranges the widgets it contains. It replaces the previous one.
    /// Intended for tests and debugging.
    pub fn on_layout(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.hooks.on_layout = Some(Box::new(hook));
    }

    /// Calls a pending event handler on its target widget.
    ///
    /// Returns the target. If the target has been removed since the event was emitted,
    /// the call is discarded and `None` is returned.
    pub fn handle_event(&mut self, system: &mut System, call: QueuedCall) -> Option<WidgetId> {
        let id = call.target();
        let result = self.call_event_handler(id, |widget| call.invoke(widget, system));
        if result.is_none() {
            debug!(%id, "event for a removed widget discarded");
        }
        result
    }

    /// Calls `handler`, which calls an event handler, with the widget.
    /// The `on_event` hook is called before that.
    ///
    /// Returns the widget: it must be brought up to date with `expand_many`.
    /// If there is no such widget, `handler` is not called and `None` is returned.
    pub fn call_event_handler(
        &mut self,
        id: WidgetId,
        handler: impl FnOnce(&mut dyn Widget),
    ) -> Option<WidgetId> {
        if !self.nodes.contains_key(&id) {
            return None;
        }
        if let Some(hook) = &mut self.hooks.on_event {
            hook(id);
        }
        self.call_handler(id, |widget| {
            handler(widget);
            Some(id)
        })
    }

    /// Calls `handler` with the widget and returns its output.
    ///
    /// `handler` returns `None` if it has not called anything that could modify
    /// the widget: for example, if the widget turns out not to receive the event.
    /// Otherwise the widget is recorded as modified (see `Change::Modified`),
    /// and it must be brought up to date with `expand_many`.
    ///
    /// If there is no such widget, `handler` is not called and `None` is returned.
    pub fn call_handler<R>(
        &mut self,
        id: WidgetId,
        handler: impl FnOnce(&mut dyn Widget) -> Option<R>,
    ) -> Option<R> {
        let node = self.nodes.get_mut(&id)?;
        let output = handler(&mut *node.widget)?;
        self.changes.push(Change::Modified {
            id,
            flags: UpdateFlags::all(),
        });
        // The handler can change the pseudo-classes of the widget.
        self.restyle_queue.add(id);
        if !node.is_container {
            // The handler can change the content of the widget.
            self.layout_queue.add_hints(id, &mut node.layout);
        }
        Some(output)
    }

    /// Calls `handler` with a widget that receives an input event and returns its output.
    /// The widget is added to `touched`.
    ///
    /// `handler` returns `None` if the widget doesn't receive such events.
    /// In that case, if there is no such widget, or if `handler` fails (which is logged
    /// as a warning with `name`, the name of the event), the default value is returned.
    fn call_input_handler<R: Default>(
        &mut self,
        system: &mut System,
        id: WidgetId,
        touched: &mut Vec<WidgetId>,
        name: &str,
        handler: impl FnOnce(&mut dyn Widget, &mut System) -> Option<anyhow::Result<R>>,
    ) -> R {
        let Some(result) = self.call_handler(id, |widget| handler(widget, system)) else {
            return R::default();
        };
        if system.take_ime_preedit_cancelled() {
            if let Some(window) = self.nodes.get(&id).and_then(Node::window) {
                self.ime_reset_requests.insert(window);
            }
        }
        touched.push(id);
        match result {
            Ok(output) => output,
            Err(error) => {
                warn!(%id, "`{name}` handler failed: {error:#}");
                R::default()
            }
        }
    }

    /// Returns what has happened to the widgets since the previous call,
    /// in the order it happened.
    pub fn take_changes(&mut self) -> Vec<Change> {
        mem::take(&mut self.changes)
    }

    /// Number of widgets in the tree.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Always `false`: the root widget always exists.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// Returns the widget with the specified id together with its position in the tree.
    ///
    /// Prefer this to multiple calls of the accessors below for the same widget.
    pub fn node(&self, id: WidgetId) -> anyhow::Result<&Node> {
        self.get(id)
            .with_context(|| format!("widget {id} not found"))
    }

    /// Like `node`, but returns `None` if there is no such widget.
    pub fn get(&self, id: WidgetId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Whether the widget exists and is a `Window`.
    pub fn is_window(&self, id: WidgetId) -> bool {
        self.windows.contains(&id)
    }

    pub fn widget(&self, id: WidgetId) -> anyhow::Result<&WidgetBox> {
        Ok(&self.node(id)?.widget)
    }

    /// Gives mutable access to a widget for what doesn't modify the widget
    /// in a way that the rest of the system should know about, like drawing it
    /// or measuring its content. Unlike `widget_mut`, nothing is recorded.
    pub(in crate::declarative) fn widget_mut_untracked(
        &mut self,
        id: WidgetId,
    ) -> Option<&mut WidgetBox> {
        Some(&mut self.nodes.get_mut(&id)?.widget)
    }

    pub fn widget_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut WidgetBox> {
        if self.contains(id) {
            self.changes.push(Change::Modified {
                id,
                flags: UpdateFlags::all(),
            });
        }
        self.restyle_queue.add(id);
        self.mark_hints_dirty(id);
        Ok(&mut self.node_mut(id)?.widget)
    }

    /// Returns the size of the text of a `Text` widget when its height is not restricted.
    ///
    /// If `width` is specified, the text is wrapped at that width. Otherwise, its width
    /// is not restricted either. The size depends on the style of the widget,
    /// so the styles should be up to date (see `update_styles`).
    ///
    /// Returns an error if there is no such widget, if it's not a `Text`,
    /// or if no fonts are loaded (see `AppBuilder`).
    pub fn unrestricted_text_size(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        let node = self
            .nodes
            .get_mut(&id)
            .with_context(|| format!("widget {id} not found"))?;
        let text = node
            .widget
            .downcast_mut::<Text>()
            .with_context(|| format!("widget {id} is not a Text"))?;
        text.unrestricted_text_size(system.font_system_mut(), width)
    }

    pub fn parent(&self, id: WidgetId) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.parent())
    }

    /// Number of steps from the root widget to this widget.
    pub fn depth(&self, id: WidgetId) -> anyhow::Result<usize> {
        Ok(self.node(id)?.depth)
    }

    /// Children of this widget, ordered by key: the widgets returned by its `render`.
    pub fn children(&self, id: WidgetId) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        Ok(self.node(id)?.children())
    }

    /// The child of this widget with the specified key.
    pub fn child(&self, id: WidgetId, key: &Key) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.child(key))
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget.
    pub fn key(&self, id: WidgetId) -> anyhow::Result<Option<&Key>> {
        Ok(self.node(id)?.key())
    }

    /// Reconciles the child widgets of `parent` with `output`, the output of its `render`.
    ///
    /// For each key, an existing child of the same type is updated and keeps its id.
    /// An existing child of another type is replaced, losing its subtree.
    /// Children with keys that are no longer present are removed with their subtrees.
    /// Returns the children of `parent`.
    pub fn reconcile_rendered(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        output: &RenderOutput,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        let mut needs_expand = Vec::new();
        self.reconcile_children(system, parent, output.children(), &mut needs_expand)
    }

    /// Implementation of `reconcile_rendered`. `new_children` are the widgets
    /// that the children of `parent` are reconciled with, ordered by key.
    ///
    /// The children that need to be expanded (see `reconcile_node`)
    /// are added to `needs_expand` in the order of their keys.
    ///
    /// An error is returned only if `parent` does not exist, before anything is changed.
    fn reconcile_children<'a>(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        new_children: impl IntoIterator<Item = (&'a Key, &'a WidgetArc)>,
        needs_expand: &mut Vec<WidgetId>,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        let parent_node = self.node_mut(parent)?;
        parent_node.is_rendered = true;
        let child_depth = parent_node.depth + 1;
        // The children are put back at the end. Nothing in between returns early:
        // that would leave `parent` without its children.
        let old_children = mem::take(&mut parent_node.children);
        // Both collections are ordered by key, so they are processed in a single merge pass.
        let mut old_children = old_children.into_iter().peekable();
        let mut children = BTreeMap::new();
        for (key, new_widget) in new_children {
            let mut matching = None;
            while let Some((old_key, old_id)) = old_children.next_if(|(old_key, _)| old_key <= key)
            {
                if old_key == *key {
                    matching = Some((old_key, old_id));
                } else {
                    // This key is not present in `new_children`.
                    self.delete_subtree(system, old_id);
                }
            }
            let reconciled = match matching {
                Some((old_key, old_id)) => match self.reconcile_node(system, old_id, new_widget) {
                    Ok((id, child_needs_expand)) => Some((old_key, id, child_needs_expand)),
                    Err(error) => {
                        // Not expected. Returning the error would leave `parent`
                        // without its children, so the child is created again instead.
                        warn!(%parent, "failed to update a child, creating it again: {error:#}");
                        None
                    }
                },
                None => None,
            };
            let (key, id) = match reconciled {
                Some((old_key, id, child_needs_expand)) => {
                    if child_needs_expand {
                        needs_expand.push(id);
                    }
                    (old_key, id)
                }
                None => {
                    let id = self.allocate_id();
                    let new_widget = new_widget.clone_box();
                    let parent = Some((parent, key.clone()));
                    self.insert_node(system, id, new_widget, parent, child_depth);
                    needs_expand.push(id);
                    (key.clone(), id)
                }
            };
            children.insert(key, id);
        }
        for (_, old_id) in old_children {
            self.delete_subtree(system, old_id);
        }
        let parent_node = self.node_mut(parent)?;
        parent_node.children = children;
        Ok(&parent_node.children)
    }

    /// Adds a child to `parent`. Returns an error if a child with this key already exists.
    pub fn add_child(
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
        match parent_node.children.entry(key.clone()) {
            btree_map::Entry::Occupied(_) => bail!("duplicate child key {key}"),
            btree_map::Entry::Vacant(entry) => {
                entry.insert(id);
            }
        }
        self.insert_node(system, id, widget, Some((parent, key)), depth);
        Ok(id)
    }

    /// Removes a widget and all its successors. The root widget cannot be removed.
    pub fn remove_subtree(&mut self, system: &mut System, id: WidgetId) -> anyhow::Result<()> {
        if id == self.root {
            bail!("cannot remove the root widget");
        }
        let node = self
            .nodes
            .remove(&id)
            .with_context(|| format!("widget {id} not found"))?;
        let parent = node.parent();
        if let Some((parent, key)) = &node.parent {
            self.mark_child_removed(*parent);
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
    pub fn clear(&mut self, system: &mut System) {
        if let Some(root) = self.nodes.remove(&self.root) {
            self.drop_subtree(system, root, None);
        }
    }

    /// Returns the widget at the specified path.
    pub fn find(&self, path: &KeyPath) -> Option<WidgetId> {
        self.node_by_path(path).map(|(id, _)| id)
    }

    /// Returns the path of the specified widget.
    pub fn path_of(&self, id: WidgetId) -> anyhow::Result<KeyPath> {
        let mut keys = Vec::new();
        let mut node = self.node(id)?;
        if let Some(path) = node.path.get() {
            return Ok(path.clone());
        }
        while let Some((parent, key)) = &node.parent {
            keys.push(key.clone());
            node = self.node(*parent)?;
        }
        keys.reverse();
        Ok(KeyPath::from(keys))
    }

    /// Returns the path of the specified widget, stored in its node: the path
    /// is constructed and stored if it's not there yet (see `Node::path`).
    ///
    /// Unlike `path_of`, it makes the widget keep its path, so it's meant for
    /// the widgets whose paths are needed repeatedly.
    pub fn path(&self, id: WidgetId) -> anyhow::Result<&KeyPath> {
        let node = self.node(id)?;
        if let Some(path) = node.path.get() {
            return Ok(path);
        }
        let path = self.path_of(id)?;
        Ok(node.path.get_or_init(|| path))
    }

    /// Returns the widget at the specified path if it has type `W`.
    pub fn widget_at<W: Widget>(&self, path: &KeyPath) -> anyhow::Result<&W> {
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
    /// in depth-first order: a widget is followed by its children.
    pub fn dump(&self) -> String {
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
        let tag = widget.tag();
        let style_computer = widget.style_computer();
        let is_container = widget.as_widget_with_size_hint().is_none();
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
        self.restyle_queue.add(id);
        self.changes.push(Change::Added {
            id,
            parent: parent.as_ref().map(|(parent, _)| *parent),
            window,
            is_container,
        });
        self.nodes.insert(
            id,
            Node {
                id,
                widget,
                parent,
                depth,
                is_rendered: false,
                children: BTreeMap::new(),
                tag,
                style_computer,
                is_container,
                style: None,
                layout: NodeLayout::default(),
                is_hovered: false,
                is_focused: false,
                is_registered_focusable: false,
                window,
                path: OnceLock::new(),
            },
        );
    }

    /// Updates the widget `existing` from the newly rendered widget `new`.
    ///
    /// If `new` has a different type, `existing` is deleted together with its subtree,
    /// and a node containing a copy of `new` is created in its place (without registering it
    /// in the parent). Returns the id of the resulting node.
    ///
    /// Also returns whether the resulting node needs to be expanded: `true` if the node
    /// was created, if its widget was modified by the update, or if it has never been
    /// rendered successfully. Otherwise everything below it is already up to date.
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
                if flags.contains(UpdateFlags::style_modified) {
                    self.restyle_queue.add(existing);
                }
                let data_modified = flags.contains(UpdateFlags::data_modified);
                if data_modified && !node.is_container {
                    // The size of the content could have changed.
                    self.layout_queue.add_hints(existing, &mut node.layout);
                }
                let needs_expand = data_modified || !node.is_rendered;
                // The widget could have become focusable or not focusable.
                self.refresh_focusable(existing);
                Ok((existing, needs_expand))
            }
            Err(TypeMismatch) => {
                let mut old_node = entry.remove();
                let parent = old_node.parent.take();
                let depth = old_node.depth;
                let parent_id = parent.as_ref().map(|(parent, _)| *parent);
                if let Some(parent) = parent_id {
                    self.mark_child_removed(parent);
                }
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
            if let Some(parent) = parent {
                self.mark_child_removed(parent);
            }
            self.drop_subtree(system, node, parent);
        }
    }

    /// Drops a node that is already taken out of the tree and deletes all its successors.
    ///
    /// Each widget is notified that it is removed (see `Widget::removed`) and then dropped.
    /// This is done for the successors of a widget, in the order of their keys,
    /// before the widget itself.
    ///
    /// `parent` is the widget that has lost `node` as a child, if it stays in the tree
    /// (see `Change::Removed`).
    fn drop_subtree(&mut self, system: &mut System, mut node: Node, parent: Option<WidgetId>) {
        let take_reversed_children = |node: &mut Node| -> Vec<WidgetId> {
            let children = mem::take(&mut node.children);
            children.into_values().rev().collect()
        };
        self.forget_focusable(&node);
        let children = take_reversed_children(&mut node);
        // Contains nodes taken out of the tree with their successors that are still
        // in the tree, in reverse order, and with the parents to report for them.
        let mut stack = vec![(node, children, parent)];
        while let Some((mut node, mut children, parent)) = stack.pop() {
            if let Some(child) = children.pop() {
                stack.push((node, children, parent));
                if let Some(mut child_node) = self.nodes.remove(&child) {
                    self.forget_focusable(&child_node);
                    let children = take_reversed_children(&mut child_node);
                    stack.push((child_node, children, None));
                }
            } else {
                let id = node.id;
                if self.windows.remove(&id) {
                    self.forget_mouse_state(id);
                    self.forget_focus_state(id);
                }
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
                    path: node.path.into_inner(),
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
