//! Context passed to `Build::build`.

use {
    crate::{
        event::{EventQueueSender, WidgetGeometry, WidgetView},
        tree::WidgetId,
        widget_ref::{DynWidgetRef, WidgetRef, WidgetRefId},
    },
    std::any::TypeId,
};

#[cfg(test)]
mod tests;

/// Context of a single `Build::build` call.
///
/// It identifies the widget being built without exposing its id or key path.
/// Event handlers registered using this context are called on that widget.
pub struct BuildContext<'a> {
    target: WidgetId,
    queue: &'a EventQueueSender,
    /// What the layout knows about the widget being built. `None` if the widget
    /// is built by something that doesn't have a layout.
    view: Option<&'a dyn WidgetView>,
    /// Numbers of the references created with this context, by the type of the widget
    /// of the reference (see `WidgetRefId::Built`).
    ref_counts: Vec<(Option<TypeId>, u32)>,
}

impl<'a> BuildContext<'a> {
    /// Creates a context that doesn't give access to the geometry of the widget.
    #[cfg(test)]
    pub(crate) fn new(target: WidgetId, queue: &'a EventQueueSender) -> Self {
        Self {
            target,
            queue,
            view: None,
            ref_counts: Vec::new(),
        }
    }

    /// Creates a context for the widget that `view` describes.
    pub(crate) fn with_view(
        target: WidgetId,
        queue: &'a EventQueueSender,
        view: &'a dyn WidgetView,
    ) -> Self {
        Self {
            target,
            queue,
            view: Some(view),
            ref_counts: Vec::new(),
        }
    }

    /// The widget being built.
    pub(crate) fn target(&self) -> WidgetId {
        self.target
    }

    /// The queue that receives handler calls when an event is emitted.
    pub(crate) fn queue(&self) -> &EventQueueSender {
        self.queue
    }

    /// Creates a reference to a widget of type `T` (see `WidgetRef`), to be attached
    /// to a widget that is being built and passed to the others.
    ///
    /// The id of the reference is the same each time the widget is built, so the widgets
    /// that receive the reference are not modified when it's built again.
    /// The id is determined by the widget being built, by `T` and by the number
    /// of the references to `T` created with this context before: `build` should create
    /// its references in the same order each time.
    ///
    /// If the order or number of refs created during `build()` is changed, the affected
    /// widgets will be refreshed.
    ///
    /// A reference created with `WidgetRef::new` must not be used in `build`:
    /// its id is new each time, so it would cause all affected widgets to refresh on every build.
    pub fn new_ref<T: ?Sized + 'static>(&mut self) -> WidgetRef<T> {
        WidgetRef::from_id(self.new_ref_id(Some(TypeId::of::<T>())))
    }

    /// Creates a reference to a widget of any type (see `DynWidgetRef`).
    /// See `new_ref`: the references created with this function are counted separately.
    pub fn new_dyn_ref(&mut self) -> DynWidgetRef {
        DynWidgetRef::from_id(self.new_ref_id(None))
    }

    fn new_ref_id(&mut self, widget_type: Option<TypeId>) -> WidgetRefId {
        let position = self
            .ref_counts
            .iter()
            .position(|(existing, _)| *existing == widget_type);
        let position = position.unwrap_or_else(|| {
            self.ref_counts.push((widget_type, 0));
            self.ref_counts.len() - 1
        });
        let count = &mut self.ref_counts[position].1;
        let index = *count;
        *count += 1;
        WidgetRefId::Built {
            widget: self.target,
            widget_type,
            index,
        }
    }

    /// Size of the widget being built and the positions of its children,
    /// as of the last calculation of the layout.
    ///
    /// Returns `None` if the widget is not in the layout. This can happen when
    /// the layout is not calculated yet
    /// (which is always the case when the widget is built for the first time),
    /// the widget is hidden or it's not in a window.
    ///
    /// The system remembers what `build` has read from the geometry, including
    /// that it was not available. When the layout is calculated and any of that
    /// is different, the widget is built again. A widget that doesn't use this function
    /// is not built again because of the layout. The output of `build` should only
    /// depend on the geometry in a way that settles: for example, it must not
    /// change the size of the widget depending on the size of the widget.
    pub fn geometry(&self) -> Option<WidgetGeometry<'a>> {
        WidgetGeometry::new(self.view?)
    }
}
