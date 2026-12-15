//! Context passed to `Render::render`.

use crate::declarative::{event::EventQueueSender, tree::WidgetId};

/// Context of a single `Render::render` call.
///
/// It identifies the widget being rendered without exposing its id or key path.
/// Event handlers registered using this context are called on that widget.
pub struct RenderContext<'a> {
    target: WidgetId,
    queue: &'a EventQueueSender,
}

impl<'a> RenderContext<'a> {
    pub(crate) fn new(target: WidgetId, queue: &'a EventQueueSender) -> Self {
        Self { target, queue }
    }

    /// The widget being rendered.
    pub(crate) fn target(&self) -> WidgetId {
        self.target
    }

    /// The queue that receives handler calls when an event is emitted.
    pub(crate) fn queue(&self) -> &EventQueueSender {
        self.queue
    }
}
