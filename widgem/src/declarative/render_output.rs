//! Output of `Render::render`.

use {
    crate::declarative::{key::Key, widget::WidgetArc},
    anyhow::bail,
    std::collections::{BTreeMap, btree_map},
};

#[cfg(test)]
mod tests;

/// Key of the child in a `RenderOutput` created from a single widget.
pub const SINGLE_CHILD_KEY: &str = "0";

/// Widgets returned by `Render::render`, with unique keys.
///
/// All of them become direct children of the widget that was rendered,
/// ordered by key; the order in which they were added does not matter.
///
/// A single widget converts into an output that contains it
/// with the key `SINGLE_CHILD_KEY`: `Ok(widget.arc().into())`.
///
/// This is not a widget: it only groups the widgets.
#[derive(Debug, Clone, Default)]
pub struct RenderOutput {
    children: BTreeMap<Key, WidgetArc>,
}

impl RenderOutput {
    /// Creates an output without widgets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        match self.children.entry(key.into()) {
            btree_map::Entry::Occupied(entry) => {
                bail!("duplicate child key {:?}", entry.key().as_str())
            }
            btree_map::Entry::Vacant(entry) => {
                entry.insert(widget);
            }
        }
        Ok(self)
    }

    /// The children, ordered by key.
    pub fn children(&self) -> &BTreeMap<Key, WidgetArc> {
        &self.children
    }
}

impl From<WidgetArc> for RenderOutput {
    fn from(widget: WidgetArc) -> Self {
        Self {
            children: BTreeMap::from([(Key::new(SINGLE_CHILD_KEY), widget)]),
        }
    }
}
