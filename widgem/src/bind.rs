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

/// Creates a `Bind` of an optional value to a place inside `self` that always
/// has a value, e.g. `bind_some!(self.tab)` for `tab: usize`. It's for a property
/// of type `Option<T>` whose `None` means "not chosen yet", like
/// `TabView::current_tab`, when the widget that builds it stores a `T`:
///
/// ```ignore
/// TabView::new().bind_current_tab(ctx, bind_some!(self.tab))
/// ```
///
/// The place is the same as in `bind!`. `bind_some!(self.tab)` expands to
/// a `Bind::some` call with a copy of `self.tab` and a handler that assigns
/// the requested value to the `tab` of the widget. The property always has
/// a value (`Some`), and a request to change it to `None` is ignored.
#[macro_export]
macro_rules! bind_some {
    // Checks that the place starts with `self`.
    (@check self) => {};
    ($self:tt . $($place:tt)+) => {{
        $crate::bind_some!(@check $self);
        $crate::bind::Bind::some(
            ::core::clone::Clone::clone(&$self.$($place)+),
            move |this: &mut Self, event| {
                this.$($place)+ = $crate::event::Event::into_data(event);
                ::core::result::Result::Ok(())
            },
        )
    }};
}
pub use crate::bind_some;

/// The source of truth for an `ObservableProperty` of type `T` of a widget
/// that a widget of type `W` builds: the value that `W` has now, and what `W` does
/// when the user wants to change it.
///
/// It's normally a place in `W` created with `bind!` (or with `bind_some!`
/// for a property of type `Option<T>` and a place of type `T`). It's passed to the `bind_<property>`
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

impl<W: Widget, T: 'static> Bind<W, Option<T>> {
    /// Creates a binding of an optional value from a value that is always present:
    /// the value of the binding is `Some(value)`, and `handler` receives
    /// the requested value if it's not `None`. A request to change the value
    /// to `None` is ignored. See `bind_some!`.
    ///
    /// ```ignore
    /// Bind::some(self.tab, Self::tab_change_requested)
    /// ```
    pub fn some(value: T, handler: impl Handler<W, T>) -> Self {
        Self::new(
            Some(value),
            move |widget: &mut W, event: Event<'_, Option<T>>| match event.transpose() {
                Some(event) => handler(widget, event),
                None => Ok(()),
            },
        )
    }
}

impl<W, T: Debug> Debug for Bind<W, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bind")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
