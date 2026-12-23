//! Context passed to `Build::build`.

use crate::declarative::{event::EventQueueSender, tree::WidgetId};

/// Context of a single `Build::build` call.
///
/// It identifies the widget being built without exposing its id or key path.
/// Event handlers registered using this context are called on that widget.
pub struct BuildContext<'a> {
    target: WidgetId,
    queue: &'a EventQueueSender,
}

impl<'a> BuildContext<'a> {
    pub(crate) fn new(target: WidgetId, queue: &'a EventQueueSender) -> Self {
        Self { target, queue }
    }

    /// The widget being built.
    pub(crate) fn target(&self) -> WidgetId {
        self.target
    }

    /// The queue that receives handler calls when an event is emitted.
    pub(crate) fn queue(&self) -> &EventQueueSender {
        self.queue
    }
}
