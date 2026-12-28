//! References to widgets: a way to link widgets together and to interact between them.
//!
//! See `WidgetRef`.

use {
    crate::tree::WidgetId,
    std::{
        any::{TypeId, type_name},
        fmt::{self, Debug},
        marker::PhantomData,
        sync::atomic::{AtomicU64, Ordering},
    },
};

#[cfg(test)]
mod tests;

/// The id stored in a reference to a widget (see `WidgetRef`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum WidgetRefId {
    /// The id of a reference created with `new`: it differs from all other ids
    /// created in this process.
    Unique(u64),
    /// The id of a reference created in `Build::build`
    /// (see `BuildContext::new_ref`). It's the same each time the widget is built.
    Built {
        /// The widget that was being built.
        widget: WidgetId,
        /// The type of the widget of a `WidgetRef`. `None` for a `DynWidgetRef`.
        widget_type: Option<TypeId>,
        /// Number of the references of this type created before this one
        /// in the same call of `build`.
        index: u32,
    },
}

impl WidgetRefId {
    fn unique() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self::Unique(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// A reference to a widget of type `T`.
///
/// A reference stores an id. Copies of a reference have the same id, and references
/// are equal if their ids are. A reference is *attached* to a widget
/// with `Widget::with_ref`, and whoever has a copy of it can then refer to that widget:
///
/// - Describe another widget with it (see `WidgetWithAccessibility::with_labelled_by`):
///
///   ```ignore
///   let username_label_ref = ctx.new_ref();
///   BuildOutput::new()
///       .with_child("username_label", Label::new("Username").with_ref(username_label_ref).arc())?
///       .with_child("username", TextInput::new().with_labelled_by(username_label_ref).arc())
///   ```
///
/// - Send a call to it from an event handler (see `SystemContext::call_widget`):
///
///   ```ignore
///   event.system().call_widget(self.buddy_ref, Buddy::hello, payload);
///   ```
///
/// A reference can be passed to other widgets as the value of a property.
/// A reference with another id is another value: a widget that receives it
/// is modified, like with any other property.
///
/// There are two ways to create a reference:
///
/// - In `Build::build`, with `BuildContext::new_ref`. The id is the same each time
///   the widget is built, so the widgets that receive the reference are not modified
///   when it's built again.
/// - Anywhere else, with `new` or `default`. The id is unique, so the reference
///   must be kept, not created again each time it's needed. A widget can keep one
///   in a hidden field: `#[derive(Widget)]` initializes the field with a new reference,
///   and the persistent widget keeps it for as long as it exists. `new` must not be used
///   in `build`: the widgets that receive the reference would be modified
///   each time it's built.
///
/// The widget doesn't have to be in the same part of the tree as the widget
/// that uses the reference. A reference is meant to be attached to one widget.
/// If nothing is attached to it, whatever uses it does nothing.
///
/// `DynWidgetRef` is a reference to a widget of any type.
pub struct WidgetRef<T: ?Sized> {
    id: WidgetRefId,
    marker: PhantomData<fn() -> T>,
}

impl<T: ?Sized> WidgetRef<T> {
    /// Creates a reference with a unique id. Nothing is attached to it.
    ///
    /// The reference must be kept. In `Build::build`, use `BuildContext::new_ref` instead.
    pub fn new() -> Self {
        Self::from_id(WidgetRefId::unique())
    }

    pub(crate) fn from_id(id: WidgetRefId) -> Self {
        Self {
            id,
            marker: PhantomData,
        }
    }

    /// Creates a reference that is never attached to a widget: whatever uses it does nothing.
    /// All such references are equal.
    pub(crate) fn dangling() -> Self {
        // `WidgetRefId::unique` never returns this id.
        Self::from_id(WidgetRefId::Unique(0))
    }

    #[cfg(test)]
    pub(crate) fn id(&self) -> WidgetRefId {
        self.id
    }
}

/// Creates a reference with a unique id (see `new`).
impl<T: ?Sized> Default for WidgetRef<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: ?Sized> Clone for WidgetRef<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for WidgetRef<T> {}

/// References are equal if they have the same id.
impl<T: ?Sized> PartialEq for WidgetRef<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T: ?Sized> Eq for WidgetRef<T> {}

impl<T: ?Sized> Debug for WidgetRef<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WidgetRef<{}>({:?})", type_name::<T>(), self.id)
    }
}

/// A reference to a widget of any type. See `WidgetRef`.
///
/// It's attached to a widget with `Widget::with_dyn_ref`. A `WidgetRef` converts into it;
/// the result has the same id. In `Build::build` it's created
/// with `BuildContext::new_dyn_ref`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DynWidgetRef {
    id: WidgetRefId,
}

impl DynWidgetRef {
    /// Creates a reference with a unique id. Nothing is attached to it.
    ///
    /// The reference must be kept. In `Build::build`, use `BuildContext::new_dyn_ref`
    /// instead.
    pub fn new() -> Self {
        Self::from_id(WidgetRefId::unique())
    }

    pub(crate) fn from_id(id: WidgetRefId) -> Self {
        Self { id }
    }

    pub(crate) fn id(&self) -> WidgetRefId {
        self.id
    }
}

/// Creates a reference with a unique id (see `new`).
impl Default for DynWidgetRef {
    fn default() -> Self {
        Self::new()
    }
}

impl Debug for DynWidgetRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DynWidgetRef({:?})", self.id)
    }
}

impl<T: ?Sized> From<WidgetRef<T>> for DynWidgetRef {
    fn from(value: WidgetRef<T>) -> Self {
        Self { id: value.id }
    }
}
