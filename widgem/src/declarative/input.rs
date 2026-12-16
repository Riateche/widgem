//! Input events of atomic widgets.

use {
    crate::declarative::{event::EventEmitter, widget::UpdateFlags},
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

/// Mouse events of an atomic widget.
///
/// Atomic widgets that are visible store this in a field, return it from
/// `Widget::mouse_events` and get the `on_<event>` builder methods
/// from `mouse_events_methods!`. `#[derive(Widget)]` does the last two
/// for a field of this type.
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

/// Defines the builder methods that register handlers of mouse events.
///
/// Must be used inside an `impl` block of a widget.
/// The argument is the name of the widget's field of type `MouseEvents`.
#[doc(hidden)]
#[macro_export]
macro_rules! mouse_events_methods {
    ($field:ident) => {
        /// Registers a handler of mouse button presses and releases over this widget.
        pub fn on_mouse_input<W: $crate::declarative::widget::Widget>(
            mut self,
            ctx: &$crate::declarative::render_context::RenderContext<'_>,
            handler: impl $crate::declarative::event::Handler<W, $crate::declarative::input::MouseInput>,
        ) -> Self {
            self.$field.mouse_input.add_handler(ctx, handler);
            self
        }
    };
}
#[doc(hidden)]
pub use mouse_events_methods;

/// Keyboard events of an atomic widget.
///
/// Atomic widgets that handle the keyboard store this in a field, return it from
/// `Widget::key_events` and get the `on_<event>` builder methods
/// from `key_events_methods!`. `#[derive(Widget)]` does the last two
/// for a field of this type.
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

/// Defines the builder methods that register handlers of keyboard events.
///
/// Must be used inside an `impl` block of a widget.
/// The argument is the name of the widget's field of type `KeyEvents`.
#[doc(hidden)]
#[macro_export]
macro_rules! key_events_methods {
    ($field:ident) => {
        /// Registers a handler of key presses and releases received by this widget.
        pub fn on_keyboard_input<W: $crate::declarative::widget::Widget>(
            mut self,
            ctx: &$crate::declarative::render_context::RenderContext<'_>,
            handler: impl $crate::declarative::event::Handler<
                W,
                $crate::declarative::input::KeyboardInput,
            >,
        ) -> Self {
            self.$field.keyboard_input.add_handler(ctx, handler);
            self
        }
    };
}
#[doc(hidden)]
pub use key_events_methods;
