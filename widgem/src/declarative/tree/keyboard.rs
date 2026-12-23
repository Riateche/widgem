//! Dispatch of keyboard events to widgets.
//!
//! See `WidgetWithKeyEvents`.

use {
    super::{Tree, WidgetId},
    crate::declarative::{
        event::Event,
        input::{InputMethodEvent, KeyboardInput, WidgetWithKeyEvents},
        system::System,
    },
    anyhow::bail,
    tracing::warn,
};

#[cfg(test)]
mod tests;

impl Tree {
    /// Dispatches a key press or release to the widget: calls its `keyboard_input` callback,
    /// then emits its `keyboard_input` event. If the callback doesn't consume the event,
    /// the same is done for the key event delegate of the widget, then for the delegate
    /// of the delegate, and so on.
    ///
    /// Returns whether the event was consumed, and the widgets that have received it:
    /// they must be brought up to date with `expand_many`.
    /// An error of a callback is logged, and the event is considered not consumed by it.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    pub fn keyboard_input(
        &mut self,
        system: &mut System,
        id: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        let Some(node) = self.nodes.get(&id) else {
            bail!("no widget {id}");
        };
        if node.widget.as_widget_with_key_events().is_none() {
            bail!("widget {id} does not have keyboard events");
        }
        Ok(
            self.dispatch_to_delegates(system, id, "keyboard_input", |widget, system, id| {
                let result = widget.keyboard_input(Event::new(input.clone(), system, id));
                widget.key_events().keyboard_input.emit(input.clone());
                result
            }),
        )
    }

    /// Dispatches an input method event to the widget: calls its `input_method_event`
    /// callback, then emits its `input_method_event` event. If the callback doesn't
    /// consume the event, the same is done for its key event delegates
    /// (see `keyboard_input`).
    ///
    /// Returns whether the event was consumed, and the widgets that have received it:
    /// they must be brought up to date with `expand_many`.
    /// An error of a callback is logged, and the event is considered not consumed by it.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    pub fn input_method_event(
        &mut self,
        system: &mut System,
        id: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        let Some(node) = self.nodes.get(&id) else {
            bail!("no widget {id}");
        };
        if node.widget.as_widget_with_key_events().is_none() {
            bail!("widget {id} does not have keyboard events");
        }
        Ok(
            self.dispatch_to_delegates(system, id, "input_method_event", |widget, system, id| {
                let result = widget.input_method_event(Event::new(event.clone(), system, id));
                widget.key_events().input_method_event.emit(event.clone());
                result
            }),
        )
    }

    /// Calls `handler` with the widget, then with its key event delegate,
    /// then with the delegate of the delegate, and so on, until the handler returns `true`
    /// (the event is consumed). `name` is the name of the callback for the log.
    ///
    /// Returns whether the event was consumed, and the widgets that the handler
    /// was called with.
    fn dispatch_to_delegates(
        &mut self,
        system: &mut System,
        id: WidgetId,
        name: &str,
        mut handler: impl FnMut(
            &mut dyn WidgetWithKeyEvents,
            &mut System,
            WidgetId,
        ) -> anyhow::Result<bool>,
    ) -> (bool, Vec<WidgetId>) {
        let mut touched = Vec::new();
        let mut target = Some(id);
        while let Some(id) = target {
            let is_consumed = self.call_key_handler(system, id, &mut touched, name, &mut handler);
            if is_consumed {
                return (true, touched);
            }
            target = self.key_event_delegate(id);
        }
        (false, touched)
    }

    /// Returns the descendant of the widget that receives the keyboard events
    /// that the widget doesn't consume (see `WidgetWithKeyEvents::key_event_delegate`).
    ///
    /// Returns `None` and logs a warning if the widget names a delegate, but the path
    /// is empty, there is no widget at that path relative to the widget, or that widget
    /// doesn't have keyboard events.
    pub(super) fn key_event_delegate(&self, id: WidgetId) -> Option<WidgetId> {
        let node = self.nodes.get(&id)?;
        let path = node
            .widget
            .as_widget_with_key_events()?
            .key_event_delegate()?;
        if path.is_root() {
            warn!(%id, "key event delegate of the widget is the widget itself");
            return None;
        }
        let mut delegate_node = node;
        for key in path.keys() {
            let child = delegate_node
                .child(key)
                .and_then(|child| self.nodes.get(&child));
            let Some(child) = child else {
                warn!(%id, "key event delegate `{path}` is not a descendant of the widget");
                return None;
            };
            delegate_node = child;
        }
        if delegate_node.widget.as_widget_with_key_events().is_none() {
            warn!(%id, "key event delegate `{path}` does not have keyboard events");
            return None;
        }
        Some(delegate_node.id)
    }

    /// Calls `handler` with the widget, which must have keyboard events,
    /// and returns its result. The widget is added to `touched`.
    ///
    /// If the handler fails, the error is logged and the default value is returned.
    /// `name` is the name of the callback for the log.
    pub(super) fn call_key_handler<R: Default>(
        &mut self,
        system: &mut System,
        id: WidgetId,
        touched: &mut Vec<WidgetId>,
        name: &str,
        handler: impl FnOnce(&mut dyn WidgetWithKeyEvents, &mut System, WidgetId) -> anyhow::Result<R>,
    ) -> R {
        let Some(node) = self.nodes.get_mut(&id) else {
            return R::default();
        };
        let Some(widget) = node.widget.as_widget_with_key_events_mut() else {
            return R::default();
        };
        let result = handler(widget, system, id);
        if system.take_ime_preedit_cancelled() {
            if let Some(window) = node.layout.window {
                self.ime_reset_requests.insert(window);
            }
        }
        // The widget can change its pseudo-classes.
        self.restyle_queue.add(id);
        if !node.is_container {
            // The widget can change its content.
            self.layout_queue.add_hints(id, &mut node.layout);
        }
        touched.push(id);
        match result {
            Ok(value) => value,
            Err(error) => {
                warn!(%id, "`{name}` handler failed: {error:#}");
                R::default()
            }
        }
    }
}
