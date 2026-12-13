//! Entry point: owns the persistent widget tree.

use crate::declarative::{tree::Tree, widget::Widget};

#[cfg(test)]
mod tests;

/// An application: the root widget and everything rendered from it.
#[derive(Debug)]
pub struct App {
    tree: Tree,
}

impl App {
    /// Creates an application with the specified root widget and expands the widget tree.
    pub fn new(root: impl Widget) -> anyhow::Result<Self> {
        let mut tree = Tree::new(root.boxed());
        let root = tree.root();
        tree.expand(root)?;
        Ok(Self { tree })
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }
}
