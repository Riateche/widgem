//! Dispatch of the mouse events of a window to its widgets.
//!
//! - An event that propagates (`mouse_input`, `mouse_scroll`, `mouse_move`) is offered
//!   to the widgets under the mouse pointer, starting from the `Window`: a widget offers it
//!   to the widgets it contains, the topmost one first, and then handles it itself.
//!   The first widget that consumes the event stops the propagation.
//! - A disabled widget and its descendants don't receive these events.
//! - The widget that consumes a press of a mouse button becomes the mouse grabber
//!   of the window: the events are offered to it (and to the widgets in it) wherever
//!   the pointer is, until all mouse buttons are released.
//! - The grab also ends when the window loses the focus and when the grabber
//!   is disabled or hidden. Whenever the grab ends, the grabber receives `mouse_grab_lost`.
//! - A widget that is offered a `mouse_move` is entered by the pointer: it receives
//!   `mouse_enter` and has the `:hover` pseudo-class until the pointer leaves the area
//!   that the widget had at that moment. Then it receives `mouse_leave`.
//!
//! See `WidgetWithMouseEvents`.

use {
    crate::{
        declarative::{
            event::{DeliveredEvent, Event},
            input::{
                FocusReason, MouseEnterEvent, MouseEvents, MouseGrabLostEvent, MouseInputEvent,
                MouseLeaveEvent, MouseMoveEvent, MouseScrollEvent, WidgetWithMouseEvents,
            },
            tree::{Change, Tree, WidgetId},
            ui::{
                dispatch::{InputContext, deliver},
                focus::Focus,
                labels::Labels,
                layout::Layout,
                style::Styles,
            },
        },
        types::{Point, Rect},
    },
    anyhow::bail,
    std::{
        collections::{HashMap, HashSet},
        time::{Duration, Instant},
    },
    tracing::warn,
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
        window::CursorIcon,
    },
};

#[cfg(test)]
mod tests;

/// Presses of the same mouse button that are closer in time than this
/// are counted as a multiple click.
const DOUBLE_CLICK_TIMEOUT: Duration = Duration::from_millis(300);

/// State of the mouse in the windows.
#[derive(Debug, Default)]
pub(super) struct Mouse {
    /// The windows that have received mouse events.
    windows: HashMap<WidgetId, MouseState>,
}

/// State of the mouse in a window.
#[derive(Debug, Default)]
struct MouseState {
    /// Position of the pointer in the window. `None` if the pointer is outside
    /// or if its position has not been reported yet.
    cursor_position: Option<Point>,
    pressed_buttons: HashSet<MouseButton>,
    /// The widget that receives all mouse events while mouse buttons are pressed.
    grabber: Option<WidgetId>,
    /// The widget that chooses the shape of the pointer
    /// (see `WidgetWithMouseEvents::cursor_icon`). Can be a widget that no longer exists.
    cursor_owner: Option<WidgetId>,
    /// Widgets that the pointer has entered and not left, in the order of entering,
    /// with the rects they had in the window at that moment.
    /// Can contain widgets that no longer exist.
    entered: Vec<(Rect, WidgetId)>,
    /// Number of consecutive presses of `last_click_button`.
    num_clicks: u32,
    last_click_button: Option<MouseButton>,
    last_click_instant: Option<Instant>,
}

impl MouseState {
    /// Updates the pressed buttons and the click counter.
    fn register_input(&mut self, state: ElementState, button: MouseButton) {
        match state {
            ElementState::Pressed => {
                self.pressed_buttons.insert(button);
                let had_recent_click = self
                    .last_click_instant
                    .is_some_and(|last| last.elapsed() < DOUBLE_CLICK_TIMEOUT);
                if had_recent_click && self.last_click_button == Some(button) {
                    self.num_clicks += 1;
                } else {
                    self.num_clicks = 1;
                    self.last_click_button = Some(button);
                }
                self.last_click_instant = Some(Instant::now());
            }
            ElementState::Released => {
                self.pressed_buttons.remove(&button);
            }
        }
    }

    fn end_grab_if_released(&mut self, cx: &mut InputContext<'_>) {
        if self.pressed_buttons.is_empty() {
            self.end_grab(cx);
        }
    }

    /// Ends the grab, if there is one: dispatches `mouse_grab_lost` to the grabber,
    /// then `mouse_leave` to the widgets that the pointer has left in the meantime.
    fn end_grab(&mut self, cx: &mut InputContext<'_>) {
        let Some(grabber) = self.grabber.take() else {
            return;
        };
        deliver_mouse_event(
            cx,
            grabber,
            "mouse_grab_lost",
            MouseGrabLostEvent::new(),
            |events| &events.mouse_grab_lost,
            |widget, event| widget.mouse_grab_lost(event).map(|()| false),
        );
        self.dispatch_leaves(cx);
    }

    /// Dispatches `mouse_leave` to the widgets that the pointer has left:
    /// the earliest entered one first.
    fn dispatch_leaves(&mut self, cx: &mut InputContext<'_>) {
        loop {
            let pos = self.cursor_position;
            let grabber = self.grabber;
            let index = self.entered.iter().position(|(rect, id)| {
                pos.is_none_or(|pos| !rect.contains(pos)) && Some(*id) != grabber
            });
            let Some(index) = index else {
                break;
            };
            let (_, id) = self.entered.remove(index);
            if !cx.styles.set_hovered(id, false) {
                continue;
            }
            deliver_mouse_event(
                cx,
                id,
                "mouse_leave",
                MouseLeaveEvent::new(),
                |events| &events.mouse_leave,
                |widget, event| widget.mouse_leave(event).map(|()| false),
            );
        }
    }

    /// Offers an event to the widgets under the pointer in `window`
    /// or to the mouse grabber. `pos_in_window` is the position of the pointer.
    ///
    /// Returns the widget that has consumed the event and the widget
    /// that it has been offered to first.
    fn propagate(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        pos_in_window: Point,
        event: Propagating,
    ) -> Propagation {
        let mut propagation = Propagation::default();
        let (target, pos) = match self.grabber {
            Some(grabber) => {
                // Nothing is dispatched if the grabber is removed or hidden.
                let Some(rect) = cx.layout.rect_in_window(cx.tree, grabber) else {
                    return propagation;
                };
                (grabber, pos_in_window - rect.top_left())
            }
            None => (window, pos_in_window),
        };
        // The work is driven by an explicit stack instead of recursion,
        // so the depth of the tree is not limited by the size of the call stack.
        let is_move = matches!(event, Propagating::Move { .. });
        let mut cursor_owner = None;
        let mut stack = Vec::from_iter(mouse_frame(cx.tree, cx.styles, cx.layout, target, pos));
        while let Some(frame) = stack.last_mut() {
            if let Some((child, child_pos)) = frame.children.pop() {
                stack.extend(mouse_frame(cx.tree, cx.styles, cx.layout, child, child_pos));
                continue;
            }
            let (id, pos) = (frame.id, frame.pos);
            propagation.first.get_or_insert(id);
            if is_move && cursor_owner.is_none() && cursor_icon(cx.tree, id).is_some() {
                cursor_owner = Some(id);
            }
            if self.dispatch_propagating(cx, id, pos, pos_in_window, event) {
                propagation.consumer = Some(id);
                break;
            }
            stack.pop();
        }
        if is_move {
            self.cursor_owner = cursor_owner;
        }
        propagation
    }

    /// Dispatches an event that propagates to a widget. If it's a movement of the pointer
    /// that has not entered the widget yet, dispatches `mouse_enter` first.
    ///
    /// Returns whether the widget has consumed the event.
    fn dispatch_propagating(
        &mut self,
        cx: &mut InputContext<'_>,
        id: WidgetId,
        pos: Point,
        pos_in_window: Point,
        event: Propagating,
    ) -> bool {
        let Some(geometry) = cx.layout.geometry(id) else {
            return false;
        };
        let size = geometry.size;
        let is_inside = Rect::from_pos_size(Point::default(), size).contains(pos);
        match event {
            Propagating::Input {
                device_id,
                state,
                button,
                num_clicks,
                modifiers,
            } => {
                let data = MouseInputEvent::new(
                    device_id,
                    state,
                    button,
                    num_clicks,
                    pos,
                    pos_in_window,
                    is_inside,
                )
                .with_modifiers(modifiers);
                deliver_mouse_event(
                    cx,
                    id,
                    "mouse_input",
                    data,
                    |events| &events.mouse_input,
                    |widget, event| widget.mouse_input(event),
                )
            }
            Propagating::Scroll {
                device_id,
                delta,
                touch_phase,
            } => {
                let data = MouseScrollEvent::new(device_id, delta, touch_phase, pos, pos_in_window);
                deliver_mouse_event(
                    cx,
                    id,
                    "mouse_scroll",
                    data,
                    |events| &events.mouse_scroll,
                    |widget, event| widget.mouse_scroll(event),
                )
            }
            Propagating::Move { device_id } => {
                if !self.entered.iter().any(|(_, entered)| *entered == id) {
                    // The pointer leaves the widget when it leaves the part that is shown.
                    let rect = geometry.visible_area().translate(pos_in_window - pos);
                    self.entered.push((rect, id));
                    cx.styles.set_hovered(id, true);
                    let data = MouseEnterEvent::new(device_id, pos);
                    deliver_mouse_event(
                        cx,
                        id,
                        "mouse_enter",
                        data,
                        |events| &events.mouse_enter,
                        |widget, event| widget.mouse_enter(event).map(|()| false),
                    );
                }
                let data = MouseMoveEvent::new(device_id, pos, pos_in_window, is_inside);
                deliver_mouse_event(
                    cx,
                    id,
                    "mouse_move",
                    data,
                    |events| &events.mouse_move,
                    |widget, event| widget.mouse_move(event),
                )
            }
        }
    }
}

/// A mouse event that is offered to widgets until one of them consumes it.
#[derive(Debug, Clone, Copy)]
enum Propagating {
    Input {
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
        num_clicks: u32,
        modifiers: ModifiersState,
    },
    Scroll {
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    },
    Move {
        device_id: DeviceId,
    },
}

/// What has happened to a propagating event.
#[derive(Default)]
struct Propagation {
    /// The widget that the event has been offered to first. If there is no mouse grabber,
    /// it's the topmost widget under the pointer.
    first: Option<WidgetId>,
    /// The widget that has consumed the event.
    consumer: Option<WidgetId>,
}

/// A widget that a propagating event has reached.
struct Frame {
    id: WidgetId,
    /// Position of the pointer in the coordinates of the widget.
    pos: Point,
    /// Children of the widget that the event has not been offered to yet,
    /// with the position of the pointer in their coordinates. The topmost one is the last.
    children: Vec<(WidgetId, Point)>,
}

impl Mouse {
    /// Removes the state of the mouse in the windows that no longer exist.
    pub(super) fn apply_changes(&mut self, changes: &[Change]) {
        for change in changes {
            if let Change::Removed { id, window, .. } = change {
                if *window == Some(*id) {
                    self.windows.remove(id);
                }
            }
        }
    }

    /// Returns the state of the mouse in a window.
    ///
    /// Returns an error if `window` is not a `Window` of the tree.
    fn state_mut(&mut self, tree: &Tree, window: WidgetId) -> anyhow::Result<&mut MouseState> {
        if !tree.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        Ok(self.windows.entry(window).or_default())
    }

    /// See `Ui::cursor_moved`.
    pub(super) fn cursor_moved(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        device_id: DeviceId,
        pos: Point,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        if state.cursor_position != Some(pos) {
            state.cursor_position = Some(pos);
            state.dispatch_leaves(cx);
            let event = Propagating::Move { device_id };
            state.propagate(cx, window, pos, event);
        }
        Ok(())
    }

    /// See `Ui::cursor_left`.
    pub(super) fn cursor_left(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        state.cursor_position = None;
        state.cursor_owner = None;
        state.dispatch_leaves(cx);
        Ok(())
    }

    /// See `Ui::mouse_input`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mouse_input(
        &mut self,
        cx: &mut InputContext<'_>,
        focus: &mut Focus,
        labels: &Labels,
        window: WidgetId,
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
    ) -> anyhow::Result<()> {
        let mouse = self.state_mut(cx.tree, window)?;
        // The widget that receives the keyboard focus because of this event.
        let mut focus_target = None;
        mouse.register_input(state, button);
        if let Some(pos) = mouse.cursor_position {
            let had_grabber = mouse.grabber.is_some();
            let event = Propagating::Input {
                device_id,
                state,
                button,
                num_clicks: mouse.num_clicks,
                modifiers: focus.modifiers(window),
            };
            let propagation = mouse.propagate(cx, window, pos, event);
            if had_grabber {
                mouse.end_grab_if_released(cx);
            } else if state == ElementState::Pressed {
                mouse.grabber = propagation.consumer;
                let pressed = propagation.consumer.or(propagation.first);
                focus_target = pressed
                    .and_then(|pressed| focus.focus_target_at_or_above(cx.tree, labels, pressed));
            }
        } else {
            warn!(%window, "mouse input without a position of the pointer is ignored");
        }
        if let Some(focus_target) = focus_target {
            focus.set_focus(cx, focus_target, FocusReason::Mouse)?;
        }
        Ok(())
    }

    /// See `Ui::mouse_wheel`.
    pub(super) fn mouse_wheel(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        if let Some(pos) = state.cursor_position {
            let event = Propagating::Scroll {
                device_id,
                delta,
                touch_phase,
            };
            state.propagate(cx, window, pos, event);
            // The last release doesn't end the grab if the position of the pointer
            // is not known at that moment.
            state.end_grab_if_released(cx);
        } else {
            warn!(%window, "mouse wheel without a position of the pointer is ignored");
        }
        Ok(())
    }

    /// See `Ui::window_focus_changed`.
    pub(super) fn window_focus_changed(
        &mut self,
        cx: &mut InputContext<'_>,
        focus: &mut Focus,
        window: WidgetId,
        is_focused: bool,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        if !is_focused {
            state.end_grab(cx);
        }
        focus.set_window_focused(cx, window, is_focused)
    }

    /// See `Ui::update_mouse_grab`.
    pub(super) fn update_grab(&mut self, cx: &mut InputContext<'_>) {
        for state in self.windows.values_mut() {
            let Some(grabber) = state.grabber else {
                continue;
            };
            // If the grabber is removed, there is nothing to notify.
            let (Ok(is_enabled), Ok(style)) =
                (cx.styles.is_enabled(grabber), cx.styles.inherited(grabber))
            else {
                continue;
            };
            if !is_enabled || style.is_hidden {
                state.end_grab(cx);
            }
        }
    }

    /// See `Ui::mouse_grabber`.
    pub(super) fn grabber(&self, window: WidgetId) -> Option<WidgetId> {
        self.windows.get(&window)?.grabber
    }

    /// See `Ui::cursor_icon`.
    pub(super) fn cursor_icon(&self, tree: &Tree, window: WidgetId) -> CursorIcon {
        self.windows
            .get(&window)
            .and_then(|state| state.cursor_owner)
            .and_then(|owner| cursor_icon(tree, owner))
            .unwrap_or_default()
    }
}

/// Returns the shape of the mouse pointer that the widget asks for, if any
/// (see `WidgetWithMouseEvents::cursor_icon`).
fn cursor_icon(tree: &Tree, id: WidgetId) -> Option<CursorIcon> {
    tree.get(id)?
        .widget()
        .as_widget_with_mouse_events()?
        .cursor_icon()
}

/// Returns the state of the propagation of an event that has reached a widget.
/// `pos` is the position of the pointer in the coordinates of the widget.
///
/// Returns `None` if the widget cannot receive the event: it's disabled
/// or it doesn't exist.
fn mouse_frame(
    tree: &Tree,
    styles: &Styles,
    layout: &Layout,
    id: WidgetId,
    pos: Point,
) -> Option<Frame> {
    let node = tree.get(id)?;
    if !styles.is_enabled(id).unwrap_or(false) {
        return None;
    }
    let mut children = Vec::new();
    for child in node.children().values() {
        let Some(child_node) = tree.get(*child) else {
            continue;
        };
        if child_node.is_window() {
            // A nested `Window` is another OS window.
            continue;
        }
        let Some(geometry) = layout.geometry(*child) else {
            continue;
        };
        // The part of a widget that is cut off doesn't receive events. The parent
        // can give the widget the events of another area.
        let is_in_mouse_area = geometry.mouse_area.is_some_and(|area| area.contains(pos));
        if geometry.clip.contains(pos) || is_in_mouse_area {
            children.push((*child, pos - geometry.origin));
        }
    }
    Some(Frame { id, pos, children })
}

/// Delivers a mouse event to a widget, if it receives mouse events
/// (see `WidgetWithMouseEvents`): calls the before handlers registered for the event,
/// then `own` (which calls the widget's own handler), then the after handlers
/// (see `deliver`).
///
/// `handlers` returns the handlers registered for the event. `own` returns whether
/// the widget has consumed the event. `name` is the name of the event for the log.
///
/// Returns whether the event was consumed by a before handler or by the widget.
pub(super) fn deliver_mouse_event<E: Clone + 'static>(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    name: &str,
    data: E,
    handlers: impl FnOnce(&MouseEvents) -> &DeliveredEvent<E>,
    own: impl FnOnce(&mut dyn WidgetWithMouseEvents, Event<'_, E>) -> anyhow::Result<bool>,
) -> bool {
    deliver(
        cx,
        id,
        name,
        data,
        |widget| Some(handlers(widget.as_widget_with_mouse_events()?.as_ref())),
        |widget, event| Some(own(widget.as_widget_with_mouse_events_mut()?, event)),
    )
}
