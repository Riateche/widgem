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
/// The place can be any expression that starts with `self.` and can be borrowed,
/// also as mutable: `self.address.city`, `self.items[index]`. Local variables
/// used in it are copied, so their types must implement `Copy`.
///
/// `bind!(self.name)` expands to
/// `Bind::new(&self.name, |this: &mut Self| &mut this.name)`.
#[macro_export]
macro_rules! bind {
    // Checks that the place starts with `self`.
    (@check self) => {};
    ($self:tt . $($place:tt)+) => {{
        $crate::bind!(@check $self);
        $crate::bind::Bind::new(
            &$self.$($place)+,
            move |this: &mut Self| &mut this.$($place)+,
        )
    }};
}
pub use crate::bind;

/// A place of type `T` in a widget of type `W`: the source of truth
/// for an `ObservableProperty` of another widget that `W` builds.
///
/// It's normally created with `bind!` and passed to the `bind_<property>` method
/// that `#[derive(Widget)]` generates for each observable property.
pub struct Bind<W, T> {
    /// The value that the place has now.
    value: T,
    place: Box<PlaceFn<W, T>>,
}

/// Returns the place in a widget.
type PlaceFn<W, T> = dyn Fn(&mut W) -> &mut T + Send + Sync;

impl<W: Widget, T: Clone + 'static> Bind<W, T> {
    /// Creates a binding from the current value of a place and a function
    /// that returns this place in the widget.
    pub fn new(value: &T, place: impl Fn(&mut W) -> &mut T + Send + Sync + 'static) -> Self {
        Self {
            value: value.clone(),
            place: Box::new(place),
        }
    }

    /// The value that the place had when the binding was created.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Returns an event handler that stores the data of the event in the widget.
    pub fn into_handler(self) -> impl Handler<W, T> {
        move |widget: &mut W, event: Event<'_, T>| {
            *(self.place)(widget) = event.into_data();
            Ok(())
        }
    }

    /// Returns a handler of events with optional data that stores the data
    /// in the widget if there is any, and does nothing otherwise. It's for a property
    /// of type `Option<T>` bound to a place of type `T` (see `RadioGroup::bind_some_value`).
    pub fn into_some_handler(self) -> impl Handler<W, Option<T>> {
        move |widget: &mut W, event: Event<'_, Option<T>>| {
            if let Some(value) = event.into_data() {
                *(self.place)(widget) = value;
            }
            Ok(())
        }
    }
}

impl<W, T: Debug> Debug for Bind<W, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bind")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
