//! Calculation of styles of the widgets of a tree.

use {
    super::{Node, Tree, WidgetId},
    crate::declarative::{
        event::Event,
        key::KeyPath,
        style::{
            ComputedStyle, ContainerStyle, InheritedStyle, ItemStyle, PseudoClasses, Style,
            StyleChange, StyleInput, cascade::Cascade, declaration::Declaration, selector::Element,
            sheet::StyleSheets,
        },
        system::System,
        widgets::Window,
    },
    anyhow::Context,
    std::{
        any::type_name,
        borrow::Cow,
        collections::{HashMap, HashSet},
        mem,
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Widgets whose styles may be out of date.
#[derive(Debug, Default)]
pub(super) struct RestyleQueue {
    /// Widgets that were created or could have been changed since the last calculation.
    /// Can contain duplicates and widgets that no longer exist.
    candidates: Vec<WidgetId>,
}

impl RestyleQueue {
    pub(super) fn add(&mut self, id: WidgetId) {
        self.candidates.push(id);
    }
}

/// Calculated style-related state of a widget, together with everything
/// it was calculated from (except the stylesheets and the ancestors used by selectors).
#[derive(Debug, Clone)]
pub(super) struct NodeStyle {
    /// Classes, individually set properties and inline style of the widget
    /// at the time of the calculation.
    widget_style: Option<Style>,
    /// Individually set properties of the widget followed by its parsed inline style.
    inline: Arc<[Declaration]>,
    /// Pseudo-classes reported by the widget at the time of the calculation,
    /// and `:hover` if the mouse pointer was over it.
    own_pseudoclasses: PseudoClasses,
    /// Whether the widget was not explicitly disabled at the time of the calculation.
    own_enabled: bool,
    /// Scale of the widget at the time of the calculation, if it's a `Window`.
    window_scale: Option<f32>,
    /// Inherited style of the parent that was used. `None` for the root.
    parent_inherited: Option<Arc<InheritedStyle>>,
    /// Enabled state of the parent that was used. `true` for the root.
    parent_enabled: bool,

    /// `false` if the widget or any of its ancestors is explicitly disabled.
    is_enabled: bool,
    styles: Styles,
}

/// Styles of a widget.
#[derive(Debug, Clone)]
struct Styles {
    inherited: Arc<InheritedStyle>,
    /// Style created by the `StyleComputer` of the widget, if it has one.
    computed: Option<Arc<dyn ComputedStyle>>,
    /// Style of the widget as an item of the layout.
    item: Arc<ItemStyle>,
    /// Style of the widget as a container. `None` if the widget cannot contain
    /// other widgets.
    container: Option<Arc<ContainerStyle>>,
}

impl Styles {
    /// Returns `true` if all styles are the same allocations as in `other`.
    fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inherited, &other.inherited)
            && same_arc(self.computed.as_ref(), other.computed.as_ref())
            && Arc::ptr_eq(&self.item, &other.item)
            && same_arc(self.container.as_ref(), other.container.as_ref())
    }
}

/// What the layout has to do after the styles of a widget are calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutImpact {
    /// The styles that the layout uses are the same.
    None,
    /// The size of the content of the widget could have changed.
    Content,
    /// The widget could have changed as an item of the layout or as a container,
    /// or it has been shown or hidden.
    Structure,
}

impl Styles {
    /// Returns what the layout has to do when the styles of a widget are replaced
    /// by these styles. `old` is `None` if the styles are calculated for the first time.
    fn layout_impact(&self, old: Option<&Self>) -> LayoutImpact {
        let Some(old) = old else {
            return LayoutImpact::Structure;
        };
        if self.inherited.is_hidden != old.inherited.is_hidden
            || !Arc::ptr_eq(&self.item, &old.item)
        {
            return LayoutImpact::Structure;
        }
        match (&self.container, &old.container) {
            (Some(container), Some(old_container)) => {
                // A change of how the widget is painted is not important.
                if !Arc::ptr_eq(container, old_container) && container.affects_layout(old_container)
                {
                    return LayoutImpact::Structure;
                }
            }
            (None, None) => {
                if !Arc::ptr_eq(&self.inherited, &old.inherited)
                    && self.inherited.affects_content_size(&old.inherited)
                {
                    return LayoutImpact::Content;
                }
            }
            (Some(_), None) | (None, Some(_)) => return LayoutImpact::Structure,
        }
        LayoutImpact::None
    }
}

/// Replaces `new` with `old` if they are equal, so that the previous allocation is kept.
fn keep_equal<T: PartialEq>(old: &Option<Arc<T>>, new: &mut Option<Arc<T>>) {
    if let (Some(old), Some(new_value)) = (old, &*new) {
        if **old == **new_value {
            *new = Some(Arc::clone(old));
        }
    }
}

impl NodeStyle {
    pub(super) fn inherited(&self) -> &Arc<InheritedStyle> {
        &self.styles.inherited
    }

    /// Style of the widget as an item of the layout.
    pub(super) fn item(&self) -> &Arc<ItemStyle> {
        &self.styles.item
    }

    /// Style of the widget as a container. `None` if the widget cannot contain
    /// other widgets.
    pub(super) fn container(&self) -> Option<&Arc<ContainerStyle>> {
        self.styles.container.as_ref()
    }

    /// Pseudo-classes that the widget had for selectors.
    fn pseudoclasses(&self) -> PseudoClasses {
        effective_pseudoclasses(self.own_pseudoclasses, self.is_enabled)
    }
}

fn effective_pseudoclasses(own: PseudoClasses, is_enabled: bool) -> PseudoClasses {
    let mut pseudoclasses = own;
    if !is_enabled {
        pseudoclasses |= PseudoClasses::DISABLED;
    }
    pseudoclasses
}

/// Returns the pseudo-classes that the widget has regardless of its ancestors:
/// the ones that the widget is allowed to report (the ones that are not determined
/// by the system), `:hover` and `:focus`.
fn own_pseudoclasses(node: &Node) -> PseudoClasses {
    let mut pseudoclasses = node.widget.pseudoclasses() & PseudoClasses::ACTIVE;
    pseudoclasses.set(PseudoClasses::HOVER, node.is_hovered);
    pseudoclasses.set(PseudoClasses::FOCUS, node.is_focused);
    pseudoclasses
}

/// Returns the classes, the individually set properties and the inline style
/// of the widget, if it can be styled.
fn widget_style(node: &Node) -> Option<&Style> {
    let widget = node.widget.as_widget_with_style()?;
    Some(widget.style())
}

fn same_arc<T: ?Sized>(first: Option<&Arc<T>>, second: Option<&Arc<T>>) -> bool {
    match (first, second) {
        (Some(first), Some(second)) => Arc::ptr_eq(first, second),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// A widget of a tree as a subject of selectors.
#[derive(Clone, Copy)]
struct NodeElement<'a> {
    nodes: &'a HashMap<WidgetId, Node>,
    node: &'a Node,
    /// Whether the widget is enabled, taking its ancestors into account.
    is_enabled: bool,
}

impl Element for NodeElement<'_> {
    fn tag(&self) -> &str {
        self.node.tag
    }

    fn classes(&self) -> impl Iterator<Item = &str> {
        let widget_style = widget_style(self.node);
        let classes = widget_style.map_or(&[][..], Style::classes);
        classes.iter().map(|class| &**class)
    }

    fn has_class(&self, class: &str) -> bool {
        widget_style(self.node).is_some_and(|properties| properties.has_class(class))
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        effective_pseudoclasses(own_pseudoclasses(self.node), self.is_enabled)
    }

    fn parent(&self) -> Option<Self> {
        let node = self.nodes.get(&self.node.parent()?)?;
        // Ancestors are always processed before descendants.
        let is_enabled = node.style.as_ref().is_none_or(|style| style.is_enabled);
        Some(Self {
            nodes: self.nodes,
            node,
            is_enabled,
        })
    }
}

/// Everything that the result of the cascade for a widget without an inline style
/// depends on, given that the styles of its ancestors don't change.
///
/// Selectors only see the tag, the classes and the pseudo-classes of the widget
/// and of its ancestors, so widgets with the same parent that are equal in these respects
/// have the same style.
#[derive(Debug, PartialEq, Eq, Hash)]
struct SharedStyleKey {
    parent: WidgetId,
    tag: &'static str,
    classes: Vec<Cow<'static, str>>,
    pseudoclasses: PseudoClasses,
    /// Address of the `StyleComputer`: widgets of different types can have the same tag.
    computer: Option<usize>,
    is_container: bool,
    /// Bits of the scale of the widget, if it's a `Window`.
    window_scale: Option<u32>,
}

/// Styles calculated during one pass of the style calculation, for reusing them
/// for similar widgets (e.g. items of a list).
type SharedStyles = HashMap<SharedStyleKey, Styles>;

/// Result of processing a widget by the style calculation.
struct RestyleOutput {
    style: NodeStyle,
    /// Whether the children of the widget must be checked.
    descend: bool,
    /// Whether the styles of all descendants of the widget must be calculated again.
    force_descendants: bool,
}

/// Calculates the style of a widget if it's out of date. `parent` is the style of its parent
/// in the tree, which must be up to date.
///
/// The existing style is considered up to date if everything stored in it is still the same.
/// `force` skips this check. `sheets_changed` tells that results of parsing done
/// by the previous calculation cannot be reused.
///
/// Returns `None` if the style is up to date.
fn restyle(
    nodes: &HashMap<WidgetId, Node>,
    style_sheets: &StyleSheets,
    node: &Node,
    parent: Option<&NodeStyle>,
    force: bool,
    sheets_changed: bool,
    shared: &mut SharedStyles,
) -> Option<RestyleOutput> {
    let old = node.style.as_ref();
    let widget_style = widget_style(node);
    let own_pseudoclasses = own_pseudoclasses(node);
    let own_enabled = node.widget.common().is_enabled();
    let window_scale = node.widget.downcast_ref::<Window>().map(Window::scale);
    let parent_inherited = parent.map(|parent| &parent.styles.inherited);
    let parent_enabled = parent.is_none_or(|parent| parent.is_enabled);
    let old_widget_style = old.and_then(|old| old.widget_style.as_ref());
    let changed_classes: Vec<&str> = match (old_widget_style, widget_style) {
        (Some(old), Some(new)) => old.changed_classes(new).collect(),
        _ => Vec::new(),
    };
    let same_inline = match (old_widget_style, widget_style) {
        (Some(old), Some(new)) => old.has_same_inline(new),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    };

    if let Some(old) = old {
        if !force
            && changed_classes.is_empty()
            && same_inline
            && old.own_pseudoclasses == own_pseudoclasses
            && old.own_enabled == own_enabled
            && old.window_scale == window_scale
            && old.parent_enabled == parent_enabled
            && same_arc(old.parent_inherited.as_ref(), parent_inherited)
        {
            return None;
        }
    }

    let is_enabled = parent_enabled && own_enabled;
    let reusable_inline = old.filter(|_| same_inline && !sheets_changed);
    let inline = match (reusable_inline, widget_style) {
        (Some(old), _) => Arc::clone(&old.inline),
        (None, Some(widget_style)) => {
            // Declarations of the inline CSS are added last, so they take priority.
            let mut declarations = widget_style.declarations().to_vec();
            declarations.extend(style_sheets.parse_inline(widget_style.inline()));
            declarations.into()
        }
        (None, None) => Arc::default(),
    };

    let calculate = || {
        let element = NodeElement {
            nodes,
            node,
            is_enabled,
        };
        let cascade = Cascade::new(style_sheets, &element, &inline);
        let inherited = InheritedStyle::compute(parent_inherited, &cascade, window_scale);
        let input = StyleInput::new(&cascade, &inherited);
        let computed = node.style_computer.map(|computer| computer(&input));
        let item = Arc::new(ItemStyle::new(&input));
        let container = node
            .is_container
            .then(|| Arc::new(ContainerStyle::new(&input)));
        Styles {
            inherited,
            computed,
            item,
            container,
        }
    };
    let parent_id = node.parent().filter(|_| inline.is_empty());
    let mut styles = if let Some(parent_id) = parent_id {
        let key = SharedStyleKey {
            parent: parent_id,
            tag: node.tag,
            classes: widget_style.map_or_else(Vec::new, |properties| properties.classes().to_vec()),
            pseudoclasses: effective_pseudoclasses(own_pseudoclasses, is_enabled),
            computer: node.style_computer.map(|computer| computer as usize),
            is_container: node.is_container,
            window_scale: window_scale.map(f32::to_bits),
        };
        shared.entry(key).or_insert_with(calculate).clone()
    } else {
        calculate()
    };

    let mut descend = true;
    let mut force_descendants = force;
    if let Some(old) = old {
        // Keeping the previous value allows to see that nothing has changed
        // by comparing pointers.
        if *old.styles.inherited == *styles.inherited {
            styles.inherited = Arc::clone(&old.styles.inherited);
        }
        if let (Some(old), Some(new)) = (&old.styles.computed, &styles.computed) {
            if old.dyn_eq(&**new) {
                styles.computed = Some(Arc::clone(old));
            }
        }
        if *old.styles.item == *styles.item {
            styles.item = Arc::clone(&old.styles.item);
        }
        keep_equal(&old.styles.container, &mut styles.container);

        // Rules can apply to descendants depending on the classes
        // and pseudo-classes of this widget.
        let changed_pseudoclasses =
            old.pseudoclasses() ^ effective_pseudoclasses(own_pseudoclasses, is_enabled);
        if style_sheets
            .ancestor_pseudoclasses()
            .intersects(changed_pseudoclasses)
            || changed_classes
                .iter()
                .any(|class| style_sheets.has_ancestor_class(class))
        {
            force_descendants = true;
        }
        // Otherwise the children only depend on what they get from this widget directly.
        descend = force_descendants
            || old.is_enabled != is_enabled
            || !Arc::ptr_eq(&old.styles.inherited, &styles.inherited);
    }

    Some(RestyleOutput {
        style: NodeStyle {
            widget_style: widget_style.cloned(),
            inline,
            own_pseudoclasses,
            own_enabled,
            window_scale,
            parent_inherited: parent_inherited.cloned(),
            parent_enabled,
            is_enabled,
            styles,
        },
        descend,
        force_descendants,
    })
}

impl Tree {
    /// Brings the styles of all widgets up to date.
    ///
    /// This should be called after the tree is expanded, so that all widgets
    /// that are going to be displayed exist.
    ///
    /// Only the styles that can be affected by what has happened since the previous call
    /// are calculated: styles of new widgets, of widgets whose classes, inline style,
    /// pseudo-classes or enabled state have changed, and of their descendants
    /// if the change can affect them. After a stylesheet is added,
    /// all styles are calculated again.
    ///
    /// A widget whose style is calculated for the first time or has become different
    /// is notified (see `Widget::style_changed`).
    ///
    /// Returns the widgets that were checked: the widgets themselves or their styles
    /// could have changed.
    pub fn update_styles(&mut self, system: &mut System) -> Vec<WidgetId> {
        let mut checked = Vec::new();
        let sheets_changed = system.take_style_sheets_changed();
        let candidates = mem::take(&mut self.restyle_queue.candidates);
        let mut starts: Vec<(usize, WidgetId)> = if sheets_changed {
            vec![(0, self.root)]
        } else {
            candidates
                .into_iter()
                .filter_map(|id| Some((self.nodes.get(&id)?.depth, id)))
                .collect()
        };
        // A widget must be processed after its ancestors: its style depends on them.
        starts.sort_unstable();
        starts.dedup();

        let mut visited = HashSet::new();
        let mut shared = SharedStyles::new();
        for (_, start) in starts {
            // Contains widgets with a flag that forces the calculation.
            let mut stack = vec![(start, sheets_changed)];
            while let Some((id, force)) = stack.pop() {
                if !visited.insert(id) {
                    continue;
                }
                let Some(node) = self.nodes.get(&id) else {
                    continue;
                };
                let parent_style = node
                    .parent()
                    .and_then(|parent| self.nodes.get(&parent))
                    .and_then(|parent| parent.style.as_ref());
                let Some(restyled) = restyle(
                    &self.nodes,
                    system.style_sheets(),
                    node,
                    parent_style,
                    force,
                    sheets_changed,
                    &mut shared,
                ) else {
                    // The widget itself could have changed.
                    checked.push(id);
                    continue;
                };
                if restyled.descend {
                    let children = node.children.values();
                    stack.extend(children.map(|id| (*id, restyled.force_descendants)));
                }
                if let Some(hook) = &mut self.hooks.on_style {
                    hook(id);
                }
                let Some(node) = self.nodes.get_mut(&id) else {
                    continue;
                };
                let is_changed = node
                    .style
                    .as_ref()
                    .is_none_or(|old| !old.styles.ptr_eq(&restyled.style.styles));
                let old_styles = node.style.as_ref().map(|old| &old.styles);
                let layout_impact = restyled.style.styles.layout_impact(old_styles);
                let is_hidden = restyled.style.styles.inherited.is_hidden;
                let style = node.style.insert(restyled.style);
                if is_changed {
                    let styles = &style.styles;
                    let change = StyleChange::new(
                        &styles.inherited,
                        styles.computed.as_deref(),
                        &styles.item,
                        styles.container.as_deref(),
                    );
                    let event = Event::new(change, system, id);
                    if let Err(error) = node.widget.style_changed(event) {
                        warn!(%id, "`style_changed` handler failed: {error:#}");
                    }
                }
                match layout_impact {
                    LayoutImpact::None => {}
                    LayoutImpact::Content => self.mark_hints_dirty(id),
                    LayoutImpact::Structure => self.mark_layout_structure_dirty(id),
                }
                if is_hidden {
                    // A hidden widget is not in the layout.
                    self.clear_geometry(id);
                }
                // The widget could have been enabled, disabled, shown or hidden.
                checked.push(id);
            }
        }
        checked
    }

    fn node_style(&self, id: WidgetId) -> anyhow::Result<&NodeStyle> {
        self.node(id)?
            .style
            .as_ref()
            .with_context(|| format!("style of widget {id} is not calculated yet"))
    }

    /// Returns the style properties of the widget that propagate to its descendants.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    pub fn inherited_style(&self, id: WidgetId) -> anyhow::Result<&Arc<InheritedStyle>> {
        Ok(&self.node_style(id)?.styles.inherited)
    }

    /// Returns the style of the widget as an item of the layout.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    pub fn item_style(&self, id: WidgetId) -> anyhow::Result<&ItemStyle> {
        Ok(&self.node_style(id)?.styles.item)
    }

    /// Returns the style of the widget as a container of other widgets.
    ///
    /// Returns an error if the style of the widget has not been calculated yet
    /// or if the widget cannot contain other widgets.
    pub fn container_style(&self, id: WidgetId) -> anyhow::Result<&ContainerStyle> {
        let style = self.node_style(id)?;
        style
            .styles
            .container
            .as_deref()
            .with_context(|| format!("widget {id} cannot contain other widgets"))
    }

    /// Returns whether the mouse pointer has entered the widget and not left it:
    /// whether the widget has the `:hover` pseudo-class.
    pub fn is_hovered(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node(id)?.is_hovered)
    }

    /// Sets whether the widget has the `:hover` pseudo-class (see `is_hovered`).
    /// Returns `false` if there is no such widget.
    pub(in crate::declarative) fn set_hovered(&mut self, id: WidgetId, is_hovered: bool) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        node.is_hovered = is_hovered;
        self.restyle_queue.add(id);
        true
    }

    /// Returns whether the widget has the `:focus` pseudo-class: it has the keyboard focus
    /// of its window, or it's a key event delegate of the widget that has it.
    pub fn is_focused(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node(id)?.is_focused)
    }

    /// Sets whether the widget has the `:focus` pseudo-class (see `is_focused`).
    /// Returns `false` if there is no such widget.
    ///
    /// The style of the widget is not requested to be calculated again:
    /// that's done when the widget is notified.
    pub(in crate::declarative) fn set_focused(&mut self, id: WidgetId, is_focused: bool) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        node.is_focused = is_focused;
        true
    }

    /// Requests the style of the widget to be calculated again by `update_styles`.
    pub(in crate::declarative) fn queue_restyle(&mut self, id: WidgetId) {
        self.restyle_queue.add(id);
    }

    /// Returns `false` if the widget or any of its ancestors is explicitly disabled.
    /// A disabled widget has the `:disabled` pseudo-class.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    pub fn is_enabled(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node_style(id)?.is_enabled)
    }

    /// Returns the style of the widget that is specific to its type,
    /// e.g. `TextStyle` for a `Text`.
    ///
    /// Returns an error if the style of the widget has not been calculated yet
    /// or if the widget doesn't have a style of type `S`.
    pub fn style<S: ComputedStyle>(&self, id: WidgetId) -> anyhow::Result<&S> {
        let style = self.node_style(id)?;
        let computed = style
            .styles
            .computed
            .as_ref()
            .with_context(|| format!("widget {id} only has the inherited style"))?;
        computed
            .downcast_ref()
            .with_context(|| format!("style of widget {id} is not {}", type_name::<S>()))
    }

    /// Returns the style of the widget at the specified path. See `style`.
    pub fn style_at<S: ComputedStyle>(&self, path: &KeyPath) -> anyhow::Result<&S> {
        let id = self
            .find(path)
            .with_context(|| format!("no widget at {path}"))?;
        self.style(id)
    }
}
