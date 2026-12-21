//! Keyboard input events.

use {
    crate::declarative::{
        event::{EventEmitter, Handler},
        input::Action,
        render_context::RenderContext,
        widget::{UpdateFlags, Widget},
    },
    std::fmt::{self, Debug},
};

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

/// Keyboard events of a widget: the state required for
/// the `WidgetWithKeyEvents` extension trait.
///
/// Widgets that handle the keyboard store this in a field and implement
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

/// Widget extension trait for widgets that handle the keyboard.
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
