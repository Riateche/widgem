//! Input events of atomic widgets.

use {
    crate::declarative::{
        event::{EventEmitter, Handler},
        render_context::RenderContext,
        widget::{UpdateFlags, Widget},
    },
    std::fmt::{self, Debug},
};

#[cfg(test)]
mod tests;

/// What happened to a mouse button or a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Data of the `mouse_input` event: a mouse button was pressed or released over the widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseInput {
    pub button: MouseButton,
    pub action: Action,
}

impl MouseInput {
    pub fn new(button: MouseButton, action: Action) -> Self {
        Self { button, action }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    /// A key that produces a character.
    Char(char),
    Space,
    Backspace,
    Enter,
}

/// Data of the `keyboard_input` event: a key was pressed or released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardInput {
    pub key: KeyCode,
    pub action: Action,
}

impl KeyboardInput {
    pub fn new(key: KeyCode, action: Action) -> Self {
        Self { key, action }
    }
}

/// Mouse events of an atomic widget: the state required for
/// the `WidgetWithMouseEvents` extension trait.
///
/// Atomic widgets that are visible store this in a field and implement
/// `WidgetWithMouseEvents`. `#[derive(Widget)]` does the latter for a field of this type.
#[derive(Clone, Default)]
pub struct MouseEvents {
    pub mouse_input: EventEmitter<MouseInput>,
}

impl MouseEvents {
    /// Replaces the receivers of all events with the receivers from `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.mouse_input.update(&new.mouse_input)
    }
}

/// Lists the events that have receivers.
impl Debug for MouseEvents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        if self.mouse_input.receiver_count() > 0 {
            list.entry(&format_args!("mouse_input"));
        }
        list.finish()
    }
}

/// Widget extension trait for atomic widgets that receive mouse events.
/// It adds the builder methods that register handlers of these events.
///
/// The widget stores the state required for this trait (`MouseEvents`) in a field.
/// An implementation only provides access to that field. `Widget::as_widget_with_mouse_events`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `MouseEvents::update`. `#[derive(Widget)]` does all of this
/// for a field of type `MouseEvents`.
pub trait WidgetWithMouseEvents: Widget {
    /// Returns the state required for this trait.
    fn mouse_events(&self) -> &MouseEvents;

    /// Returns the state required for this trait.
    fn mouse_events_mut(&mut self) -> &mut MouseEvents;

    /// Registers a handler of mouse button presses and releases over this widget.
    fn on_mouse_input<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, MouseInput>,
    ) -> Self
    where
        Self: Sized,
    {
        self.mouse_events_mut()
            .mouse_input
            .add_handler(ctx, handler);
        self
    }
}

/// Keyboard events of an atomic widget: the state required for
/// the `WidgetWithKeyEvents` extension trait.
///
/// Atomic widgets that handle the keyboard store this in a field and implement
/// `WidgetWithKeyEvents`. `#[derive(Widget)]` does the latter for a field of this type.
#[derive(Clone, Default)]
pub struct KeyEvents {
    pub keyboard_input: EventEmitter<KeyboardInput>,
}

impl KeyEvents {
    /// Replaces the receivers of all events with the receivers from `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.keyboard_input.update(&new.keyboard_input)
    }
}

/// Lists the events that have receivers.
impl Debug for KeyEvents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        if self.keyboard_input.receiver_count() > 0 {
            list.entry(&format_args!("keyboard_input"));
        }
        list.finish()
    }
}

/// Widget extension trait for atomic widgets that handle the keyboard.
/// It adds the builder methods that register handlers of keyboard events.
///
/// The widget stores the state required for this trait (`KeyEvents`) in a field.
/// An implementation only provides access to that field. `Widget::as_widget_with_key_events`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `KeyEvents::update`. `#[derive(Widget)]` does all of this
/// for a field of type `KeyEvents`.
pub trait WidgetWithKeyEvents: Widget {
    /// Returns the state required for this trait.
    fn key_events(&self) -> &KeyEvents;

    /// Returns the state required for this trait.
    fn key_events_mut(&mut self) -> &mut KeyEvents;

    /// Registers a handler of key presses and releases received by this widget.
    fn on_keyboard_input<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, KeyboardInput>,
    ) -> Self
    where
        Self: Sized,
    {
        self.key_events_mut()
            .keyboard_input
            .add_handler(ctx, handler);
        self
    }
}
