//! Output of `Render::render`.

use {
    crate::declarative::{children::Children, key::Key, widget::WidgetArc},
    std::sync::LazyLock,
};

#[cfg(test)]
mod tests;

/// Key of the child in a `RenderOutput` created from a single widget.
pub static SINGLE_CHILD_KEY: LazyLock<Key> = LazyLock::new(|| Key::from(0));

/// Widgets returned by `Render::render`, with unique keys.
///
/// All of them become direct children of the widget that was rendered,
/// ordered by key; the order in which they were added does not matter.
///
/// A single widget converts into an output that contains it
/// with the key `SINGLE_CHILD_KEY`: `Ok(widget.arc().into())`.
/// `Children` convert into an output that contains them with the same keys;
/// the conversion doesn't copy them.
///
/// This is not a widget: it only groups the widgets.
#[derive(Debug, Clone, Default)]
pub struct RenderOutput {
    children: Children,
}

impl RenderOutput {
    /// Creates an output without widgets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    /// The children, ordered by key.
    pub fn children(&self) -> &Children {
        &self.children
    }
}

impl From<WidgetArc> for RenderOutput {
    fn from(widget: WidgetArc) -> Self {
        let mut children = Children::new();
        // A new collection has no keys, so this cannot fail.
        let _ = children.add(&*SINGLE_CHILD_KEY, widget);
        Self { children }
    }
}

impl From<Children> for RenderOutput {
    fn from(children: Children) -> Self {
        Self { children }
    }
}
