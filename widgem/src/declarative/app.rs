//! Entry point: owns the persistent widget tree and runs the event loop.

use {
    crate::declarative::{
        event::{DEFAULT_EVENT_QUEUE_CAPACITY, EventQueueReceiver, event_queue},
        input::{KeyboardInput, MouseInput},
        key::KeyPath,
        tree::Tree,
        tree::WidgetId,
        widget::Widget,
    },
    anyhow::Context,
};

#[cfg(test)]
mod tests;

/// An application: the root widget and everything rendered from it.
#[derive(Debug)]
pub struct App {
    tree: Tree,
    /// Pending event handler calls for the widgets of the tree.
    event_receiver: EventQueueReceiver,
}

impl App {
    /// Creates an application with the specified root widget and expands the widget tree.
    pub fn new(root: impl Widget) -> anyhow::Result<Self> {
        let (sender, event_receiver) = event_queue(DEFAULT_EVENT_QUEUE_CAPACITY);
        let mut tree = Tree::new(root.boxed(), sender);
        let root = tree.root();
        tree.expand(root)?;
        tree.update_styles();
        Ok(Self {
            tree,
            event_receiver,
        })
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Emits the `mouse_input` event of the atomic widget at `path` and processes all events.
    ///
    /// Returns an error if there is no such widget or it does not have mouse events.
    pub fn mouse_input(&mut self, path: &KeyPath, input: MouseInput) -> anyhow::Result<()> {
        let id = self.find(path)?;
        let events = self
            .tree
            .widget(id)?
            .mouse_events()
            .with_context(|| format!("widget at {path} does not have mouse events"))?;
        events.mouse_input.emit(input);
        self.process_events()
    }

    /// Emits the `keyboard_input` event of the atomic widget at `path` and processes all events.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    pub fn keyboard_input(&mut self, path: &KeyPath, input: KeyboardInput) -> anyhow::Result<()> {
        let id = self.find(path)?;
        let events = self
            .tree
            .widget(id)?
            .key_events()
            .with_context(|| format!("widget at {path} does not have keyboard events"))?;
        events.keyboard_input.emit(input);
        self.process_events()
    }

    /// Calls the handlers of all pending events, including the events emitted by the handlers,
    /// then brings the tree up to date with the widgets that have handled an event
    /// and calculates the styles.
    pub fn process_events(&mut self) -> anyhow::Result<()> {
        let result = self.handle_events_and_expand_changed();
        // Whatever was expanded successfully must be styled.
        self.tree.update_styles();
        result
    }

    fn handle_events_and_expand_changed(&mut self) -> anyhow::Result<()> {
        loop {
            let mut changed = Vec::new();
            while let Some(call) = self.event_receiver.pop() {
                changed.extend(self.tree.handle_event(call));
            }
            if changed.is_empty() {
                return Ok(());
            }
            self.tree.expand_many(changed)?;
        }
    }

    fn find(&self, path: &KeyPath) -> anyhow::Result<WidgetId> {
        self.tree
            .find(path)
            .with_context(|| format!("no widget at {path}"))
    }
}
