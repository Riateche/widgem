//! Calculation of styles of the widgets of a tree.

use {
    super::{Node, Tree, WidgetId},
    crate::declarative::{
        key::KeyPath,
        style::{
            ComputedStyle, InheritedStyle, PseudoClasses, StyleInput,
            cascade::Cascade,
            selector::Element,
            sheet::{StyleSheet, StyleSheets},
        },
        widgets::WidgetVec,
    },
    anyhow::Context,
    std::{any::type_name, collections::HashMap, sync::Arc},
};

#[cfg(test)]
mod tests;

/// Calculated style-related state of a widget.
#[derive(Debug, Clone)]
pub(super) struct NodeStyle {
    /// `false` if the widget or any of its ancestors is explicitly disabled.
    is_enabled: bool,
    inherited: Arc<InheritedStyle>,
    /// Style created by the `StyleComputer` of the widget, if it has one.
    computed: Option<Arc<dyn ComputedStyle>>,
}

/// A widget of a tree as a subject of selectors.
///
/// `WidgetVec` is transparent: selectors see its children as children of its parent.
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

    fn has_class(&self, class: &str) -> bool {
        self.node
            .widget
            .style_properties()
            .is_some_and(|properties| properties.has_class(class))
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        // A widget can only report the pseudo-classes that are not determined by the system.
        let mut pseudoclasses = self.node.widget.pseudoclasses() & PseudoClasses::ACTIVE;
        if !self.is_enabled {
            pseudoclasses |= PseudoClasses::DISABLED;
        }
        pseudoclasses
    }

    fn parent(&self) -> Option<Self> {
        let mut node = self.node;
        loop {
            let (parent_id, _) = node.parent.as_ref()?;
            node = self.nodes.get(parent_id)?;
            if !node.widget.is::<WidgetVec>() {
                // Ancestors are always processed before descendants.
                let is_enabled = node.style.as_ref().is_none_or(|style| style.is_enabled);
                return Some(Self {
                    nodes: self.nodes,
                    node,
                    is_enabled,
                });
            }
        }
    }
}

/// Calculates the style of a widget. `parent` is the style of its parent in the tree.
fn compute_style(
    nodes: &HashMap<WidgetId, Node>,
    style_sheets: &StyleSheets,
    node: &Node,
    parent: Option<&NodeStyle>,
) -> NodeStyle {
    let is_enabled =
        parent.is_none_or(|parent| parent.is_enabled) && node.widget.common().is_enabled();
    if let Some(parent) = parent {
        if node.widget.is::<WidgetVec>() {
            return NodeStyle {
                is_enabled,
                inherited: Arc::clone(&parent.inherited),
                computed: None,
            };
        }
    }
    let inline = match node.widget.style_properties() {
        Some(properties) => style_sheets.parse_inline(properties.inline()),
        None => Vec::new(),
    };
    let element = NodeElement {
        nodes,
        node,
        is_enabled,
    };
    let cascade = Cascade::new(style_sheets.rules(), &element, &inline);
    let inherited = InheritedStyle::compute(parent.map(|parent| &parent.inherited), &cascade);
    let computed = node
        .style_computer
        .map(|computer| computer(&StyleInput::new(&cascade, &inherited)));
    NodeStyle {
        is_enabled,
        inherited,
        computed,
    }
}

impl Tree {
    /// Adds a stylesheet that takes priority over all previously added stylesheets.
    ///
    /// The styles of the widgets are not changed until `update_styles` is called.
    pub fn add_style_sheet(&mut self, sheet: Arc<StyleSheet>) {
        self.style_sheets.add(sheet);
    }

    /// Calculates the styles of all widgets.
    ///
    /// This should be called after the tree is expanded, so that all widgets
    /// that are going to be displayed exist.
    pub fn update_styles(&mut self) {
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let parent_style = node
                .parent()
                .and_then(|parent| self.nodes.get(&parent))
                .and_then(|parent| parent.style.as_ref());
            let style = compute_style(&self.nodes, &self.style_sheets, node, parent_style);
            stack.extend(node.rendered());
            stack.extend(node.children().values());
            if let Some(node) = self.nodes.get_mut(&id) {
                node.style = Some(style);
            }
        }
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
        Ok(&self.node_style(id)?.inherited)
    }

    /// Returns `false` if the widget or any of its ancestors is explicitly disabled.
    /// A disabled widget has the `:disabled` pseudo-class.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    pub fn is_enabled(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node_style(id)?.is_enabled)
    }

    /// Returns the style of the widget that is specific to its type,
    /// e.g. `LayoutStyle` for a `Layout`.
    ///
    /// Returns an error if the style of the widget has not been calculated yet
    /// or if the widget doesn't have a style of type `S`.
    pub fn style<S: ComputedStyle>(&self, id: WidgetId) -> anyhow::Result<&S> {
        let style = self.node_style(id)?;
        let computed = style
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
