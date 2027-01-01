//! Output of `Build::build`.

use crate::{children::Children, key::Key, widget::WidgetArc};

#[cfg(test)]
mod tests;

/// Widgets returned by `Build::build`, with unique keys.
///
/// All of them become direct children of the widget that was built,
/// ordered by sorting key (see `Widget::with_sorting_key`) and then by key.
/// A widget without a key (see `Widget::with_key`) gets an auto key,
/// so the widgets without a key are in the order in which they were added
/// and go before the widgets with a key (see `Children`).
///
/// A single widget converts into an output that contains it:
/// `Ok(widget.arc().into())`.
/// `Children` convert into an output that contains them with the same keys;
/// the conversion doesn't copy them.
///
/// This is not a widget: it only groups the widgets.
#[derive(Debug, Clone, Default)]
pub struct BuildOutput {
    children: Children,
}

impl BuildOutput {
    /// Creates an output without widgets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child with the key of `widget`, or with the next auto key
    /// if it has no key (see `Widget::with_key`).
    /// Returns an error if a child with this key already exists.
    pub fn with_child(mut self, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(widget)?;
        Ok(self)
    }

    /// Adds a child with the specified key. Returns an error if a child
    /// with this key already exists. The key of `widget` has no effect
    /// (see `Children::add_with_key`).
    pub(crate) fn with_key_child(
        mut self,
        key: impl Into<Key>,
        widget: WidgetArc,
    ) -> anyhow::Result<Self> {
        self.children.add_with_key(key, widget)?;
        Ok(self)
    }

    /// The children, in their order (see `Children`).
    pub(crate) fn children(&self) -> &Children {
        &self.children
    }
}

impl From<WidgetArc> for BuildOutput {
    fn from(widget: WidgetArc) -> Self {
        let mut children = Children::new();
        // A new collection has no keys, so this cannot fail.
        let _ = children.add(widget);
        Self { children }
    }
}

impl From<Children> for BuildOutput {
    fn from(children: Children) -> Self {
        Self { children }
    }
}
