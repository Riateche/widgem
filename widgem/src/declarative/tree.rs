//! Persistent tree of widgets.

#[cfg(test)]
mod tests;

mod expand;
mod layout;
mod style;

pub use layout::{Geometry, SizeHints};

use {
    crate::declarative::{
        children::Children,
        event::{Event, EventQueueSender, QueuedCall},
        key::{Key, KeyPath, KeyPathSegment},
        style::StyleComputer,
        system::System,
        tree::{
            layout::{LayoutQueue, NodeLayout},
            style::RestyleQueue,
        },
        widget::{TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetFlags},
        widgets::{Text, WidgetVec, Window},
    },
    crate::types::{PhysicalPixels, Size},
    anyhow::{Context, bail},
    std::{
        any::type_name,
        collections::{BTreeMap, BTreeSet, HashMap, btree_map, hash_map},
        fmt::{self, Display, Write},
        mem,
    },
    tracing::{debug, warn},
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
    /// The parent and the step from the parent to this node. `None` for the root widget.
    parent: Option<(WidgetId, KeyPathSegment)>,
    /// Number of steps from the root widget.
    depth: usize,
    successors: Successors,
    /// `Widget::tag` of the widget.
    tag: &'static str,
    /// `Widget::style_computer` of the widget.
    style_computer: Option<StyleComputer>,
    /// Whether the widget can contain other widgets, so it has a `ContainerStyle`:
    /// it is not atomic (it contains the widget it renders) or it is an atomic widget
    /// with children. Always `false` for a `WidgetVec`.
    is_container: bool,
    /// Result of the last style calculation. `None` if the widget is new.
    style: Option<style::NodeStyle>,
    layout: NodeLayout,
}

/// Successors of a widget in the tree.
///
/// The variant is chosen according to `Widget::flags` when the widget is added
/// and never changes afterwards.
#[derive(Debug)]
enum Successors {
    /// The widget is not atomic. Contains the widget returned by its `render`
    /// (`None` if it has not been rendered successfully yet).
    Rendered(Option<WidgetId>),
    /// The widget is atomic. Contains its children, ordered by key.
    Children(BTreeMap<Key, WidgetId>),
}

impl Successors {
    /// Returns the successors in reverse order.
    fn into_reversed_ids(self) -> Vec<WidgetId> {
        match self {
            Successors::Rendered(rendered) => rendered.into_iter().collect(),
            Successors::Children(children) => children.into_values().rev().collect(),
        }
    }
}

static NO_CHILDREN: BTreeMap<Key, WidgetId> = BTreeMap::new();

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

    /// Returns `true` if the widget is atomic.
    ///
    /// This is determined by `Widget::flags` at the time the widget was added.
    pub fn is_atomic(&self) -> bool {
        match &self.successors {
            Successors::Rendered(_) => false,
            Successors::Children(_) => true,
        }
    }

    /// The widget returned by `render` of this widget. Always `None` for an atomic widget.
    pub fn rendered(&self) -> Option<WidgetId> {
        match &self.successors {
            Successors::Rendered(rendered) => *rendered,
            Successors::Children(_) => None,
        }
    }

    /// Children of this widget, ordered by key. Always empty for a non-atomic widget.
    pub fn children(&self) -> &BTreeMap<Key, WidgetId> {
        match &self.successors {
            Successors::Rendered(_) => &NO_CHILDREN,
            Successors::Children(children) => children,
        }
    }

    /// The child of this widget with the specified key.
    pub fn child(&self, key: &Key) -> Option<WidgetId> {
        self.children().get(key).copied()
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget and for a rendered successor.
    pub fn key(&self) -> Option<&Key> {
        match &self.parent {
            Some((_, KeyPathSegment::Key(key))) => Some(key),
            Some((_, KeyPathSegment::Render)) | None => None,
        }
    }

    fn rendered_mut(&mut self) -> anyhow::Result<&mut Option<WidgetId>> {
        match &mut self.successors {
            Successors::Rendered(rendered) => Ok(rendered),
            Successors::Children(_) => bail!(
                "widget {} is atomic and cannot have a rendered successor",
                self.id
            ),
        }
    }

    fn children_mut(&mut self) -> anyhow::Result<&mut BTreeMap<Key, WidgetId>> {
        match &mut self.successors {
            Successors::Rendered(_) => {
                bail!("widget {} is not atomic and cannot have children", self.id)
            }
            Successors::Children(children) => Ok(children),
        }
    }
}

/// Persistent tree of widgets.
///
/// A non-atomic widget has at most one *rendered* successor (the output of its `render`
/// function). An atomic widget has keyed *children*, ordered by key.
/// Whether a widget is atomic is determined by `Widget::flags` when it is added.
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
    /// Widgets whose layout may be out of date.
    layout_queue: LayoutQueue,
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
            layout_queue: LayoutQueue::default(),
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
        let Some(node) = self.nodes.get_mut(&id) else {
            debug!(%id, "event for a removed widget discarded");
            return None;
        };
        if let Some(hook) = &mut self.hooks.on_event {
            hook(id);
        }
        call.invoke(&mut *node.widget, system);
        // The handler can change the pseudo-classes of the widget.
        self.restyle_queue.add(id);
        if !node.is_container {
            // The handler can change the content of the widget.
            self.layout_queue.add_hints(id, &mut node.layout);
        }
        Some(id)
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
        self.nodes
            .get(&id)
            .with_context(|| format!("widget {id} not found"))
    }

    pub fn widget(&self, id: WidgetId) -> anyhow::Result<&WidgetBox> {
        Ok(&self.node(id)?.widget)
    }

    pub fn widget_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut WidgetBox> {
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

    /// Returns `true` if the widget is atomic.
    ///
    /// This is determined by `Widget::flags` at the time the widget was added.
    pub fn is_atomic(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node(id)?.is_atomic())
    }

    /// The widget returned by `render` of this widget. Always `None` for an atomic widget.
    pub fn rendered(&self, id: WidgetId) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.rendered())
    }

    /// Children of this widget, ordered by key. Always empty for a non-atomic widget.
    pub fn children(&self, id: WidgetId) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        Ok(self.node(id)?.children())
    }

    /// The child of this widget with the specified key.
    pub fn child(&self, id: WidgetId, key: &Key) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.child(key))
    }

    /// The key of this widget among the children of its parent.
    /// `None` for the root widget and for a rendered successor.
    pub fn key(&self, id: WidgetId) -> anyhow::Result<Option<&Key>> {
        Ok(self.node(id)?.key())
    }

    /// Reconciles the rendered successor of `parent` with `new`, the output of its `render`.
    ///
    /// An existing successor of the same type is updated and keeps its id.
    /// Otherwise it is removed together with its subtree, and `new` is stored instead.
    /// Returns the id of the rendered successor.
    ///
    /// Returns an error if `parent` is atomic.
    pub fn reconcile_rendered(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        new_widget: &WidgetArc,
    ) -> anyhow::Result<WidgetId> {
        let parent_node = self.node_mut(parent)?;
        let child_depth = parent_node.depth + 1;
        let old_id = *parent_node.rendered_mut()?;
        let (id, _) =
            self.reconcile_rendered_with(system, parent, child_depth, old_id, new_widget)?;
        Ok(id)
    }

    /// Implementation of `reconcile_rendered` that doesn't fetch `parent`
    /// if its rendered successor is updated in place.
    ///
    /// `child_depth` is the depth of the successors of `parent`;
    /// `old_id` is its current rendered successor. `parent` must not be atomic.
    ///
    /// Also returns whether the rendered successor needs to be expanded (see `reconcile_node`).
    fn reconcile_rendered_with(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        child_depth: usize,
        old_id: Option<WidgetId>,
        new_widget: &WidgetArc,
    ) -> anyhow::Result<(WidgetId, bool)> {
        let (id, needs_expand) = if let Some(old_id) = old_id {
            self.reconcile_node(system, old_id, new_widget)?
        } else {
            let id = self.allocate_id();
            self.insert_node(
                system,
                id,
                new_widget.clone_box(),
                Some((parent, KeyPathSegment::Render)),
                child_depth,
            );
            (id, true)
        };
        if old_id != Some(id) {
            *self.node_mut(parent)?.rendered_mut()? = Some(id);
        }
        Ok((id, needs_expand))
    }

    /// Reconciles the child widgets of `parent` with the children stored in its widget.
    ///
    /// For each key, an existing child of the same type is updated and keeps its id.
    /// An existing child of another type is replaced, losing its subtree.
    /// Children with keys that are no longer present are removed with their subtrees.
    /// Returns the children of `parent`.
    ///
    /// Returns an error if `parent` is not atomic.
    pub fn reconcile_children(
        &mut self,
        system: &mut System,
        parent: WidgetId,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        let parent_node = self.node_mut(parent)?;
        let child_depth = parent_node.depth + 1;
        let old_children = mem::take(parent_node.children_mut()?);
        let new_children = parent_node.widget.children().unwrap_or_default();
        let mut needs_expand = Vec::new();
        self.reconcile_children_with(
            system,
            parent,
            child_depth,
            old_children,
            &new_children,
            &mut needs_expand,
        )
    }

    /// Implementation of `reconcile_children` that doesn't fetch `parent` at the start.
    ///
    /// `child_depth` is the depth of the successors of `parent`; `old_children`
    /// are the child widgets taken from its node; `new_children` are the children
    /// of its widget. `parent` must be atomic.
    ///
    /// The children that need to be expanded (see `reconcile_node`)
    /// are added to `needs_expand` in the order of their keys.
    fn reconcile_children_with(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        child_depth: usize,
        old_children: BTreeMap<Key, WidgetId>,
        new_children: &Children,
        needs_expand: &mut Vec<WidgetId>,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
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
            let (key, id) = match matching {
                Some((old_key, old_id)) => {
                    let (id, child_needs_expand) =
                        self.reconcile_node(system, old_id, new_widget)?;
                    if child_needs_expand {
                        needs_expand.push(id);
                    }
                    (old_key, id)
                }
                None => {
                    let id = self.allocate_id();
                    let segment = KeyPathSegment::Key(key.clone());
                    let new_widget = new_widget.clone_box();
                    self.insert_node(system, id, new_widget, Some((parent, segment)), child_depth);
                    needs_expand.push(id);
                    (key.clone(), id)
                }
            };
            children.insert(key, id);
        }
        for (_, old_id) in old_children {
            self.delete_subtree(system, old_id);
        }
        let parent_node_children = self.node_mut(parent)?.children_mut()?;
        *parent_node_children = children;
        Ok(parent_node_children)
    }

    /// Adds a child to `parent`. Returns an error if `parent` is not atomic
    /// or if a child with this key already exists.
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
        match parent_node.children_mut()?.entry(key.clone()) {
            btree_map::Entry::Occupied(_) => bail!("duplicate child key {:?}", key.as_str()),
            btree_map::Entry::Vacant(entry) => {
                entry.insert(id);
            }
        }
        self.insert_node(
            system,
            id,
            widget,
            Some((parent, KeyPathSegment::Key(key))),
            depth,
        );
        Ok(id)
    }

    /// Removes a widget and all its successors. The root widget cannot be removed.
    pub fn remove_subtree(&mut self, system: &mut System, id: WidgetId) -> anyhow::Result<()> {
        if id == self.root {
            bail!("cannot remove the root widget");
        }
        let mut node = self
            .nodes
            .remove(&id)
            .with_context(|| format!("widget {id} not found"))?;
        if let Some((parent, segment)) = node.parent.take() {
            self.mark_successor_removed(parent);
            let parent_node = self.node_mut(parent)?;
            match segment {
                KeyPathSegment::Render => *parent_node.rendered_mut()? = None,
                KeyPathSegment::Key(key) => {
                    parent_node.children_mut()?.remove(&key);
                }
            }
        }
        self.drop_subtree(system, node);
        Ok(())
    }

    /// Removes all widgets, notifying each of them (see `Widget::removed`):
    /// the successors of a widget before the widget itself, so the root widget is the last.
    ///
    /// This must be done before the tree is dropped: dropping a tree
    /// that still has widgets doesn't notify them. The tree cannot be used afterwards.
    pub fn clear(&mut self, system: &mut System) {
        if let Some(root) = self.nodes.remove(&self.root) {
            self.drop_subtree(system, root);
        }
    }

    /// Returns the widget at the specified path.
    pub fn find(&self, path: &KeyPath) -> Option<WidgetId> {
        self.node_by_path(path).map(|(id, _)| id)
    }

    /// Returns the path of the specified widget.
    pub fn path_of(&self, id: WidgetId) -> anyhow::Result<KeyPath> {
        let mut segments = Vec::new();
        let mut node = self.node(id)?;
        while let Some((parent, segment)) = &node.parent {
            segments.push(segment.clone());
            node = self.node(*parent)?;
        }
        segments.reverse();
        Ok(KeyPath::from(segments))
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

    /// Returns the atomic widgets that act as direct children of the specified widget.
    ///
    /// Each child is replaced by the last widget of its rendering sequence.
    /// If that widget is a `WidgetVec`, it is replaced by its own children,
    /// which are processed in the same way.
    pub fn atomic_children(&self, id: WidgetId) -> anyhow::Result<Vec<WidgetId>> {
        let mut output = Vec::new();
        let mut stack: Vec<WidgetId> = self.node(id)?.children().values().rev().copied().collect();
        while let Some(mut last) = stack.pop() {
            let mut node = self.node(last)?;
            while let Some(rendered) = node.rendered() {
                last = rendered;
                node = self.node(rendered)?;
            }
            if node.widget.is::<WidgetVec>() {
                stack.extend(node.children().values().rev());
            } else {
                output.push(last);
            }
        }
        Ok(output)
    }

    /// Returns a text representation of the tree for debugging and tests.
    ///
    /// Contains one line with the key path and the widget for each widget
    /// in depth-first order: a widget is followed by its rendered successor
    /// and then by its children.
    pub fn dump(&self) -> String {
        let mut output = String::new();
        // Contains widgets with the paths of their parents.
        let mut stack = vec![(self.root, KeyPath::root())];
        while let Some((id, mut path)) = stack.pop() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            if let Some((_, segment)) = &node.parent {
                path.push(segment.clone());
            }
            // Writing to a `String` cannot fail.
            let _ = writeln!(output, "{path} {:?}", node.widget);
            match &node.successors {
                Successors::Rendered(rendered) => {
                    if let Some(rendered) = rendered {
                        stack.push((*rendered, path));
                    }
                }
                Successors::Children(children) => {
                    for child in children.values().rev() {
                        stack.push((*child, path.clone()));
                    }
                }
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
        for segment in path.segments() {
            id = match segment {
                KeyPathSegment::Render => node.rendered()?,
                KeyPathSegment::Key(key) => node.child(key)?,
            };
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
        parent: Option<(WidgetId, KeyPathSegment)>,
        depth: usize,
    ) {
        let successors = if widget.flags().contains(WidgetFlags::atomic) {
            Successors::Children(BTreeMap::new())
        } else {
            Successors::Rendered(None)
        };
        let tag = widget.tag();
        let style_computer = widget.style_computer();
        let is_container = !widget.is::<WidgetVec>()
            && (!widget.flags().contains(WidgetFlags::atomic) || widget.children().is_some());
        let window = if widget.is::<Window>() {
            self.windows.insert(id);
            Some(id)
        } else {
            let parent_node = parent
                .as_ref()
                .and_then(|(parent, _)| self.nodes.get(parent));
            parent_node.and_then(|parent| parent.layout.window)
        };
        if let Some(hook) = &mut self.hooks.on_lifecycle {
            hook(id, LifecycleAction::Added);
        }
        if let Err(error) = widget.added(Event::new((), system)) {
            warn!(%id, "`added` handler failed: {error:#}");
        }
        self.restyle_queue.add(id);
        self.nodes.insert(
            id,
            Node {
                id,
                widget,
                parent,
                depth,
                successors,
                tag,
                style_computer,
                is_container,
                style: None,
                layout: NodeLayout::new(window),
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
        match node.widget.update(&**new) {
            Ok(flags) => {
                if flags.contains(UpdateFlags::style_modified) {
                    self.restyle_queue.add(existing);
                }
                let data_modified = flags.contains(UpdateFlags::data_modified);
                if data_modified && !node.is_container {
                    // The size of the content could have changed.
                    self.layout_queue.add_hints(existing, &mut node.layout);
                }
                let never_rendered = matches!(node.successors, Successors::Rendered(None));
                Ok((existing, data_modified || never_rendered))
            }
            Err(TypeMismatch) => {
                let mut old_node = entry.remove();
                let parent = old_node.parent.take();
                let depth = old_node.depth;
                if let Some((parent, _)) = &parent {
                    self.mark_successor_removed(*parent);
                }
                self.drop_subtree(system, old_node);
                let id = self.allocate_id();
                self.insert_node(system, id, new.clone_box(), parent, depth);
                Ok((id, true))
            }
        }
    }

    /// Deletes a node and all its successors without unregistering it from its parent.
    fn delete_subtree(&mut self, system: &mut System, id: WidgetId) {
        if let Some(node) = self.nodes.remove(&id) {
            if let Some((parent, _)) = &node.parent {
                self.mark_successor_removed(*parent);
            }
            self.drop_subtree(system, node);
        }
    }

    /// Drops a node that is already taken out of the tree and deletes all its successors.
    ///
    /// Each widget is notified that it is removed (see `Widget::removed`) and then dropped.
    /// This is done for the successors of a widget, in the order of their keys,
    /// before the widget itself.
    fn drop_subtree(&mut self, system: &mut System, node: Node) {
        // Contains nodes taken out of the tree
        // with their successors that are still in the tree, in reverse order.
        let mut stack = vec![(node.id, node.widget, node.successors.into_reversed_ids())];
        while let Some((id, mut widget, mut successors)) = stack.pop() {
            if let Some(successor) = successors.pop() {
                stack.push((id, widget, successors));
                if let Some(node) = self.nodes.remove(&successor) {
                    stack.push((node.id, node.widget, node.successors.into_reversed_ids()));
                }
            } else {
                self.windows.remove(&id);
                if let Some(hook) = &mut self.hooks.on_lifecycle {
                    hook(id, LifecycleAction::Removed);
                }
                if let Err(error) = widget.removed(Event::new((), system)) {
                    warn!(%id, "`removed` handler failed: {error:#}");
                }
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
