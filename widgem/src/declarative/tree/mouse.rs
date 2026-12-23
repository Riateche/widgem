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
//! - A widget that is offered a `mouse_move` is entered by the pointer: it receives
//!   `mouse_enter` and has the `:hover` pseudo-class until the pointer leaves the area
//!   that the widget had at that moment. Then it receives `mouse_leave`.
//!
//! See `WidgetWithMouseEvents`.

use {
    super::{Tree, WidgetId},
    crate::{
        declarative::{
            event::Event,
            input::{
                FocusReason, MouseEnterEvent, MouseInputEvent, MouseLeaveEvent, MouseMoveEvent,
                MouseScrollEvent, WidgetWithMouseEvents,
            },
            system::System,
        },
        types::{Point, Rect},
    },
    anyhow::bail,
    std::{
        collections::HashSet,
        time::{Duration, Instant},
    },
    tracing::warn,
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

#[cfg(test)]
mod tests;

/// Presses of the same mouse button that are closer in time than this
/// are counted as a multiple click.
const DOUBLE_CLICK_TIMEOUT: Duration = Duration::from_millis(300);

/// State of the mouse in a window.
#[derive(Debug, Default)]
pub(super) struct MouseState {
    /// Position of the pointer in the window. `None` if the pointer is outside
    /// or if its position has not been reported yet.
    cursor_position: Option<Point>,
    pressed_buttons: HashSet<MouseButton>,
    /// The widget that receives all mouse events while mouse buttons are pressed.
    grabber: Option<WidgetId>,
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

impl Tree {
    /// Handles a movement of the mouse pointer to `pos` in the `Window` with id `window`:
    /// dispatches `mouse_leave` to the widgets that the pointer has left,
    /// then `mouse_move` (and `mouse_enter`) to the widgets under the pointer
    /// or to the mouse grabber.
    ///
    /// Like the other functions that dispatch mouse events, returns the widgets
    /// that the event was dispatched to. They could have changed, so they must be expanded
    /// (see `expand_many`). The layout should be up to date.
    ///
    /// Returns an error if `window` is not a `Window` of this tree.
    pub fn cursor_moved(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        pos: Point,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let mut state = self.take_mouse_state(window)?;
        let mut touched = Vec::new();
        if state.cursor_position != Some(pos) {
            state.cursor_position = Some(pos);
            self.dispatch_leaves(system, &mut state, &mut touched);
            let event = Propagating::Move { device_id };
            self.propagate(system, window, &mut state, pos, event, &mut touched);
        }
        self.mouse.insert(window, state);
        Ok(touched)
    }

    /// Handles the mouse pointer leaving a `Window`: dispatches `mouse_leave`
    /// to the widgets that the pointer has entered, except the mouse grabber.
    /// See `cursor_moved`.
    pub fn cursor_left(
        &mut self,
        system: &mut System,
        window: WidgetId,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let mut state = self.take_mouse_state(window)?;
        let mut touched = Vec::new();
        state.cursor_position = None;
        self.dispatch_leaves(system, &mut state, &mut touched);
        self.mouse.insert(window, state);
        Ok(touched)
    }

    /// Handles a press or a release of a mouse button in a `Window`: dispatches
    /// `mouse_input` to the widgets under the pointer or to the mouse grabber.
    /// The widget that consumes a press becomes the mouse grabber. The grab ends
    /// when all buttons are released. See `cursor_moved`.
    ///
    /// A press also moves the keyboard focus of the window, unless there is a mouse
    /// grabber: the widget that consumes the press receives the focus,
    /// or else the topmost widget under the pointer does (the widget
    /// that the press is offered to first). If that widget cannot
    /// receive the focus, its closest ancestor that can receives it. The focus
    /// doesn't change if there is no such widget.
    ///
    /// Nothing is dispatched if the position of the pointer is not known.
    pub fn mouse_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let mut mouse = self.take_mouse_state(window)?;
        let mut touched = Vec::new();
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
                modifiers: self.modifiers(window),
            };
            let propagation = self.propagate(system, window, &mut mouse, pos, event, &mut touched);
            if had_grabber {
                self.end_grab_if_released(system, &mut mouse, &mut touched);
            } else if state == ElementState::Pressed {
                mouse.grabber = propagation.consumer;
                let pressed = propagation.consumer.or(propagation.first);
                focus_target = pressed.and_then(|pressed| self.focusable_at_or_above(pressed));
            }
        } else {
            warn!(%window, "mouse input without a position of the pointer is ignored");
        }
        self.mouse.insert(window, mouse);
        if let Some(focus_target) = focus_target {
            touched.extend(self.set_focus(system, focus_target, FocusReason::Mouse)?);
        }
        Ok(touched)
    }

    /// Handles scrolling with the mouse wheel or a touchpad in a `Window`: dispatches
    /// `mouse_scroll` to the widgets under the pointer or to the mouse grabber.
    /// See `cursor_moved`.
    ///
    /// Nothing is dispatched if the position of the pointer is not known.
    pub fn mouse_wheel(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let mut state = self.take_mouse_state(window)?;
        let mut touched = Vec::new();
        if let Some(pos) = state.cursor_position {
            let had_grabber = state.grabber.is_some();
            let event = Propagating::Scroll {
                device_id,
                delta,
                touch_phase,
            };
            self.propagate(system, window, &mut state, pos, event, &mut touched);
            if had_grabber {
                self.end_grab_if_released(system, &mut state, &mut touched);
            }
        } else {
            warn!(%window, "mouse wheel without a position of the pointer is ignored");
        }
        self.mouse.insert(window, state);
        Ok(touched)
    }

    /// Handles a `Window` getting or losing the input focus. When the focus is lost,
    /// the mouse grab ends, and `mouse_leave` is dispatched to the widgets
    /// that the pointer has left in the meantime. See `cursor_moved`.
    ///
    /// The widget of the window that has the keyboard focus keeps it and is notified
    /// (see `FocusEvent::WindowFocusChanged`).
    pub fn window_focus_changed(
        &mut self,
        system: &mut System,
        window: WidgetId,
        is_focused: bool,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let mut state = self.take_mouse_state(window)?;
        let mut touched = Vec::new();
        if !is_focused && state.grabber.take().is_some() {
            self.dispatch_leaves(system, &mut state, &mut touched);
        }
        self.mouse.insert(window, state);
        self.set_window_focused(system, window, is_focused, &mut touched)?;
        Ok(touched)
    }

    /// Returns the widget that receives all mouse events of a `Window`
    /// until all mouse buttons are released, if there is one.
    pub fn mouse_grabber(&self, window: WidgetId) -> Option<WidgetId> {
        self.mouse.get(&window)?.grabber
    }

    /// Returns whether the mouse pointer has entered the widget and not left it:
    /// whether the widget has the `:hover` pseudo-class.
    pub fn is_hovered(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node(id)?.is_hovered)
    }

    /// Removes the state of the mouse in a window that no longer exists.
    pub(super) fn forget_mouse_state(&mut self, window: WidgetId) {
        self.mouse.remove(&window);
    }

    /// Takes the state of the mouse in a window out of the tree. It must be put back.
    fn take_mouse_state(&mut self, window: WidgetId) -> anyhow::Result<MouseState> {
        if !self.windows.contains(&window) {
            bail!("widget {window} is not a Window");
        }
        Ok(self.mouse.remove(&window).unwrap_or_default())
    }

    fn end_grab_if_released(
        &mut self,
        system: &mut System,
        state: &mut MouseState,
        touched: &mut Vec<WidgetId>,
    ) {
        if state.pressed_buttons.is_empty() {
            state.grabber = None;
            self.dispatch_leaves(system, state, touched);
        }
    }

    /// Dispatches `mouse_leave` to the widgets that the pointer has left:
    /// the earliest entered one first.
    fn dispatch_leaves(
        &mut self,
        system: &mut System,
        state: &mut MouseState,
        touched: &mut Vec<WidgetId>,
    ) {
        loop {
            let pos = state.cursor_position;
            let grabber = state.grabber;
            let index = state.entered.iter().position(|(rect, id)| {
                pos.is_none_or(|pos| !rect.contains(pos)) && Some(*id) != grabber
            });
            let Some(index) = index else {
                break;
            };
            let (_, id) = state.entered.remove(index);
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            node.is_hovered = false;
            self.restyle_queue.add(id);
            let data = MouseLeaveEvent::new();
            self.call_mouse_handler(system, id, touched, "mouse_leave", |widget, system| {
                let result = widget.mouse_leave(Event::new(data.clone(), system, id));
                widget.mouse_events().mouse_leave.emit(data);
                result
            });
        }
    }

    /// Offers an event to the widgets under the pointer or to the mouse grabber.
    /// `pos_in_window` is the position of the pointer.
    ///
    /// Returns the widget that has consumed the event and the widget
    /// that it has been offered to first.
    fn propagate(
        &mut self,
        system: &mut System,
        window: WidgetId,
        state: &mut MouseState,
        pos_in_window: Point,
        event: Propagating,
        touched: &mut Vec<WidgetId>,
    ) -> Propagation {
        let mut propagation = Propagation::default();
        let (target, pos) = match state.grabber {
            Some(grabber) => {
                // Nothing is dispatched if the grabber is removed or hidden.
                let Some(rect) = self.rect_in_window(grabber).ok().flatten() else {
                    return propagation;
                };
                (grabber, pos_in_window - rect.top_left())
            }
            None => (window, pos_in_window),
        };
        // The work is driven by an explicit stack instead of recursion,
        // so the depth of the tree is not limited by the size of the call stack.
        let mut stack = Vec::from_iter(self.mouse_frame(target, pos));
        while let Some(frame) = stack.last_mut() {
            if let Some((child, child_pos)) = frame.children.pop() {
                stack.extend(self.mouse_frame(child, child_pos));
                continue;
            }
            let (id, pos) = (frame.id, frame.pos);
            propagation.first.get_or_insert(id);
            if self.dispatch_propagating(system, state, id, pos, pos_in_window, event, touched) {
                propagation.consumer = Some(id);
                break;
            }
            stack.pop();
        }
        propagation
    }

    /// Returns the widget if it can receive the keyboard focus, or else its closest
    /// ancestor in the same window that can.
    fn focusable_at_or_above(&self, id: WidgetId) -> Option<WidgetId> {
        let mut node = self.nodes.get(&id)?;
        let window = node.layout.window?;
        loop {
            if node.is_registered_focusable {
                return Some(node.id);
            }
            if node.id == window {
                return None;
            }
            node = self.nodes.get(&node.parent()?)?;
        }
    }

    /// Returns the state of the propagation of an event that has reached a widget.
    /// `pos` is the position of the pointer in the coordinates of the widget.
    ///
    /// Returns `None` if the widget cannot receive the event: it's disabled
    /// or it doesn't exist.
    fn mouse_frame(&self, id: WidgetId, pos: Point) -> Option<Frame> {
        let node = self.nodes.get(&id)?;
        if !self.is_enabled(id).unwrap_or(false) {
            return None;
        }
        let mut children = Vec::new();
        for child in node.children.values() {
            let Some(child_node) = self.nodes.get(child) else {
                continue;
            };
            if child_node.layout.window == Some(*child) {
                // A nested `Window` is another OS window.
                continue;
            }
            let Some(geometry) = child_node.layout.geometry() else {
                continue;
            };
            if geometry.rect().contains(pos) {
                children.push((*child, pos - geometry.origin));
            }
        }
        Some(Frame { id, pos, children })
    }

    /// Dispatches an event that propagates to a widget. If it's a movement of the pointer
    /// that has not entered the widget yet, dispatches `mouse_enter` first.
    ///
    /// Returns whether the widget has consumed the event.
    #[allow(clippy::too_many_arguments)]
    fn dispatch_propagating(
        &mut self,
        system: &mut System,
        state: &mut MouseState,
        id: WidgetId,
        pos: Point,
        pos_in_window: Point,
        event: Propagating,
        touched: &mut Vec<WidgetId>,
    ) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        let Some(geometry) = node.layout.geometry() else {
            return false;
        };
        let is_inside = Rect::from_pos_size(Point::default(), geometry.size).contains(pos);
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
                self.call_mouse_handler(system, id, touched, "mouse_input", |widget, system| {
                    let result = widget.mouse_input(Event::new(data.clone(), system, id));
                    widget.mouse_events().mouse_input.emit(data);
                    result
                })
            }
            Propagating::Scroll {
                device_id,
                delta,
                touch_phase,
            } => {
                let data = MouseScrollEvent::new(device_id, delta, touch_phase, pos, pos_in_window);
                self.call_mouse_handler(system, id, touched, "mouse_scroll", |widget, system| {
                    let result = widget.mouse_scroll(Event::new(data.clone(), system, id));
                    widget.mouse_events().mouse_scroll.emit(data);
                    result
                })
            }
            Propagating::Move { device_id } => {
                if !state.entered.iter().any(|(_, entered)| *entered == id) {
                    let rect = Rect::from_pos_size(pos_in_window - pos, geometry.size);
                    state.entered.push((rect, id));
                    node.is_hovered = true;
                    self.restyle_queue.add(id);
                    let data = MouseEnterEvent::new(device_id, pos);
                    self.call_mouse_handler(
                        system,
                        id,
                        touched,
                        "mouse_enter",
                        |widget, system| {
                            let result = widget.mouse_enter(Event::new(data.clone(), system, id));
                            widget.mouse_events().mouse_enter.emit(data);
                            result
                        },
                    );
                }
                let data = MouseMoveEvent::new(device_id, pos, pos_in_window, is_inside);
                self.call_mouse_handler(system, id, touched, "mouse_move", |widget, system| {
                    let result = widget.mouse_move(Event::new(data.clone(), system, id));
                    widget.mouse_events().mouse_move.emit(data);
                    result
                })
            }
        }
    }

    /// Calls `handler` on a widget if it receives mouse events
    /// (see `WidgetWithMouseEvents`) and adds the widget to `touched`.
    ///
    /// Returns the output of `handler`. If there is no such widget,
    /// if it doesn't receive mouse events, or if `handler` fails (which is logged
    /// as a warning with `name`, the name of the event), the default value is returned.
    fn call_mouse_handler<R: Default>(
        &mut self,
        system: &mut System,
        id: WidgetId,
        touched: &mut Vec<WidgetId>,
        name: &str,
        handler: impl FnOnce(&mut dyn WidgetWithMouseEvents, &mut System) -> anyhow::Result<R>,
    ) -> R {
        let Some(node) = self.nodes.get_mut(&id) else {
            return R::default();
        };
        let Some(widget) = node.widget.as_widget_with_mouse_events_mut() else {
            return R::default();
        };
        let result = handler(widget, system);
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
            Ok(output) => output,
            Err(error) => {
                warn!(%id, "`{name}` handler failed: {error:#}");
                R::default()
            }
        }
    }
}
