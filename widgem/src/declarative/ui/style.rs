//! Calculation of styles of the widgets of a tree.

use {
    crate::declarative::{
        event::Event,
        style::{
            ComputedStyle, ContainerStyle, ImageStyle, InheritedStyle, ItemStyle, PseudoClasses,
            Style, StyleChange, StyleComputer, StyleInput, StyleUrl, cascade::Cascade,
            declaration::Declaration, selector::Element, sheet::StyleSheets,
        },
        system::System,
        tree::{Change, Node, Tree, WidgetId},
        widget::UpdateFlags,
        widgets::Window,
    },
    anyhow::Context,
    std::{
        any::type_name,
        borrow::Cow,
        collections::{HashMap, HashSet},
        fmt, mem,
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

type Hook = Box<dyn FnMut(WidgetId) + Send>;

/// Styles of all widgets of a tree.
#[derive(Default)]
pub(super) struct Styles {
    /// Style-related state of each widget of the tree.
    entries: HashMap<WidgetId, StyleEntry>,
    /// Widgets whose styles may be out of date: they were created or could have been
    /// changed since the last calculation. Can contain duplicates and widgets
    /// that no longer exist.
    candidates: Vec<WidgetId>,
    /// See `Ui::on_style`.
    on_style: Option<Hook>,
}

impl fmt::Debug for Styles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Styles")
            .field("entries", &self.entries)
            .field("candidates", &self.candidates)
            .field("on_style", &self.on_style.is_some())
            .finish()
    }
}

/// Style-related state of a widget.
#[derive(Debug)]
struct StyleEntry {
    /// The name of the widget for selectors (see `Widget::tag`).
    tag: &'static str,
    /// The function that creates the style that is specific to the type of the widget.
    computer: Option<StyleComputer>,
    /// Whether the widget can contain other widgets (the widgets it builds),
    /// so it has a `ContainerStyle`: it doesn't have content of its own
    /// (see `WidgetWithSizeHint`).
    is_container: bool,
    /// The pseudo-classes of the widget that are determined by the system:
    ///
    /// - `:hover` if the mouse pointer has entered the widget and not left it.
    /// - `:focus` if the widget has the keyboard focus of its window
    ///   or is a key event delegate of the widget that has it.
    system_pseudoclasses: PseudoClasses,
    /// Result of the last style calculation. `None` if the widget is new.
    style: Option<WidgetStyles>,
}

/// Calculated style-related state of a widget, together with everything
/// it was calculated from (except the stylesheets and the ancestors used by selectors).
#[derive(Debug, Clone)]
struct WidgetStyles {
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
    styles: StyleSet,
}

/// Styles of a widget.
#[derive(Debug, Clone)]
struct StyleSet {
    inherited: Arc<InheritedStyle>,
    /// Style created by the `StyleComputer` of the widget, if it has one.
    computed: Option<Arc<dyn ComputedStyle>>,
    /// Style of the widget as an item of the layout.
    item: Arc<ItemStyle>,
    /// Style of the widget as a container. `None` if the widget cannot contain
    /// other widgets.
    container: Option<Arc<ContainerStyle>>,
}

impl StyleSet {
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
pub(super) enum LayoutImpact {
    /// The styles that the layout uses are the same.
    None,
    /// The widget can contain other widgets, and its font size, line height or scale
    /// has changed. It's only important for a widget that takes part in arranging
    /// the widgets it contains (see `WidgetWithLayout`).
    Inherited,
    /// The size of the content of the widget could have changed.
    Content,
    /// The widget could have changed as an item of the layout or as a container,
    /// or it has been shown or hidden.
    Structure,
}

/// A widget that `Styles::update` has checked: the widget itself or its style
/// could have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StyleUpdate {
    pub id: WidgetId,
    pub layout_impact: LayoutImpact,
    /// Whether the style of the widget was calculated and the widget is hidden.
    pub is_hidden: bool,
}

impl StyleSet {
    /// The image specified by the style of an `Image`, if there is one.
    fn image_content(&self) -> Option<&StyleUrl> {
        let style = self.computed.as_ref()?.downcast_ref::<ImageStyle>()?;
        style.content.as_ref()
    }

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
        let affects_content_size = !Arc::ptr_eq(&self.inherited, &old.inherited)
            && self.inherited.affects_content_size(&old.inherited);
        match (&self.container, &old.container) {
            (Some(container), Some(old_container)) => {
                // A change of how the widget is painted is not important.
                if !Arc::ptr_eq(container, old_container) && container.affects_layout(old_container)
                {
                    return LayoutImpact::Structure;
                }
                if affects_content_size {
                    return LayoutImpact::Inherited;
                }
            }
            (None, None) => {
                if affects_content_size || self.image_content() != old.image_content() {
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

impl WidgetStyles {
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
fn own_pseudoclasses(node: &Node, entry: &StyleEntry) -> PseudoClasses {
    let reported = node.widget().pseudoclasses() & PseudoClasses::ACTIVE;
    reported | entry.system_pseudoclasses
}

/// Returns the classes, the individually set properties and the inline style
/// of the widget, if it can be styled.
fn widget_style(node: &Node) -> Option<&Style> {
    let widget = node.widget().as_widget_with_style()?;
    Some(widget.as_ref())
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
    tree: &'a Tree,
    entries: &'a HashMap<WidgetId, StyleEntry>,
    node: &'a Node,
    entry: &'a StyleEntry,
    /// Whether the widget is enabled, taking its ancestors into account.
    is_enabled: bool,
}

impl Element for NodeElement<'_> {
    fn tag(&self) -> &str {
        self.entry.tag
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
        effective_pseudoclasses(own_pseudoclasses(self.node, self.entry), self.is_enabled)
    }

    fn parent(&self) -> Option<Self> {
        let node = self.tree.get(self.node.parent()?)?;
        let entry = self.entries.get(&node.id())?;
        // Ancestors are always processed before descendants.
        let is_enabled = entry.style.as_ref().is_none_or(|style| style.is_enabled);
        Some(Self {
            tree: self.tree,
            entries: self.entries,
            node,
            entry,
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
type SharedStyles = HashMap<SharedStyleKey, StyleSet>;

/// Result of processing a widget by the style calculation.
struct RestyleOutput {
    style: WidgetStyles,
    /// Whether the children of the widget must be checked.
    descend: bool,
    /// Whether the styles of all descendants of the widget must be calculated again.
    force_descendants: bool,
}

/// Calculates the style of a widget if it's out of date. `entry` is the state
/// of the widget, `entries` are the states of all widgets, and `parent` is the style
/// of its parent in the tree, which must be up to date.
///
/// The existing style is considered up to date if everything stored in it is still the same.
/// `force` skips this check. `sheets_changed` tells that results of parsing done
/// by the previous calculation cannot be reused.
///
/// Returns `None` if the style is up to date.
#[allow(clippy::too_many_arguments)]
fn restyle(
    tree: &Tree,
    entries: &HashMap<WidgetId, StyleEntry>,
    style_sheets: &StyleSheets,
    node: &Node,
    entry: &StyleEntry,
    parent: Option<&WidgetStyles>,
    force: bool,
    sheets_changed: bool,
    shared: &mut SharedStyles,
) -> Option<RestyleOutput> {
    let old = entry.style.as_ref();
    let widget_style = widget_style(node);
    let own_pseudoclasses = own_pseudoclasses(node, entry);
    let own_enabled = node.widget().common().is_enabled();
    let window_scale = node.widget().downcast_ref::<Window>().map(Window::scale);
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
            tree,
            entries,
            node,
            entry,
            is_enabled,
        };
        let cascade = Cascade::new(style_sheets, &element, &inline);
        let inherited = InheritedStyle::compute(parent_inherited, &cascade, window_scale);
        let input = StyleInput::new(&cascade, &inherited);
        let computed = entry.computer.map(|computer| computer(&input));
        let item = Arc::new(ItemStyle::new(&input));
        let container = entry
            .is_container
            .then(|| Arc::new(ContainerStyle::new(&input)));
        StyleSet {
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
            tag: entry.tag,
            classes: widget_style.map_or_else(Vec::new, |properties| properties.classes().to_vec()),
            pseudoclasses: effective_pseudoclasses(own_pseudoclasses, is_enabled),
            computer: entry.computer.map(|computer| computer as usize),
            is_container: entry.is_container,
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
        style: WidgetStyles {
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

impl Styles {
    /// See `Ui::on_style`.
    pub(super) fn on_style(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.on_style = Some(Box::new(hook));
    }

    /// Brings the state of the widgets up to date with what has happened in the tree.
    pub(super) fn apply_changes(&mut self, tree: &Tree, changes: &[Change]) {
        for change in changes {
            match change {
                Change::Added {
                    id, is_container, ..
                } => {
                    if let Some(node) = tree.get(*id) {
                        let entry = StyleEntry {
                            tag: node.widget().tag(),
                            computer: node.widget().style_computer(),
                            is_container: *is_container,
                            system_pseudoclasses: PseudoClasses::empty(),
                            style: None,
                        };
                        self.entries.insert(*id, entry);
                        self.candidates.push(*id);
                    }
                }
                Change::Modified { id, flags } => {
                    if flags.contains(UpdateFlags::style_modified) {
                        self.candidates.push(*id);
                    }
                }
                Change::Removed { id, .. } => {
                    self.entries.remove(id);
                }
            }
        }
    }

    /// Requests the style of the widget to be calculated again by `update`.
    pub(super) fn queue(&mut self, id: WidgetId) {
        self.candidates.push(id);
    }

    /// See `Ui::update_styles`.
    ///
    /// Returns the widgets that were checked, with what the layout has to do about them.
    /// The widgets are only notified of their styles: the tree is not changed.
    pub(super) fn update(&mut self, tree: &mut Tree, system: &mut System) -> Vec<StyleUpdate> {
        let mut checked = Vec::new();
        let sheets_changed = system.take_style_sheets_changed();
        let candidates = mem::take(&mut self.candidates);
        let mut starts: Vec<(usize, WidgetId)> = if sheets_changed {
            vec![(0, tree.root())]
        } else {
            candidates
                .into_iter()
                .filter_map(|id| Some((tree.get(id)?.depth(), id)))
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
                let Some(node) = tree.get(id) else {
                    continue;
                };
                let Some(entry) = self.entries.get(&id) else {
                    continue;
                };
                let parent_style = node
                    .parent()
                    .and_then(|parent| self.entries.get(&parent))
                    .and_then(|parent| parent.style.as_ref());
                let Some(restyled) = restyle(
                    tree,
                    &self.entries,
                    system.style_sheets(),
                    node,
                    entry,
                    parent_style,
                    force,
                    sheets_changed,
                    &mut shared,
                ) else {
                    // The widget itself could have changed.
                    checked.push(StyleUpdate {
                        id,
                        layout_impact: LayoutImpact::None,
                        is_hidden: false,
                    });
                    continue;
                };
                if restyled.descend {
                    let children = node.children().values();
                    stack.extend(children.map(|id| (*id, restyled.force_descendants)));
                }
                if let Some(hook) = &mut self.on_style {
                    hook(id);
                }
                let Some(entry) = self.entries.get_mut(&id) else {
                    continue;
                };
                let is_changed = entry
                    .style
                    .as_ref()
                    .is_none_or(|old| !old.styles.ptr_eq(&restyled.style.styles));
                let old_styles = entry.style.as_ref().map(|old| &old.styles);
                let layout_impact = restyled.style.styles.layout_impact(old_styles);
                let is_hidden = restyled.style.styles.inherited.is_hidden;
                let style = entry.style.insert(restyled.style);
                if is_changed {
                    let styles = &style.styles;
                    let change = StyleChange::new(
                        &styles.inherited,
                        styles.computed.as_deref(),
                        &styles.item,
                        styles.container.as_deref(),
                    );
                    // The handler can change the widget, but that is not recorded
                    // as a change of the widget: the layout learns what it needs
                    // from `layout_impact`, and the widget is not built again.
                    // TODO: make it stricter.
                    if let Some(widget) = tree.widget_mut_untracked(id) {
                        let event = Event::new(change, system, id);
                        if let Err(error) = widget.style_changed(event) {
                            warn!(%id, "`style_changed` handler failed: {error:#}");
                        }
                    }
                }
                // The widget could have been enabled, disabled, shown or hidden.
                checked.push(StyleUpdate {
                    id,
                    layout_impact,
                    is_hidden,
                });
            }
        }
        checked
    }

    fn widget_styles(&self, id: WidgetId) -> anyhow::Result<&WidgetStyles> {
        let entry = self.entries.get(&id);
        entry
            .and_then(|entry| entry.style.as_ref())
            .with_context(|| format!("style of widget {id} is not calculated yet"))
    }

    /// See `Ui::inherited_style`.
    pub(super) fn inherited(&self, id: WidgetId) -> anyhow::Result<&Arc<InheritedStyle>> {
        Ok(&self.widget_styles(id)?.styles.inherited)
    }

    /// See `Ui::item_style`.
    pub(super) fn item(&self, id: WidgetId) -> anyhow::Result<&ItemStyle> {
        Ok(&self.widget_styles(id)?.styles.item)
    }

    /// See `Ui::container_style`.
    pub(super) fn container(&self, id: WidgetId) -> anyhow::Result<&ContainerStyle> {
        let style = self.widget_styles(id)?;
        style
            .styles
            .container
            .as_deref()
            .with_context(|| format!("widget {id} cannot contain other widgets"))
    }

    /// See `Ui::style`.
    pub(super) fn computed<S: ComputedStyle>(&self, id: WidgetId) -> anyhow::Result<&S> {
        let style = self.widget_styles(id)?;
        let computed = style
            .styles
            .computed
            .as_ref()
            .with_context(|| format!("widget {id} only has the inherited style"))?;
        computed
            .downcast_ref()
            .with_context(|| format!("style of widget {id} is not {}", type_name::<S>()))
    }

    /// See `Ui::is_enabled`.
    pub(super) fn is_enabled(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.widget_styles(id)?.is_enabled)
    }

    /// Returns whether the widget has all of the pseudo-classes that are determined
    /// by the system. `false` if there is no such widget.
    fn has_system_pseudoclasses(&self, id: WidgetId, pseudoclasses: PseudoClasses) -> bool {
        let entry = self.entries.get(&id);
        entry.is_some_and(|entry| entry.system_pseudoclasses.contains(pseudoclasses))
    }

    /// See `Ui::is_hovered`. `false` if there is no such widget.
    pub(super) fn is_hovered(&self, id: WidgetId) -> bool {
        self.has_system_pseudoclasses(id, PseudoClasses::HOVER)
    }

    /// See `Ui::is_focused`. `false` if there is no such widget.
    pub(super) fn is_focused(&self, id: WidgetId) -> bool {
        self.has_system_pseudoclasses(id, PseudoClasses::FOCUS)
    }

    /// Sets whether the widget has the `:hover` pseudo-class (see `Ui::is_hovered`)
    /// and requests its style to be calculated again.
    /// Returns `false` if there is no such widget.
    pub(super) fn set_hovered(&mut self, id: WidgetId, is_hovered: bool) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        entry
            .system_pseudoclasses
            .set(PseudoClasses::HOVER, is_hovered);
        self.candidates.push(id);
        true
    }

    /// Sets whether the widget has the `:focus` pseudo-class (see `Ui::is_focused`).
    /// Returns `false` if there is no such widget.
    ///
    /// The style of the widget is not requested to be calculated again:
    /// that's done when the widget is notified.
    pub(super) fn set_focused(&mut self, id: WidgetId, is_focused: bool) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        entry
            .system_pseudoclasses
            .set(PseudoClasses::FOCUS, is_focused);
        true
    }
}
