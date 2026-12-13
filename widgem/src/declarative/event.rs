//! Events: emitters stored in source widgets, receivers registered in `render`,
//! and the queue of pending handler calls.

use {
    crate::declarative::{render_context::RenderContext, tree::WidgetId, widget::Widget},
    crossbeam_channel::{Sender, TrySendError},
    std::{
        any::type_name,
        fmt::{self, Debug},
        marker::PhantomData,
        sync::Arc,
    },
    tracing::{error, warn},
};

#[cfg(test)]
mod tests;

/// An occurrence of an event, as passed to an event handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event<E> {
    data: E,
}

impl<E> Event<E> {
    pub fn new(data: E) -> Self {
        Self { data }
    }

    pub fn data(&self) -> &E {
        &self.data
    }

    pub fn into_data(self) -> E {
        self.data
    }
}

type QueuedFn = Box<dyn FnOnce(&mut dyn Widget) + Send>;

/// A pending call of an event handler.
pub struct QueuedCall {
    target: WidgetId,
    call: QueuedFn,
}

impl QueuedCall {
    /// The widget that must be passed to `invoke`.
    pub fn target(&self) -> WidgetId {
        self.target
    }

    /// Calls the handler on the target widget.
    ///
    /// Failures are logged and otherwise ignored: an error returned by the handler
    /// is logged as a warning, and if the type of `widget` is not the type the handler
    /// was registered for, an error is logged and the handler is not called.
    pub fn invoke(self, widget: &mut dyn Widget) {
        (self.call)(widget);
    }
}

impl Debug for QueuedCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueuedCall")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

/// Capacity of the event queue of an application.
pub const DEFAULT_EVENT_QUEUE_CAPACITY: usize = 1024;

/// Creates a queue of pending event handler calls that holds at most `capacity` calls.
///
/// Emitting an event only adds calls to the queue through the sending side.
/// The owner of the receiving side takes them out, in the order the events were emitted,
/// and invokes them.
pub fn event_queue(capacity: usize) -> (EventQueueSender, EventQueueReceiver) {
    let (sender, receiver) = crossbeam_channel::bounded(capacity);
    (EventQueueSender(sender), EventQueueReceiver(receiver))
}

/// Sending side of the event queue. Clones add to the same queue.
#[derive(Clone)]
pub struct EventQueueSender(Sender<QueuedCall>);

impl EventQueueSender {
    /// Adds a call of `call` on the widget `target` to the end of the queue.
    ///
    /// If the queue is full or its receiving side no longer exists,
    /// a warning is logged and the call is discarded.
    pub fn push(&self, target: WidgetId, call: impl FnOnce(&mut dyn Widget) + Send + 'static) {
        let call = QueuedCall {
            target,
            call: Box::new(call),
        };
        match self.0.try_send(call) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                warn!(id = %target, "event queue is full, event discarded");
            }
            Err(TrySendError::Disconnected(_)) => {
                warn!(id = %target, "event queue is closed, event discarded");
            }
        }
    }
}

impl Debug for EventQueueSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventQueueSender").finish_non_exhaustive()
    }
}

/// Receiving side of the event queue.
pub struct EventQueueReceiver(crossbeam_channel::Receiver<QueuedCall>);

impl EventQueueReceiver {
    /// Removes the oldest call from the queue.
    pub fn pop(&self) -> Option<QueuedCall> {
        self.0.try_recv().ok()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Maximum number of calls in the queue.
    pub fn capacity(&self) -> usize {
        self.0.capacity().unwrap_or(usize::MAX)
    }
}

impl Debug for EventQueueReceiver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventQueueReceiver")
            .field("len", &self.len())
            .finish()
    }
}

type ReceiverFn<E> = dyn Fn(&mut dyn Widget, Event<E>) + Send + Sync;

/// A registered event handler: what to call and on which widget.
pub struct Receiver<E> {
    target: WidgetId,
    queue: EventQueueSender,
    call: Arc<ReceiverFn<E>>,
}

impl<E: Send + 'static> Receiver<E> {
    fn send(&self, data: E) {
        let call = self.call.clone();
        self.queue
            .push(self.target, move |widget| call(widget, Event::new(data)));
    }
}

impl<E> Clone for Receiver<E> {
    fn clone(&self) -> Self {
        Self {
            target: self.target,
            queue: self.queue.clone(),
            call: self.call.clone(),
        }
    }
}

/// An event of a widget: the list of receivers registered for it.
///
/// A widget that can emit an event stores an `EventEmitter` in a field,
/// offers an `on_<event>` builder method that calls `add_handler`,
/// and calls `update` with the new value in `Widget::update`.
///
/// A widget knows nothing about the receivers of its events, so replacing them
/// does not count as a modification of the widget.
pub struct EventEmitter<E> {
    receivers: Vec<Receiver<E>>,
}

impl<E> EventEmitter<E> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `handler` for this event.
    ///
    /// `ctx` identifies the widget being rendered, which is the one that receives the event.
    /// The handler is either a method of that widget (`Self::handler`,
    /// taking `Event<E>` and returning `anyhow::Result<()>`)
    /// or another event of that widget (`EventEmitter::forward(|this: &Self| &this.event)`).
    pub fn add_handler<M>(&mut self, ctx: &RenderContext<'_>, handler: impl Handler<E, M>) {
        self.receivers.extend(handler.into_receivers(ctx));
    }

    /// Replaces the receivers with the receivers of `new`.
    ///
    /// To be called from `Widget::update`. This does not make the widget modified:
    /// its render cannot depend on the receivers.
    pub fn update(&mut self, new: &Self) {
        self.receivers.clone_from(&new.receivers);
    }

    /// Returns a handler that emits another event of the widget being rendered
    /// with the same data.
    ///
    /// `emitter` returns that event from the widget. The handler is called
    /// on the widget like any other handler and emits the event the widget has
    /// at that moment, so it never uses outdated receivers.
    pub fn forward<W>(emitter: fn(&W) -> &EventEmitter<E>) -> Forward<E, W> {
        Forward(emitter)
    }

    /// For debug output and tests only: widgets must not depend on their receivers.
    pub(crate) fn receiver_count(&self) -> usize {
        self.receivers.len()
    }
}

impl<E: Clone + Send + 'static> EventEmitter<E> {
    /// Schedules a call of every registered receiver.
    ///
    /// Calls that do not fit into the event queue are discarded with a warning.
    pub fn emit(&self, data: E) {
        for receiver in &self.receivers {
            receiver.send(data.clone());
        }
    }
}

impl<E> Default for EventEmitter<E> {
    fn default() -> Self {
        Self {
            receivers: Vec::new(),
        }
    }
}

impl<E> Clone for EventEmitter<E> {
    fn clone(&self) -> Self {
        Self {
            receivers: self.receivers.clone(),
        }
    }
}

impl<E> Debug for EventEmitter<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventEmitter")
            .field("receivers", &self.receivers.len())
            .finish()
    }
}

/// Something that can be registered as a handler of an event with data `E`.
///
/// `M` only tells the implementations apart; it is always inferred.
pub trait Handler<E, M> {
    fn into_receivers(self, ctx: &RenderContext<'_>) -> Vec<Receiver<E>>;
}

/// Marks the `Handler` implementation for functions taking `&mut W` and the event.
pub struct MethodMarker<W>(PhantomData<fn(W)>);

/// A method of the widget being rendered (or any function with the same signature).
///
/// If the handler returns an error, it is logged as a warning.
impl<E, W, F> Handler<E, MethodMarker<W>> for F
where
    E: 'static,
    W: Widget,
    F: Fn(&mut W, Event<E>) -> anyhow::Result<()> + Send + Sync + 'static,
{
    fn into_receivers(self, ctx: &RenderContext<'_>) -> Vec<Receiver<E>> {
        let id = ctx.target();
        let call = move |widget: &mut dyn Widget, event: Event<E>| {
            let Some(widget) = widget.downcast_mut::<W>() else {
                error!(
                    %id,
                    "event handler expects a widget of type {}, got {widget:?}",
                    type_name::<W>()
                );
                return;
            };
            if let Err(error) = self(widget, event) {
                warn!(%id, "event handler failed: {error:#}");
            }
        };
        vec![Receiver {
            target: id,
            queue: ctx.queue().clone(),
            call: Arc::new(call),
        }]
    }
}

/// A handler that emits another event of the widget being rendered with the same data.
/// See `EventEmitter::forward`.
pub struct Forward<E, W>(fn(&W) -> &EventEmitter<E>);

/// Marks the `Handler` implementation for `Forward`.
pub struct ForwardMarker;

impl<E, W> Handler<E, ForwardMarker> for Forward<E, W>
where
    E: Clone + Send + 'static,
    W: Widget,
{
    fn into_receivers(self, ctx: &RenderContext<'_>) -> Vec<Receiver<E>> {
        let emitter = self.0;
        let handler = move |widget: &mut W, event: Event<E>| {
            emitter(widget).emit(event.into_data());
            Ok(())
        };
        Handler::<E, MethodMarker<W>>::into_receivers(handler, ctx)
    }
}
