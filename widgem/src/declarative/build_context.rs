//! Context passed to `Build::build`.

use crate::declarative::{
    event::{EventQueueSender, WidgetGeometry, WidgetView},
    tree::WidgetId,
};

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
}

impl<'a> BuildContext<'a> {
    /// Creates a context that doesn't give access to the geometry of the widget.
    #[cfg(test)]
    pub(crate) fn new(target: WidgetId, queue: &'a EventQueueSender) -> Self {
        Self {
            target,
            queue,
            view: None,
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
