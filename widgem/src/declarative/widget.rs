//! The `Widget` trait and the type-erased widget containers.

use {
    crate::declarative::{
        children::Children,
        input::{KeyEvents, MouseEvents},
        render_context::RenderContext,
    },
    bitflags::bitflags,
    std::{
        any::Any,
        error::Error,
        fmt::{self, Debug, Display},
        ops::{Deref, DerefMut},
        sync::Arc,
    },
};

#[cfg(test)]
mod tests;

/// Derives `Render` for an atomic widget (a struct marked with `#[flags(atomic)]`).
pub use widgem_macros::Render;
/// Derives `Widget` and generates the constructor, property and event methods of a widget.
///
/// See the documentation of the macro for the supported field kinds and attributes.
pub use widgem_macros::Widget;

bitflags! {
    /// Static properties of a widget type. See `Widget::flags`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct WidgetFlags: u32 {
        /// The widget is atomic: it is not expanded any further, so it is never rendered.
        const atomic = 1;
    }
}

/// The hand-written part of a widget: the function that produces its content.
///
/// This is a supertrait of `Widget`, so `render` can be called on any widget.
pub trait Render {
    /// Returns the content of this widget.
    ///
    /// The implementation should be deterministic
    /// and should only use the widget's fields and the context.
    ///
    /// If an error is returned, it is logged as a warning, and the widgets
    /// previously derived from this widget are left unchanged.
    ///
    /// Atomic widgets are never rendered; their implementation returns an error.
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc>;
}

/// A piece of UI: a struct containing properties and internal state.
///
/// Widget values are created using the builder pattern and returned from `render` functions.
/// Such *rendered* values are immutable and shared (see `WidgetArc`). They are used
/// to create or update *persistent* widgets of the same type (see `WidgetBox`),
/// which keep their state and can be changed in response to events.
///
/// A widget type implements `Render` by hand. `Widget` itself is normally implemented
/// with `#[derive(Widget)]`, which also generates `new`, getters, `with_<property>`,
/// `on_<event>` and `forward_<event>` functions from the fields of the struct.
/// Atomic widgets and widgets that need a custom `update` implement `Widget` by hand.
///
/// An atomic widget has the `atomic` flag (`#[flags(atomic)]`) and derives `Render`.
pub trait Widget: Render + Any + Debug + Send + Sync {
    /// Returns the flags of this widget.
    ///
    /// The result may only depend on the type of the widget: it must be the same
    /// for all values of the type and must not change over time.
    /// It is read once, when the widget is added to the persistent tree.
    ///
    /// `#[derive(Widget)]` returns the flags listed in the `#[flags(..)]` attribute
    /// of the struct.
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::empty()
    }

    /// Updates this persistent widget from a newly rendered widget.
    ///
    /// Required properties are overwritten, optional properties are reconciled,
    /// internal state is retained.
    ///
    /// Returns `true` if `self` should be re-rendered, i.e. if anything that can affect
    /// the output of `render` or the children of this widget is not the same as before.
    /// The render pass does not process a widget that has not been modified.
    ///
    /// If `new` has a different type, an error is returned and `self` is unchanged.
    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch>;

    /// Returns a new persistent widget that is a copy of this widget.
    fn clone_box(&self) -> WidgetBox;

    /// Returns a copy of the children of this widget.
    ///
    /// Only atomic widgets that can have children return `Some`
    /// (even if there are currently no children). The render pass creates
    /// or updates a separate persistent widget for each of the children.
    fn children(&self) -> Option<Children> {
        None
    }

    /// Returns the mouse events of this widget.
    ///
    /// Only atomic widgets that are visible return `Some`.
    fn mouse_events(&self) -> Option<&MouseEvents> {
        None
    }

    /// Returns the keyboard events of this widget.
    ///
    /// Only atomic widgets that handle the keyboard return `Some`.
    fn key_events(&self) -> Option<&KeyEvents> {
        None
    }

    /// Erases the type of the widget, producing a persistent, mutable widget.
    fn boxed(self) -> WidgetBox
    where
        Self: Sized,
    {
        WidgetBox(Box::new(self))
    }

    /// Erases the type of the widget, producing a rendered, immutable widget.
    fn arc(self) -> WidgetArc
    where
        Self: Sized,
    {
        WidgetArc(Arc::new(self))
    }
}

impl dyn Widget {
    /// Returns `true` if the widget has type `W`.
    pub fn is<W: Widget>(&self) -> bool {
        let any: &dyn Any = self;
        any.is::<W>()
    }

    pub fn downcast_ref<W: Widget>(&self) -> Option<&W> {
        let any: &dyn Any = self;
        any.downcast_ref()
    }

    pub fn downcast_mut<W: Widget>(&mut self) -> Option<&mut W> {
        let any: &mut dyn Any = self;
        any.downcast_mut()
    }
}

/// Sets `current` to `new` if they differ. Returns `true` if `current` was modified.
///
/// This is a helper for implementing `Widget::update`.
pub fn update_field<T: Clone + PartialEq>(current: &mut T, new: &T) -> bool {
    if current == new {
        return false;
    }
    current.clone_from(new);
    true
}

/// Error of `Widget::update`: the new widget has a different type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeMismatch;

impl Display for TypeMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("widget type mismatch")
    }
}

impl Error for TypeMismatch {}

/// A persistent widget of any type: owned and mutable.
///
/// This is how widgets are stored in the persistent tree.
/// Cloning creates an independent copy of the widget.
pub struct WidgetBox(Box<dyn Widget>);

impl Deref for WidgetBox {
    type Target = dyn Widget;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl DerefMut for WidgetBox {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

impl Clone for WidgetBox {
    fn clone(&self) -> Self {
        self.0.clone_box()
    }
}

impl Debug for WidgetBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A rendered widget of any type: shared and immutable.
///
/// This is what `Render::render` returns and what container widgets store as their children.
/// Cloning is cheap: the copies refer to the same widget.
#[derive(Clone)]
pub struct WidgetArc(Arc<dyn Widget>);

impl WidgetArc {
    /// Returns `true` if `self` and `other` refer to the same widget,
    /// i.e. one of them is a clone of the other.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for WidgetArc {
    type Target = dyn Widget;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl Debug for WidgetArc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
