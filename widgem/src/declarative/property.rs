//! Optional widget properties.

use {
    crate::declarative::widget::UpdateFlags,
    std::fmt::{self, Debug},
};

#[cfg(test)]
mod tests;

/// An optional property of a widget.
///
/// A property is *specified* if its value was set by the code that constructed the widget
/// (using a `with_` setter). A specified property is controlled by that code
/// and cannot be changed by the widget itself.
///
/// An *unspecified* property starts with its default value
/// and may be changed by the widget in response to events.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Property<T> {
    value: T,
    is_specified: bool,
}

/// Formats as `Specified(value)` or `Unspecified(value)`.
impl<T: Debug> Debug for Property<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = if self.is_specified {
            "Specified"
        } else {
            "Unspecified"
        };
        f.debug_tuple(name).field(&self.value).finish()
    }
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

    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn is_specified(&self) -> bool {
        self.is_specified
    }

    /// Sets the value if the property is unspecified. Returns whether the value was set.
    ///
    /// This should be used by the widget to change its own property.
    pub fn set_if_unspecified(&mut self, value: T) -> bool {
        if self.is_specified {
            return false;
        }
        self.value = value;
        true
    }

    /// Updates the property of a persistent widget (`self`)
    /// from the same property of a newly rendered widget (`new`).
    ///
    /// - If `new` is specified, its value is taken.
    /// - If `self` was specified and `new` is not, the property is reset to the default value
    ///   (which is the value of `new`).
    /// - If both are unspecified, the current value is retained.
    ///
    /// Returns `UpdateFlags::data_modified` if the property was modified.
    pub fn reconcile(&mut self, new: Self) -> UpdateFlags
    where
        T: PartialEq,
    {
        if !new.is_specified && !self.is_specified {
            return UpdateFlags::empty();
        }
        let modified = *self != new;
        *self = new;
        if modified {
            UpdateFlags::data_modified
        } else {
            UpdateFlags::empty()
        }
    }
}
