//! Output of `Build::build`.

use {
    crate::{children::Children, key::Key, widget::WidgetArc},
    std::sync::LazyLock,
};

#[cfg(test)]
mod tests;

/// Key of the child in a `BuildOutput` created from a single widget.
pub(crate) static SINGLE_CHILD_KEY: LazyLock<Key> = LazyLock::new(|| Key::from(0));

/// Widgets returned by `Build::build`, with unique keys.
///
/// All of them become direct children of the widget that was built,
/// ordered by sorting key (see `Widget::with_sorting_key`) and then by key;
/// the order in which they were added does not matter.
///
/// A single widget converts into an output that contains it
/// with the key `SINGLE_CHILD_KEY`: `Ok(widget.arc().into())`.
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

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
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
        let _ = children.add(&*SINGLE_CHILD_KEY, widget);
        Self { children }
    }
}

impl From<Children> for BuildOutput {
    fn from(children: Children) -> Self {
        Self { children }
    }
}
