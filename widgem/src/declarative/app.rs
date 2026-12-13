//! Entry point: owns the persistent widget tree.

use crate::declarative::{
    event::{event_queue, EventQueueReceiver, DEFAULT_EVENT_QUEUE_CAPACITY},
    tree::Tree,
    widget::Widget,
};

#[cfg(test)]
mod tests;

/// An application: the root widget and everything rendered from it.
#[derive(Debug)]
pub struct App {
    tree: Tree,
    /// Pending event handler calls for the widgets of the tree.
    #[expect(dead_code, reason = "will be used by the event loop")]
    event_receiver: EventQueueReceiver,
}

impl App {
    /// Creates an application with the specified root widget and expands the widget tree.
    pub fn new(root: impl Widget) -> anyhow::Result<Self> {
        let (sender, event_receiver) = event_queue(DEFAULT_EVENT_QUEUE_CAPACITY);
        let mut tree = Tree::new(root.boxed(), sender);
        let root = tree.root();
        tree.expand(root)?;
        Ok(Self {
            tree,
            event_receiver,
        })
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }
}
