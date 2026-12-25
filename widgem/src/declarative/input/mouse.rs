//! Mouse input events.

use {
    crate::{
        declarative::{
            build_context::BuildContext,
            event::{DeliveredEvent, Event, Handler},
            widget::{UpdateFlags, Widget},
        },
        types::Point,
    },
    std::fmt::{self, Debug},
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

/// Data of the `mouse_input` event: a mouse button was pressed or released.
///
/// The event is sent to the widgets under the mouse pointer,
/// or to the mouse grabber (see `WidgetWithMouseEvents::mouse_input`).
#[derive(Debug, Clone, PartialEq)]
pub struct MouseInputEvent {
    device_id: DeviceId,
    state: ElementState,
    button: MouseButton,
    num_clicks: u32,
    pos: Point,
    pos_in_window: Point,
    is_inside: bool,
    modifiers: ModifiersState,
}

impl MouseInputEvent {
    /// Creates the event. `pos` is the position of the pointer in the coordinates
    /// of the widget that receives the event. No modifier keys are pressed
    /// (see `with_modifiers`).
    pub fn new(
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
        num_clicks: u32,
        pos: Point,
        pos_in_window: Point,
        is_inside: bool,
    ) -> Self {
        Self {
            device_id,
            state,
            button,
            num_clicks,
            pos,
            pos_in_window,
            is_inside,
            modifiers: ModifiersState::empty(),
        }
    }

    /// Sets the modifier keys that are pressed.
    pub fn with_modifiers(mut self, modifiers: ModifiersState) -> Self {
        self.modifiers = modifiers;
        self
    }

    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    pub fn state(&self) -> ElementState {
        self.state
    }

    pub fn button(&self) -> MouseButton {
        self.button
    }

    /// Number of consecutive presses of this button, including this one:
    /// 2 for a double click. A release has the number of the press before it.
    pub fn num_clicks(&self) -> u32 {
        self.num_clicks
    }

    /// Position of the pointer in the coordinates of the widget.
    pub fn pos(&self) -> Point {
        self.pos
    }

    pub fn pos_in_window(&self) -> Point {
        self.pos_in_window
    }

    /// Whether the pointer is within the widget. A mouse grabber
    /// also receives events when it's not.
    pub fn is_inside(&self) -> bool {
        self.is_inside
    }

    /// The modifier keys that are pressed, as reported for the window.
    pub fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }
}

/// Data of the `mouse_scroll` event: the mouse wheel was rotated
/// or a touchpad was scrolled.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseScrollEvent {
    device_id: DeviceId,
    delta: MouseScrollDelta,
    touch_phase: TouchPhase,
    pos: Point,
    pos_in_window: Point,
}

impl MouseScrollEvent {
    /// Creates the event. `pos` is the position of the pointer in the coordinates
    /// of the widget that receives the event.
    pub fn new(
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
        pos: Point,
        pos_in_window: Point,
    ) -> Self {
        Self {
            device_id,
            delta,
            touch_phase,
            pos,
            pos_in_window,
        }
    }

    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    pub fn delta(&self) -> MouseScrollDelta {
        self.delta
    }

    pub fn touch_phase(&self) -> TouchPhase {
        self.touch_phase
    }

    /// Position of the pointer in the coordinates of the widget.
    pub fn pos(&self) -> Point {
        self.pos
    }

    pub fn pos_in_window(&self) -> Point {
        self.pos_in_window
    }
}

/// Data of the `mouse_enter` event: the mouse pointer has entered the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseEnterEvent {
    device_id: DeviceId,
    pos: Point,
}

impl MouseEnterEvent {
    /// Creates the event. `pos` is the position of the pointer in the coordinates
    /// of the widget that receives the event.
    pub fn new(device_id: DeviceId, pos: Point) -> Self {
        Self { device_id, pos }
    }

    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    /// Position of the pointer in the coordinates of the widget.
    pub fn pos(&self) -> Point {
        self.pos
    }
}

/// Data of the `mouse_move` event: the mouse pointer has moved.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseMoveEvent {
    device_id: DeviceId,
    pos: Point,
    pos_in_window: Point,
    is_inside: bool,
}

impl MouseMoveEvent {
    /// Creates the event. `pos` is the position of the pointer in the coordinates
    /// of the widget that receives the event.
    pub fn new(device_id: DeviceId, pos: Point, pos_in_window: Point, is_inside: bool) -> Self {
        Self {
            device_id,
            pos,
            pos_in_window,
            is_inside,
        }
    }

    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    /// Position of the pointer in the coordinates of the widget.
    pub fn pos(&self) -> Point {
        self.pos
    }

    pub fn pos_in_window(&self) -> Point {
        self.pos_in_window
    }

    /// Whether the pointer is within the widget. A mouse grabber
    /// also receives events when it's not.
    pub fn is_inside(&self) -> bool {
        self.is_inside
    }
}

/// Data of the `mouse_leave` event: the mouse pointer has left the widget.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MouseLeaveEvent {}

impl MouseLeaveEvent {
    pub fn new() -> Self {
        Self {}
    }
}

/// Data of the `mouse_grab_lost` event: the widget is no longer the mouse grabber.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MouseGrabLostEvent {}

impl MouseGrabLostEvent {
    pub fn new() -> Self {
        Self {}
    }
}

/// Mouse events of a widget: the state required for
/// the `WidgetWithMouseEvents` extension trait.
///
/// Widgets that are visible store this in a field and implement
/// `WidgetWithMouseEvents`. `#[derive(Widget)]` does the latter for a field of this type
/// marked with `#[derive_extension]`.
#[derive(Clone, Default)]
pub struct MouseEvents {
    pub mouse_input: DeliveredEvent<MouseInputEvent>,
    pub mouse_scroll: DeliveredEvent<MouseScrollEvent>,
    pub mouse_enter: DeliveredEvent<MouseEnterEvent>,
    pub mouse_move: DeliveredEvent<MouseMoveEvent>,
    pub mouse_leave: DeliveredEvent<MouseLeaveEvent>,
    pub mouse_grab_lost: DeliveredEvent<MouseGrabLostEvent>,
}

impl MouseEvents {
    /// Replaces the handlers of all events with the handlers from `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.mouse_input.update(&new.mouse_input)
            | self.mouse_scroll.update(&new.mouse_scroll)
            | self.mouse_enter.update(&new.mouse_enter)
            | self.mouse_move.update(&new.mouse_move)
            | self.mouse_leave.update(&new.mouse_leave)
            | self.mouse_grab_lost.update(&new.mouse_grab_lost)
    }
}

/// Lists the handlers registered for the events, e.g. `[before_mouse_input, after_mouse_move]`.
impl Debug for MouseEvents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let events = [
            ("mouse_input", self.mouse_input.handler_counts()),
            ("mouse_scroll", self.mouse_scroll.handler_counts()),
            ("mouse_enter", self.mouse_enter.handler_counts()),
            ("mouse_move", self.mouse_move.handler_counts()),
            ("mouse_leave", self.mouse_leave.handler_counts()),
            ("mouse_grab_lost", self.mouse_grab_lost.handler_counts()),
        ];
        let mut list = f.debug_list();
        for (name, (before_count, after_count)) in events {
            if before_count > 0 {
                list.entry(&format_args!("before_{name}"));
            }
            if after_count > 0 {
                list.entry(&format_args!("after_{name}"));
            }
        }
        list.finish()
    }
}

/// Widget extension trait for widgets that receive mouse events.
///
/// When a mouse event is dispatched to the widget, the system calls the corresponding
/// function of this trait (`mouse_input`, `mouse_scroll`, `mouse_enter`, `mouse_move`,
/// `mouse_leave`, `mouse_grab_lost`), so the widget can handle the event itself.
///
/// The parent of the widget can register handlers of the same events with the builder methods
/// (see `DeliveredEvent`). A handler registered with `before_<event>` (e.g. `before_mouse_input`)
/// is called before the function of this trait and returns whether it has consumed the event.
/// If it has, the function of this trait is not called, and the event is treated as if
/// the widget has consumed it (for `mouse_input`, the widget becomes the mouse grabber).
/// A handler registered with `after_<event>` is called after the function of this trait,
/// unless the event was consumed by a before handler or by the widget.
///
/// The widget stores the state required for this trait (`MouseEvents`) in a field
/// and provides access to it with `AsRef` and `AsMut`.
/// `Widget::as_widget_with_mouse_events` and `Widget::as_widget_with_mouse_events_mut`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `MouseEvents::update`. `#[derive(Widget)]` does all of this
/// and implements the trait for a field of type `MouseEvents` marked with `#[derive_extension]`.
/// To handle the events in the widget itself, mark the field with `#[provide_extension]` instead
/// and implement the trait by hand.
pub trait WidgetWithMouseEvents: Widget + AsRef<MouseEvents> + AsMut<MouseEvents> {
    /// Called when a mouse button is pressed or released.
    ///
    /// The event is offered to the widgets under the mouse pointer: to the topmost
    /// child of a widget first, then to the other children under the pointer,
    /// then to the widget itself. If `false` is returned, the event goes on
    /// to the next widget in that order. If `true` is returned, the event is consumed.
    ///
    /// The widget that consumes a press becomes the *mouse grabber*: until all
    /// mouse buttons are released, all mouse events of the window are sent to it
    /// (and to its children), even when the pointer is outside of it.
    /// The grab can end earlier. `mouse_grab_lost` is called when it ends.
    ///
    /// A disabled widget and its descendants don't receive the event.
    fn mouse_input(&mut self, _event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        Ok(false)
    }

    /// Called when the mouse wheel is rotated or a touchpad is scrolled.
    ///
    /// The event propagates in the same way as `mouse_input`: return `true`
    /// to consume it.
    fn mouse_scroll(&mut self, _event: Event<'_, MouseScrollEvent>) -> anyhow::Result<bool> {
        Ok(false)
    }

    /// Called when the mouse pointer enters the widget, before the first `mouse_move`.
    ///
    /// The widget has the `:hover` pseudo-class from this moment until `mouse_leave`.
    /// A widget doesn't receive the event while one of its children consumes
    /// `mouse_move` events.
    fn mouse_enter(&mut self, _event: Event<'_, MouseEnterEvent>) -> anyhow::Result<()> {
        Ok(())
    }

    /// Called when the mouse pointer moves over the widget.
    ///
    /// The event propagates in the same way as `mouse_input`: return `true`
    /// to consume it.
    fn mouse_move(&mut self, _event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        Ok(false)
    }

    /// Called when the mouse pointer leaves the widget or the window.
    ///
    /// A mouse grabber doesn't receive it while it grabs the mouse,
    /// even if the pointer leaves it. In that case, the event is delivered
    /// when all mouse buttons are released.
    fn mouse_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<()> {
        Ok(())
    }

    /// Called when the widget stops being the mouse grabber (see `mouse_input`)
    /// for any reason: all mouse buttons are released, the window has lost the focus,
    /// or the widget has become disabled or hidden.
    ///
    /// If the grab ends because of a release, the widget receives `mouse_input` first.
    /// In the other cases, it doesn't receive the release, so this is the place
    /// to stop what the widget does while a mouse button is held down.
    /// If the pointer is outside of the widget, `mouse_leave` is called after this.
    fn mouse_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        Ok(())
    }

    /// Registers a handler that is called when a mouse button is pressed or released over this widget,
    /// before `mouse_input` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_input` of the widget and the handlers registered with `after_mouse_input`
    /// are not called.
    fn before_mouse_input<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseInputEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_input.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when a mouse button is pressed or released over this widget,
    /// after `mouse_input` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_input` or by the widget.
    fn after_mouse_input<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseInputEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_input.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse wheel or a touchpad is scrolled over this widget,
    /// before `mouse_scroll` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_scroll` of the widget and the handlers registered with `after_mouse_scroll`
    /// are not called.
    fn before_mouse_scroll<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseScrollEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_scroll.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse wheel or a touchpad is scrolled over this widget,
    /// after `mouse_scroll` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_scroll` or by the widget.
    fn after_mouse_scroll<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseScrollEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_scroll.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer enters this widget,
    /// before `mouse_enter` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_enter` of the widget and the handlers registered with `after_mouse_enter`
    /// are not called.
    fn before_mouse_enter<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseEnterEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_enter.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer enters this widget,
    /// after `mouse_enter` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_enter`.
    fn after_mouse_enter<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseEnterEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_enter.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer moves over this widget,
    /// before `mouse_move` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_move` of the widget and the handlers registered with `after_mouse_move`
    /// are not called.
    fn before_mouse_move<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseMoveEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_move.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer moves over this widget,
    /// after `mouse_move` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_move` or by the widget.
    fn after_mouse_move<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseMoveEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_move.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer leaves this widget,
    /// before `mouse_leave` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_leave` of the widget and the handlers registered with `after_mouse_leave`
    /// are not called.
    fn before_mouse_leave<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseLeaveEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_leave.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the mouse pointer leaves this widget,
    /// after `mouse_leave` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_leave`.
    fn after_mouse_leave<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseLeaveEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().mouse_leave.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when this widget stops being the mouse grabber for any reason,
    /// before `mouse_grab_lost` of the widget. If the handler returns `true`, the event is consumed:
    /// `mouse_grab_lost` of the widget and the handlers registered with `after_mouse_grab_lost`
    /// are not called.
    fn before_mouse_grab_lost<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseGrabLostEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .mouse_grab_lost
            .add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when this widget stops being the mouse grabber for any reason,
    /// after `mouse_grab_lost` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_mouse_grab_lost`.
    fn after_mouse_grab_lost<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, MouseGrabLostEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .mouse_grab_lost
            .add_after_handler(ctx, handler);
        self
    }
}
