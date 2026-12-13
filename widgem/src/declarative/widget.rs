//! The `Widget` trait and the type-erased widget container.

use {
    crate::declarative::{children::Children, render_context::RenderContext},
    std::{
        any::Any,
        fmt::{self, Debug},
        ops::{Deref, DerefMut},
    },
};

#[cfg(test)]
mod tests;

/// A piece of UI: a struct containing properties and internal state.
///
/// Widget values are created using the builder pattern and returned from `render` functions.
/// Such values are ephemeral: they are used to create or update persistent widgets
/// that have the same type.
pub trait Widget: Any + Debug {
    /// Returns `false` for atomic widgets, i.e. widgets that are not expanded any further.
    ///
    /// The result may only depend on the type of the widget: it must be the same
    /// for all values of the type and must not change over time.
    /// It is read once, when the widget is added to the persistent tree.
    fn can_render(&self) -> bool {
        true
    }

    /// Returns the content of this widget.
    ///
    /// The implementation should be deterministic
    /// and should only use the widget's fields and the context.
    ///
    /// If an error is returned, it is logged as a warning, and the widgets
    /// previously derived from this widget are left unchanged.
    ///
    /// Atomic widgets are never rendered; their implementation returns an error.
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox>;

    /// Updates this persistent widget from a newly rendered widget.
    ///
    /// Required properties are overwritten, optional properties are reconciled,
    /// internal state is retained.
    ///
    /// If `new` has a different type, it is returned back as an error and `self` is unchanged.
    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox>;

    /// Returns a copy of this widget.
    fn clone_box(&self) -> WidgetBox;

    /// Moves the children out of this widget, leaving it without children.
    ///
    /// Only atomic widgets that can have children return `Some`
    /// (even if there are currently no children). The render pass uses it to turn
    /// the children of a persistent widget into separate persistent widgets.
    fn take_children(&mut self) -> Option<Children> {
        None
    }

    /// Erases the type of the widget.
    fn boxed(self) -> WidgetBox
    where
        Self: Sized,
    {
        WidgetBox(Box::new(self))
    }
}

/// A widget of any type.
pub struct WidgetBox(Box<dyn Widget>);

impl WidgetBox {
    /// Returns `true` if the contained widget has type `W`.
    pub fn is<W: Widget>(&self) -> bool {
        self.as_any().is::<W>()
    }

    pub fn downcast_ref<W: Widget>(&self) -> Option<&W> {
        self.as_any().downcast_ref()
    }

    pub fn downcast_mut<W: Widget>(&mut self) -> Option<&mut W> {
        let any: &mut dyn Any = &mut *self.0;
        any.downcast_mut()
    }

    /// Extracts the contained widget if it has type `W`. Otherwise, returns `self` back.
    pub fn downcast<W: Widget>(self) -> Result<Box<W>, WidgetBox> {
        if !self.is::<W>() {
            return Err(self);
        }
        let any: Box<dyn Any> = self.0;
        match any.downcast() {
            Ok(widget) => Ok(widget),
            // A failed `Box<dyn Any>::downcast` cannot be turned back into a `WidgetBox`,
            // so the type is checked beforehand.
            Err(_) => unreachable!("widget type was checked"),
        }
    }

    // Note: calling `type_id()` or `is()` directly on a `Box` would inspect the box itself,
    // so always go through an explicit `&dyn Any`.
    fn as_any(&self) -> &dyn Any {
        &*self.0
    }
}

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
