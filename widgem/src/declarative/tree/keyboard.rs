//! Dispatch of keyboard events to widgets.
//!
//! See `WidgetWithKeyEvents`.

use {
    super::{Tree, WidgetId},
    crate::declarative::{event::Event, input::KeyboardInput, system::System},
    anyhow::{Context, bail},
    tracing::warn,
};

impl Tree {
    /// Dispatches a key press or release to the widget: calls its `keyboard_input` callback,
    /// then emits its `keyboard_input` event.
    ///
    /// The widget must be brought up to date with `expand` after that.
    /// An error of the callback is logged.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    pub fn keyboard_input(
        &mut self,
        system: &mut System,
        id: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<()> {
        let Some(node) = self.nodes.get_mut(&id) else {
            bail!("no widget {id}");
        };
        let widget = node
            .widget
            .as_widget_with_key_events_mut()
            .with_context(|| format!("widget {id} does not have keyboard events"))?;
        let result = widget.keyboard_input(Event::new(input, system));
        widget.key_events().keyboard_input.emit(input);
        // The widget can change its pseudo-classes.
        self.restyle_queue.add(id);
        if !node.is_container {
            // The widget can change its content.
            self.layout_queue.add_hints(id, &mut node.layout);
        }
        if let Err(error) = result {
            warn!(%id, "`keyboard_input` handler failed: {error:#}");
        }
        Ok(())
    }
}
