//! Two-way bindings between properties of widgets.

use {
    crate::{
        event::{Event, Handler},
        widget::Widget,
    },
    std::fmt::{self, Debug},
};

#[cfg(test)]
mod tests;

/// Creates a `Bind` to a place inside `self`, e.g. `bind!(self.name)`.
/// To be used in `Build::build`:
///
/// ```ignore
/// TextInput::new().bind_value(ctx, bind!(self.name))
/// ```
///
/// The place can be any expression that starts with `self.` and can be assigned to:
/// `self.address.city`, `self.items[index]`. Its type must implement `Clone`.
/// Local variables used in it are copied, so their types must implement `Copy`.
///
/// `bind!(self.name)` expands to a `Bind::new` call with a copy of `self.name`
/// and a handler that assigns the data of the event to the `name` of the widget.
#[macro_export]
macro_rules! bind {
    // Checks that the place starts with `self`.
    (@check self) => {};
    ($self:tt . $($place:tt)+) => {{
        $crate::bind!(@check $self);
        $crate::bind::Bind::new(
            ::core::clone::Clone::clone(&$self.$($place)+),
            move |this: &mut Self, event| {
                this.$($place)+ = $crate::event::Event::into_data(event);
                ::core::result::Result::Ok(())
            },
        )
    }};
}
pub use crate::bind;

/// The source of truth for an `ObservableProperty` of type `T` of a widget
/// that a widget of type `W` builds: the value that `W` has now, and what `W` does
/// when the user wants to change it.
///
/// It's normally a place in `W` created with `bind!`. It's passed to the `bind_<property>`
/// method that `#[derive(Widget)]` generates for each optional observable property,
/// or to `new` if the property is required.
pub struct Bind<W, T> {
    /// The value that the property should have.
    value: T,
    handler: Box<HandlerFn<W, T>>,
}

/// Handles a value requested by the user.
type HandlerFn<W, T> = dyn Fn(&mut W, Event<'_, T>) -> anyhow::Result<()> + Send + Sync;

impl<W: Widget, T: 'static> Bind<W, T> {
    /// Creates a binding from the current value and a handler of the value requested
    /// by the user, which is normally a method of `W` that stores the value
    /// so that `W` is built with it:
    ///
    /// ```ignore
    /// Bind::new(self.color, Self::color_change_requested)
    /// ```
    pub fn new(value: T, handler: impl Handler<W, T>) -> Self {
        Self {
            value,
            handler: Box::new(handler),
        }
    }

    /// The value that the property should have.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Returns the handler of the value requested by the user.
    pub fn into_handler(self) -> impl Handler<W, T> {
        move |widget: &mut W, event: Event<'_, T>| (self.handler)(widget, event)
    }
}

impl<W, T: Debug> Debug for Bind<W, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bind")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
