//! Menu items: the widgets that a menu contains.
//!
//! See `MenuItem`.

use {
    crate::{
        build_context::BuildContext,
        event::{EventEmitter, Handler},
        input::KeyboardInput,
        widget::{UpdateFlags, Widget},
    },
    derive_more::Debug,
    winit::keyboard::{Key, NamedKey},
};

#[cfg(test)]
mod tests;

/// Events of a menu item: the state required for the `MenuItem` extension trait.
///
/// Widgets that can be items of a menu store this in a field and implement `MenuItem`.
/// `#[derive(Widget)]` does the latter for a field of this type marked
/// with `#[derive_extension]`. The widget emits the events itself.
#[derive(Debug, Clone, Default)]
pub struct MenuItemEvents {
    /// The user has chosen the item, e.g. with a click or with the Enter key.
    #[debug(skip)]
    pub triggered: EventEmitter<()>,
    /// The item that is not current (see `WidgetCommon::is_current`) asks to become
    /// current: the mouse pointer has moved over it, or the user has given it
    /// the keyboard focus (e.g. with an assistive technology).
    #[debug(skip)]
    pub current_requested: EventEmitter<()>,
    /// The user has asked for the item before this one, e.g. with the Up key.
    #[debug(skip)]
    pub previous_item_requested: EventEmitter<()>,
    /// The user has asked for the item after this one, e.g. with the Down key.
    #[debug(skip)]
    pub next_item_requested: EventEmitter<()>,
    /// The user has asked to close the menu without choosing an item,
    /// e.g. with the Escape key.
    #[debug(skip)]
    pub close_requested: EventEmitter<()>,
    /// The user has typed this text while the item had the keyboard focus:
    /// the menu makes the item whose text starts with what has been typed current
    /// (see `MenuItem::search_text`).
    #[debug(skip)]
    pub text_typed: EventEmitter<String>,
}

impl MenuItemEvents {
    /// Replaces the handlers of all events with the handlers from `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        let Self {
            triggered,
            current_requested,
            previous_item_requested,
            next_item_requested,
            close_requested,
            text_typed,
        } = new;
        self.triggered.update(triggered)
            | self.current_requested.update(current_requested)
            | self.previous_item_requested.update(previous_item_requested)
            | self.next_item_requested.update(next_item_requested)
            | self.close_requested.update(close_requested)
            | self.text_typed.update(text_typed)
    }
}

/// What the user asks a menu to do with a key (see `MenuKey::new`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    /// Make the previous item current: the Up key or Shift+Tab.
    PreviousItem,
    /// Make the next item current: the Down key or Tab.
    NextItem,
    /// Close the menu without choosing an item: the Escape key.
    Close,
}

impl MenuKey {
    /// Returns what a keyboard event asks a menu to do, if anything.
    /// Only presses of keys ask for something.
    ///
    /// A menu item that has the keyboard focus uses it to decide which event
    /// of `MenuItemEvents` to emit, and consumes the keyboard event.
    pub fn new(input: &KeyboardInput) -> Option<Self> {
        if !input.is_pressed() {
            return None;
        }
        let Key::Named(key) = &input.logical_key else {
            return None;
        };
        match key {
            NamedKey::ArrowUp => Some(Self::PreviousItem),
            NamedKey::ArrowDown => Some(Self::NextItem),
            NamedKey::Tab => {
                if input.modifiers.shift_key() {
                    Some(Self::PreviousItem)
                } else {
                    Some(Self::NextItem)
                }
            }
            NamedKey::Escape => Some(Self::Close),
            _ => None,
        }
    }
}

/// Widget extension trait for widgets that work as items of a menu (see `Menu`).
///
/// Any widget can be added to a menu, but only a widget that implements this trait
/// can tell the menu what the user does with it. The widget handles its input events
/// itself and emits the events of `MenuItemEvents`. The menu registers its handlers
/// for them, so it knows when to choose another current item and when to close.
/// The menu makes one of its items current (see `Widget::with_current`):
/// that item has the `:current` pseudo-class and the keyboard focus.
///
/// The widget stores the state required for this trait (`MenuItemEvents`) in a field
/// and provides access to it with `AsRef` and `AsMut`.
/// `Widget::as_menu_item` and `Widget::as_menu_item_mut` of the widget must return
/// `Some(self)`, and `Widget::update` must update the field with `MenuItemEvents::update`.
/// `#[derive(Widget)]` does all of this and implements the trait for a field of type
/// `MenuItemEvents` marked with `#[derive_extension]`. A widget that has a text
/// marks the field with `#[provide_extension]` instead and implements the trait
/// by hand to return the text from `search_text`.
///
/// The builder methods of this trait register handlers of the events
/// for the widget that builds the item.
pub trait MenuItem: Widget + AsRef<MenuItemEvents> + AsMut<MenuItemEvents> {
    /// Returns the text that the user can type to make this item current
    /// (see `MenuItemEvents::text_typed`): normally the text that the item displays.
    /// `None` (the default) means that the item cannot be chosen by typing.
    fn search_text(&self) -> Option<&str> {
        None
    }

    /// Registers a handler that is called when the user chooses the item,
    /// e.g. with a click or with the Enter key.
    fn on_triggered<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().triggered.add_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the item that is not current asks
    /// to become the current one: the mouse pointer has moved over it, or the user
    /// has given it the keyboard focus (e.g. with an assistive technology).
    fn on_current_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().current_requested.add_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the user asks for the item
    /// before this one, e.g. with the Up key.
    fn on_previous_item_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .previous_item_requested
            .add_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the user asks for the item
    /// after this one, e.g. with the Down key.
    fn on_next_item_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().next_item_requested.add_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when the user asks to close the menu
    /// without choosing an item, e.g. with the Escape key.
    fn on_close_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().close_requested.add_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called with the text that the user types
    /// while the item has the keyboard focus.
    fn on_text_typed<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().text_typed.add_handler(ctx, handler);
        self
    }
}
