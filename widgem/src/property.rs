//! Widget properties.

use {
    crate::{
        bind::Bind,
        build_context::BuildContext,
        event::{EventEmitter, Handler},
        widget::{UpdateFlags, Widget},
    },
    std::fmt::{self, Debug},
};

#[cfg(test)]
mod tests;

/// A property of a widget that is only changed by the code that builds the widget.
/// See `ObservableProperty` for a property that can also be changed by the user.
///
/// A property is *specified* if its value was set by that code: with an argument of `new`
/// if the property is required, or with a `with_` method if it's optional.
/// Otherwise it has its default value.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Property<T> {
    value: T,
    is_specified: bool,
}

/// Formats as `Specified(value)` or `Unspecified(value)`.
impl<T: Debug> Debug for Property<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_property(&self.value, self.is_specified, f)
    }
}

fn fmt_property(value: &dyn Debug, is_specified: bool, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let name = if is_specified {
        "Specified"
    } else {
        "Unspecified"
    };
    f.debug_tuple(name).field(value).finish()
}

impl<T> Property<T> {
    /// Creates a property with a value set by the widget's creator.
    pub fn specified(value: T) -> Self {
        Self {
            value,
            is_specified: true,
        }
    }

    /// Creates a property that was not set by the widget's creator.
    /// `value` is the default value of the property.
    pub fn unspecified(value: T) -> Self {
        Self {
            value,
            is_specified: false,
        }
    }

    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn is_specified(&self) -> bool {
        self.is_specified
    }

    /// Specifies the value. To be called from a builder method of the widget.
    pub fn specify(&mut self, value: T) {
        *self = Self::specified(value);
    }

    /// Updates the property of a persistent widget (`self`)
    /// from the same property of a newly built widget (`new`).
    ///
    /// A property that is no longer specified is reset to its default value,
    /// which is the value of `new`.
    ///
    /// Returns `UpdateFlags::data_modified` if the property was modified.
    pub fn update(&mut self, new: &Self) -> UpdateFlags
    where
        T: Clone + PartialEq,
    {
        if self == new {
            return UpdateFlags::empty();
        }
        self.clone_from(new);
        UpdateFlags::data_modified
    }
}

/// A property of a widget that can be changed by the user.
///
/// It's always optional. It's *specified* if its value was set by the code
/// that builds the widget (the owner) using a `with_` or `bind_` method.
/// The value of a specified property is controlled by the owner:
/// it only changes when the owner builds the widget with another value.
/// An *unspecified* property starts with its default value and may be changed
/// by the widget itself. A property that is no longer specified is reset
/// to its default value.
///
/// The property has two events. `#[derive(Widget)]` generates a builder method
/// for each of them:
///
/// - `on_<property>_changed`: the value has changed, whatever the reason.
///   It allows to know the current value of the property.
/// - `on_<property>_change_requested`: the user wants to change a specified property.
///   The value has not changed yet: the owner may specify the requested value, another value,
///   or keep the current one. It allows the owner to be the source of truth for the value.
///   This event is never emitted for an unspecified property.
///
/// If the owner stores the value and accepts all changes, it can use the generated
/// `bind_<property>` method (see `bind!`). It specifies the value and handles
/// `<property>_change_requested`.
#[derive(Clone)]
pub struct ObservableProperty<T> {
    value: T,
    is_specified: bool,
    /// The value that `change_requested` was emitted with last. It's removed
    /// when the owner updates the property: that is the response to the request.
    /// Always `None` if the property is not specified.
    requested: Option<T>,
    changed: EventEmitter<T>,
    change_requested: EventEmitter<T>,
}

/// Formats as `Specified(value)` or `Unspecified(value)`.
impl<T: Debug> Debug for ObservableProperty<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_property(&self.value, self.is_specified, f)
    }
}

/// Creates an unspecified property.
impl<T: Default> Default for ObservableProperty<T> {
    fn default() -> Self {
        Self::unspecified(T::default())
    }
}

impl<T> ObservableProperty<T> {
    /// Creates a property that was not set by the widget's creator.
    /// `value` is the default value of the property.
    pub fn unspecified(value: T) -> Self {
        Self {
            value,
            is_specified: false,
            requested: None,
            changed: EventEmitter::new(),
            change_requested: EventEmitter::new(),
        }
    }

    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn is_specified(&self) -> bool {
        self.is_specified
    }

    /// Specifies the value without emitting events.
    /// To be called from a builder method of the widget.
    pub fn specify(&mut self, value: T) {
        self.value = value;
        self.is_specified = true;
    }

    /// Registers a handler of the event emitted when the value changes.
    pub fn add_changed_handler<W: Widget>(
        &mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, T>,
    ) where
        T: 'static,
    {
        self.changed.add_handler(ctx, handler);
    }

    /// Registers a handler of the event emitted when the user wants to change
    /// the specified value.
    pub fn add_change_requested_handler<W: Widget>(
        &mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, T>,
    ) where
        T: 'static,
    {
        self.change_requested.add_handler(ctx, handler);
    }

    /// Creates a property bound to the widget being built (see `bind`).
    pub fn bound<W: Widget>(ctx: &BuildContext<'_>, bind: Bind<W, T>) -> Self
    where
        T: Clone + 'static,
    {
        let mut property = Self::unspecified(bind.value().clone());
        property.bind(ctx, bind);
        property
    }

    /// Specifies the value stored in the widget being built and registers a handler
    /// of `change_requested` that stores the requested value there.
    pub fn bind<W: Widget>(&mut self, ctx: &BuildContext<'_>, bind: Bind<W, T>)
    where
        T: Clone + 'static,
    {
        self.specify(bind.value().clone());
        self.add_change_requested_handler(ctx, bind.into_handler());
    }
}

impl<T: Clone + PartialEq + Send + 'static> ObservableProperty<T> {
    /// Changes the value on behalf of the user. To be called by a persistent widget
    /// for its own property.
    ///
    /// - If the property is unspecified, sets the value and emits `changed`.
    /// - If it's specified, only emits `change_requested`.
    ///
    /// Does nothing if the property already has this value or, if a change
    /// has been requested since the last `update`, if the last requested value is the same.
    pub fn set_or_emit(&mut self, value: T) {
        if *self.requested.as_ref().unwrap_or(&self.value) == value {
            return;
        }
        if self.is_specified {
            self.requested = Some(value.clone());
            self.change_requested.emit(value);
        } else {
            self.value = value.clone();
            self.changed.emit(value);
        }
    }

    /// Updates the property of a persistent widget (`self`)
    /// from the same property of a newly built widget (`new`).
    ///
    /// - The event handlers are replaced with the handlers of `new`.
    /// - If `new` is specified, its value is taken.
    /// - If `self` was specified and `new` is not, the property is reset to the default value,
    ///   which is the value of `new`.
    /// - If both are unspecified, the current value is retained.
    ///
    /// If the value becomes different, `changed` is emitted.
    /// `change_requested` is never emitted.
    ///
    /// Returns `UpdateFlags::data_modified` if the value was modified, or if the property
    /// has become specified or unspecified.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.changed.update(&new.changed);
        self.change_requested.update(&new.change_requested);
        // If a change was requested, this is the response to it.
        self.requested = None;
        let takes_value = self.is_specified || new.is_specified;
        let mut is_modified = self.is_specified != new.is_specified;
        self.is_specified = new.is_specified;
        if takes_value && self.value != new.value {
            self.value.clone_from(&new.value);
            self.changed.emit(new.value.clone());
            is_modified = true;
        }
        if is_modified {
            UpdateFlags::data_modified
        } else {
            UpdateFlags::empty()
        }
    }
}
