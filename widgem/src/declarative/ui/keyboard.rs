//! Dispatch of keyboard events to widgets.
//!
//! See `WidgetWithKeyEvents`.

use {
    crate::declarative::{
        event::Event,
        input::{InputMethodEvent, KeyboardInput, WidgetWithKeyEvents},
        system::System,
        tree::{Tree, WidgetId},
        ui::dispatch::{InputContext, call_input_handler},
    },
    anyhow::bail,
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// See `Ui::keyboard_input`. Returns whether the event was consumed.
pub(super) fn keyboard_input(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    input: KeyboardInput,
) -> anyhow::Result<bool> {
    check_target(cx.tree, id)?;
    Ok(dispatch_to_delegates(
        cx,
        id,
        "keyboard_input",
        |widget, system, id| {
            let result = widget.keyboard_input(Event::new(input.clone(), system, id));
            widget.key_events().keyboard_input.emit(input.clone());
            result
        },
    ))
}

/// See `Ui::input_method_event`. Returns whether the event was consumed.
pub(super) fn input_method_event(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    event: InputMethodEvent,
) -> anyhow::Result<bool> {
    check_target(cx.tree, id)?;
    Ok(dispatch_to_delegates(
        cx,
        id,
        "input_method_event",
        |widget, system, id| {
            let result = widget.input_method_event(Event::new(event.clone(), system, id));
            widget.key_events().input_method_event.emit(event.clone());
            result
        },
    ))
}

/// Returns an error if there is no such widget or it does not have keyboard events.
fn check_target(tree: &Tree, id: WidgetId) -> anyhow::Result<()> {
    let Some(node) = tree.get(id) else {
        bail!("no widget {id}");
    };
    if node.widget().as_widget_with_key_events().is_none() {
        bail!("widget {id} does not have keyboard events");
    }
    Ok(())
}

/// Calls `handler` with the widget, then with its key event delegate,
/// then with the delegate of the delegate, and so on, until the handler returns `true`
/// (the event is consumed). `name` is the name of the callback for the log.
///
/// Returns whether the event was consumed.
fn dispatch_to_delegates(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    name: &str,
    mut handler: impl FnMut(&mut dyn WidgetWithKeyEvents, &mut System, WidgetId) -> anyhow::Result<bool>,
) -> bool {
    let mut target = Some(id);
    while let Some(id) = target {
        let is_consumed = call_key_handler(cx, id, name, &mut handler);
        if is_consumed {
            return true;
        }
        target = key_event_delegate(cx.tree, id);
    }
    false
}

/// Returns the descendant of the widget that receives the keyboard events
/// that the widget doesn't consume (see `WidgetWithKeyEvents::key_event_delegate`).
///
/// Returns `None` and logs a warning if the widget names a delegate, but the path
/// is empty, there is no widget at that path relative to the widget, or that widget
/// doesn't have keyboard events.
pub(super) fn key_event_delegate(tree: &Tree, id: WidgetId) -> Option<WidgetId> {
    let node = tree.get(id)?;
    let path = node
        .widget()
        .as_widget_with_key_events()?
        .key_event_delegate()?;
    if path.is_root() {
        warn!(%id, "key event delegate of the widget is the widget itself");
        return None;
    }
    let mut delegate_node = node;
    for key in path.keys() {
        let child = delegate_node.child(key).and_then(|child| tree.get(child));
        let Some(child) = child else {
            warn!(%id, "key event delegate `{path}` is not a descendant of the widget");
            return None;
        };
        delegate_node = child;
    }
    if delegate_node.widget().as_widget_with_key_events().is_none() {
        warn!(%id, "key event delegate `{path}` does not have keyboard events");
        return None;
    }
    Some(delegate_node.id())
}

/// Calls `handler` with the widget, which must have keyboard events,
/// and returns its result. The widget is added to the touched ones.
///
/// If the handler fails, the error is logged and the default value is returned.
/// `name` is the name of the callback for the log.
pub(super) fn call_key_handler<R: Default>(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    name: &str,
    handler: impl FnOnce(&mut dyn WidgetWithKeyEvents, &mut System, WidgetId) -> anyhow::Result<R>,
) -> R {
    call_input_handler(cx, id, name, |widget, system| {
        Some(handler(widget.as_widget_with_key_events_mut()?, system, id))
    })
}
