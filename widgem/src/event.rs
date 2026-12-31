//! Events: emitters stored in source widgets, receivers registered in `build`,
//! and the queue of pending handler calls.

use {
    crate::{
        build_context::BuildContext,
        key::Key,
        style::WidgetStyle,
        system::{System, SystemContext},
        tree::WidgetId,
        types::{Point, Rect, Size},
        widget::{UpdateFlags, Widget},
        widget_ref::WidgetRefId,
    },
    anyhow::bail,
    crossbeam_channel::{Sender, TrySendError},
    std::{
        any::type_name,
        fmt::{self, Debug, Display},
        sync::Arc,
    },
    tracing::{error, warn},
};

#[cfg(test)]
mod tests;

/// What the system knows about a widget that handles an event or is being built,
/// apart from the widget itself: its style and where the layout has put it
/// and its children.
///
/// It's as of the last calculation of the styles and the layout.
pub(crate) trait WidgetView {
    /// Style of the widget. `None` if it's not calculated yet or not available.
    fn style(&self) -> Option<WidgetStyle<'_>>;

    /// Size of the widget. `None` if the widget is not in the layout.
    fn size(&self) -> Option<Size>;

    /// Whether the widget is in the layout.
    fn is_arranged(&self) -> bool {
        self.size().is_some()
    }

    /// The area of the widget inside its paddings and its border, in the coordinates
    /// of the widget. `None` if the widget is not in the layout.
    fn content_rect(&self) -> Option<Rect>;

    /// Position and size of the child with this key in the coordinates of the widget.
    /// `None` if there is no such child or it's not in the layout.
    fn child_rect(&self, key: &Key) -> Option<Rect>;

    /// Size of the child with this key.
    /// `None` if there is no such child or it's not in the layout.
    fn child_size(&self, key: &Key) -> Option<Size> {
        Some(self.child_rect(key)?.size())
    }

    /// Position of the top left corner of the widget in the coordinates of its window.
    /// `None` if the widget is not in the layout or if it's not available.
    fn pos_in_window(&self) -> Option<Point> {
        None
    }

    /// Position and size of the content area of the window of the widget on the desktop
    /// (see `Window::inner_position`). `None` if the position of the window
    /// is not known, the window is not in the layout, or it's not available.
    fn window_rect_on_desktop(&self) -> Option<Rect> {
        None
    }
}

/// Where the layout has put the widgets of a tree.
pub(crate) trait GeometrySource {
    /// Size of the widget. `None` if the widget is not in the layout.
    fn size(&self, id: WidgetId) -> Option<Size>;

    /// Position and size of the widget in the coordinates of its parent.
    /// `None` if the widget is not in the layout.
    fn rect(&self, id: WidgetId) -> Option<Rect>;

    /// The area of the widget inside its paddings and its border, in the coordinates
    /// of the widget. `None` if the widget is not in the layout.
    fn content_rect(&self, id: WidgetId) -> Option<Rect>;
}

/// What an event is created from, besides its data: the global state of the application
/// and what the system knows about the widget that handles the event.
pub(crate) struct EventContext<'a> {
    pub system: &'a mut System,
    /// `None` if the handler is called by something that doesn't have the styles
    /// and the layout, or before they can exist.
    pub view: Option<&'a dyn WidgetView>,
}

impl<'a> EventContext<'a> {
    /// Creates a context that only gives access to `system`.
    fn without_view(system: &'a mut System) -> Self {
        Self { system, view: None }
    }
}

/// Size of a widget and the positions of its children, as calculated by the layout.
/// See `Event::geometry` and `BuildContext::geometry`.
#[derive(Clone, Copy)]
pub struct WidgetGeometry<'a> {
    view: &'a dyn WidgetView,
}

impl<'a> WidgetGeometry<'a> {
    /// Returns the geometry of the widget that `view` describes,
    /// or `None` if the widget is not in the layout.
    pub(crate) fn new(view: &'a dyn WidgetView) -> Option<Self> {
        if view.is_arranged() {
            Some(Self { view })
        } else {
            None
        }
    }

    /// Size of the widget.
    pub fn size(&self) -> Size {
        self.view.size().unwrap_or_default()
    }

    /// The area of the widget inside its paddings and its border, in the coordinates
    /// of the widget: where the grid arranges the children. The paddings are the ones
    /// that are used when there is enough space.
    pub fn content_rect(&self) -> Rect {
        let whole = Rect::from_pos_size(Point::default(), self.size());
        self.view.content_rect().unwrap_or(whole)
    }

    /// Size of the child with this key.
    ///
    /// Unlike `child_rect`, it doesn't depend on the position of the child. A widget
    /// that reads the geometry in `build` is built again when what it has read
    /// changes (see `BuildContext::geometry`), so this should be preferred
    /// if the position is not needed.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn child_size(&self, key: &Key) -> Option<Size> {
        self.view.child_size(key)
    }

    /// Position and size of the child with this key in the coordinates of the widget:
    /// what the layout has chosen and `WidgetWithLayout::arrange` has changed.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn child_rect(&self, key: &Key) -> Option<Rect> {
        self.view.child_rect(key)
    }
}

impl Debug for WidgetGeometry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Reading the size here would count as a use of it (see `BuildContext::geometry`).
        f.debug_struct("WidgetGeometry").finish_non_exhaustive()
    }
}

/// An occurrence of an event, as passed to an event handler.
///
/// It contains the data sent by the emitter of the event and gives access
/// to the global state of the application, to the style of the widget
/// that handles the event and to its place in the layout.
pub struct Event<'a, E> {
    data: E,
    system: SystemContext<'a>,
    view: Option<&'a dyn WidgetView>,
}

impl<E: Debug> Debug for Event<'_, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Event")
            .field("data", &self.data)
            .field("system", &self.system)
            .field("has_view", &self.view.is_some())
            .finish()
    }
}

impl<'a, E> Event<'a, E> {
    /// Creates an event for the widget `widget_id`: the one whose handler receives it.
    /// The style and the geometry of the widget are not available from it.
    pub(crate) fn new(data: E, system: &'a mut System, widget_id: WidgetId) -> Self {
        Self::with_context(data, EventContext::without_view(system), widget_id)
    }

    /// Creates an event for the widget `widget_id`: the one whose handler receives it
    /// and that the view of `context` describes.
    pub(crate) fn with_context(data: E, context: EventContext<'a>, widget_id: WidgetId) -> Self {
        Self {
            data,
            system: SystemContext::new(context.system, widget_id),
            view: context.view,
        }
    }

    /// Style of the widget that handles the event, as of the last calculation
    /// of the styles.
    ///
    /// Returns `None` if the style is not calculated yet. It's always `None`
    /// in `Widget::update`, `Widget::added` and `Widget::removed`.
    pub fn style(&self) -> Option<WidgetStyle<'a>> {
        self.view?.style()
    }

    /// Size of the widget that handles the event and the positions of its children,
    /// as of the last calculation of the layout.
    ///
    /// Returns `None` if the widget is not in the layout: the layout is not calculated yet,
    /// the widget is hidden or it's not in a window. It's always `None`
    /// in `Widget::update`, `Widget::added` and `Widget::removed`.
    pub fn geometry(&self) -> Option<WidgetGeometry<'a>> {
        WidgetGeometry::new(self.view?)
    }

    /// Position of the top left corner of the widget that handles the event
    /// in the coordinates of its window, in physical pixels, as of the last
    /// calculation of the layout.
    ///
    /// Returns `None` when `geometry` does.
    pub fn pos_in_window(&self) -> Option<Point> {
        self.view?.pos_in_window()
    }

    /// Position of the top left corner of the widget that handles the event
    /// on the desktop, in physical pixels.
    ///
    /// Returns `None` when `pos_in_window` or `window_rect_on_desktop` does.
    pub fn pos_on_desktop(&self) -> Option<Point> {
        Some(self.window_rect_on_desktop()?.top_left() + self.pos_in_window()?)
    }

    /// Position and size of the content area of the window of the widget
    /// that handles the event (the area that the widgets are in) on the desktop,
    /// in physical pixels.
    ///
    /// Returns `None` if the position of the window is not known:
    /// there is no OS window (e.g. in tests) or the OS doesn't tell where it is
    /// (e.g. Wayland; see `Window::inner_position`). Also returns `None` if the window
    /// is not in the layout, and always in `Widget::update`, `Widget::added`
    /// and `Widget::removed`.
    pub fn window_rect_on_desktop(&self) -> Option<Rect> {
        self.view?.window_rect_on_desktop()
    }

    /// Data sent by the emitter of the event.
    pub fn data(&self) -> &E {
        &self.data
    }

    /// Data sent by the emitter of the event.
    pub fn into_data(self) -> E {
        self.data
    }

    /// Global state of the application, together with the functions
    /// that act on behalf of the widget that handles the event (e.g. `add_timer`).
    pub fn system(&mut self) -> &mut SystemContext<'a> {
        &mut self.system
    }
}

impl<'a, E> Event<'a, Option<E>> {
    /// Returns the same event with the value of the data as its data,
    /// or `None` if the data is `None`.
    pub fn transpose(self) -> Option<Event<'a, E>> {
        let Self { data, system, view } = self;
        Some(Event {
            data: data?,
            system,
            view,
        })
    }
}

/// The widget that a pending call is made on (see `QueuedCall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallTarget {
    Widget(WidgetId),
    /// The widget that the reference is attached to when the call is made
    /// (see `SystemContext::call_widget`).
    Ref(WidgetRefId),
}

impl PartialEq<WidgetId> for CallTarget {
    fn eq(&self, other: &WidgetId) -> bool {
        *self == Self::Widget(*other)
    }
}

impl Display for CallTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Widget(id) => Display::fmt(id, f),
            Self::Ref(id) => write!(f, "{id:?}"),
        }
    }
}

/// The last argument is the widget that the function is called on.
type QueuedFn = Box<dyn for<'a> FnOnce(&mut dyn Widget, EventContext<'a>, WidgetId) + Send>;

/// A pending call of an event handler: the data of an emitted event
/// together with the handler that will receive it.
pub(crate) struct QueuedCall {
    target: CallTarget,
    call: QueuedFn,
}

impl QueuedCall {
    /// The widget that must be passed to `invoke`.
    pub(crate) fn target(&self) -> CallTarget {
        self.target
    }

    /// The widget that the call is made on. Panics if the target is a reference.
    #[cfg(test)]
    pub(crate) fn widget_id(&self) -> WidgetId {
        let CallTarget::Widget(id) = self.target else {
            panic!("the target of the call is a reference");
        };
        id
    }

    /// Calls the handler on the target widget, passing it an `Event`
    /// that gives access to `system`.
    ///
    /// Failures are logged and otherwise ignored: an error returned by the handler
    /// is logged as a warning, and if the type of `widget` is not the type the handler
    /// was registered for, an error is logged and the handler is not called.
    ///
    /// The style and the geometry of the widget are not available from the event.
    ///
    /// Panics if the target is a reference: `invoke_in` must be used
    /// with the widget that the reference is attached to.
    #[cfg(test)]
    pub(crate) fn invoke(self, widget: &mut dyn Widget, system: &mut System) {
        let id = self.widget_id();
        self.invoke_in(widget, EventContext::without_view(system), id);
    }

    /// Like `invoke`, but the event is created from `context`. `id` is the target:
    /// the id of `widget`.
    pub(crate) fn invoke_in(
        self,
        widget: &mut dyn Widget,
        context: EventContext<'_>,
        id: WidgetId,
    ) {
        (self.call)(widget, context, id);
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
pub(crate) const DEFAULT_EVENT_QUEUE_CAPACITY: usize = 1024;

/// Creates a queue of pending event handler calls that holds at most `capacity` calls.
///
/// Emitting an event only adds calls to the queue through the sending side.
/// The owner of the receiving side takes them out, in the order the events were emitted,
/// and invokes them.
#[cfg(test)]
pub(crate) fn event_queue(capacity: usize) -> (EventQueueSender, EventQueueReceiver) {
    let (sender, receiver) = crossbeam_channel::bounded(capacity);
    (
        EventQueueSender {
            sender,
            waker: None,
        },
        EventQueueReceiver(receiver),
    )
}

/// Creates a queue of pending event handler calls that holds at most `capacity` calls
/// and calls `waker` after each call added to it.
///
/// This is the queue of an application running in an event loop: `waker` wakes up
/// the event loop, which then takes the calls out of the queue.
///
/// `waker` is called in the thread that adds the call, strictly after the call
/// has become available to the receiving side. So whoever is woken up by it
/// always finds that call in the queue, unless it has been taken out already.
/// The owner of the receiving side must not expect one wake-up per call, though:
/// it should take out all calls whenever it's woken up, and a wake-up can find
/// the queue empty if the calls have been taken out earlier.
///
/// `waker` is not called for a call that is discarded because the queue is full
/// or closed.
pub(crate) fn event_queue_with_waker(
    capacity: usize,
    waker: impl Fn() + Send + Sync + 'static,
) -> (EventQueueSender, EventQueueReceiver) {
    let (sender, receiver) = crossbeam_channel::bounded(capacity);
    (
        EventQueueSender {
            sender,
            waker: Some(Arc::new(waker)),
        },
        EventQueueReceiver(receiver),
    )
}

/// Sending side of the event queue. Clones add to the same queue.
///
/// It can be used from any thread.
#[derive(Clone)]
pub(crate) struct EventQueueSender {
    sender: Sender<QueuedCall>,
    /// Called after each call added to the queue.
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl EventQueueSender {
    /// Adds a call of `call` on the widget `target` to the end of the queue.
    ///
    /// If the queue is full or its receiving side no longer exists,
    /// a warning is logged and the call is discarded.
    #[cfg(test)]
    pub(crate) fn push(
        &self,
        target: WidgetId,
        call: impl FnOnce(&mut dyn Widget, &mut System) + Send + 'static,
    ) {
        self.push_with_context(CallTarget::Widget(target), move |widget, context, _id| {
            call(widget, context.system)
        });
    }

    /// Adds a call of `handler` on the widget that the reference `target` is attached to
    /// to the end of the queue (see `SystemContext::call_dyn_widget`).
    /// The handler receives an event with `data`.
    ///
    /// If the handler returns an error, it is logged as a warning.
    pub(crate) fn push_ref_call<E: Send + 'static>(
        &self,
        target: WidgetRefId,
        data: E,
        handler: impl FnOnce(&mut dyn Widget, Event<'_, E>) -> anyhow::Result<()> + Send + 'static,
    ) {
        self.push_with_context(CallTarget::Ref(target), move |widget, context, id| {
            if let Err(error) = handler(widget, Event::with_context(data, context, id)) {
                warn!(%id, "widget call failed: {error:#}");
            }
        });
    }

    /// Like `push`, but `call` receives everything an event can be created from
    /// and the widget that it's called on.
    fn push_with_context(
        &self,
        target: CallTarget,
        call: impl for<'a> FnOnce(&mut dyn Widget, EventContext<'a>, WidgetId) + Send + 'static,
    ) {
        let call = QueuedCall {
            target,
            call: Box::new(call),
        };
        // The order is important: the call must be in the queue before the receiving side
        // is woken up, otherwise it could find the queue empty and go back to sleep.
        match self.sender.try_send(call) {
            Ok(()) => {
                if let Some(waker) = &self.waker {
                    waker();
                }
            }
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
pub(crate) struct EventQueueReceiver(crossbeam_channel::Receiver<QueuedCall>);

impl EventQueueReceiver {
    /// Removes the oldest call from the queue.
    pub(crate) fn pop(&self) -> Option<QueuedCall> {
        self.0.try_recv().ok()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Maximum number of calls in the queue.
    #[cfg(test)]
    fn capacity(&self) -> usize {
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

/// A handler that can be called on any widget: it checks the type of the widget itself.
pub(crate) type ReceiverFn<E> = dyn Fn(&mut dyn Widget, Event<'_, E>) + Send + Sync;

/// Converts a handler of the widget `id`, which has the type `W`, into a function
/// that can be called on any widget.
///
/// If the function is called on a widget of another type, an error is logged
/// and the handler is not called. If the handler returns an error, it is logged
/// as a warning.
pub(crate) fn erase_handler<W: Widget, E: 'static>(
    id: WidgetId,
    handler: impl Handler<W, E>,
) -> Arc<ReceiverFn<E>> {
    Arc::new(move |widget: &mut dyn Widget, event: Event<'_, E>| {
        let Some(widget) = widget.downcast_mut::<W>() else {
            error!(
                %id,
                "event handler expects a widget of type {}, got {widget:?}",
                type_name::<W>()
            );
            return;
        };
        if let Err(error) = handler(widget, event) {
            warn!(%id, "event handler failed: {error:#}");
        }
    })
}

/// A registered event handler: what to call and on which widget.
struct Receiver<E> {
    target: WidgetId,
    queue: EventQueueSender,
    call: Arc<ReceiverFn<E>>,
}

impl<E: Send + 'static> Receiver<E> {
    fn send(&self, data: E) {
        let call = self.call.clone();
        // Only the data is queued. The event is created when the handler is called.
        let target = self.target;
        self.queue
            .push_with_context(CallTarget::Widget(target), move |widget, context, _id| {
                call(widget, Event::with_context(data, context, target))
            });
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
/// A widget that can emit an event stores an `EventEmitter` in a field.
/// `#[derive(Widget)]` generates the rest: an `on_<event>` builder method
/// that calls `add_handler`, a `forward_<event>` function (see `Handler`),
/// and a call of `update` with the new value in `Widget::update`.
/// A widget that implements `Widget` by hand does the same itself.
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
    /// `ctx` identifies the widget being built, which is the one that receives the event.
    /// The handler is normally a method of that widget (`Self::handler`,
    /// taking `Event<'_, E>` and returning `anyhow::Result<()>`).
    ///
    /// When the event is emitted, a call of the handler on that widget is scheduled.
    /// If the handler returns an error, it is logged as a warning.
    pub fn add_handler<W: Widget>(&mut self, ctx: &BuildContext<'_>, handler: impl Handler<W, E>)
    where
        E: 'static,
    {
        self.add_receiver(ctx.target(), ctx.queue(), handler);
    }

    /// Registers `handler` for this event on the widget that handles the current event
    /// (the one that `system` was taken from, see `Event::system`).
    /// The handler is normally a method of that widget (`Self::handler`,
    /// taking `Event<'_, E>` and returning `anyhow::Result<()>`).
    ///
    /// This is how a widget receives events from another thread: it creates an emitter
    /// in an event handler and moves it to the thread. The emitter can be used
    /// from any thread, and emitting wakes up the event loop of the application.
    ///
    /// ```ignore
    /// fn start(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
    ///     let loaded = EventEmitter::new().with_handler(event.system(), Self::loaded);
    ///     thread::spawn(move || loaded.emit(load()));
    ///     Ok(())
    /// }
    /// ```
    ///
    /// Unlike the handlers registered in `Build::build`, the handler is not replaced
    /// when the widget is built again: it is called for as long as the emitter
    /// and the widget exist. The events emitted after the widget is removed are discarded.
    pub fn with_handler<W: Widget>(
        mut self,
        system: &SystemContext<'_>,
        handler: impl Handler<W, E>,
    ) -> Self
    where
        E: 'static,
    {
        let target = system.widget_id();
        // If `system` is not used with a tree (which only happens in tests),
        // a warning is logged and nothing is registered.
        match system.event_sender() {
            Some(queue) => self.add_receiver(target, queue, handler),
            None => warn!(id = %target, "no event queue, event handler is not registered"),
        }
        self
    }

    fn add_receiver<W: Widget>(
        &mut self,
        target: WidgetId,
        queue: &EventQueueSender,
        handler: impl Handler<W, E>,
    ) where
        E: 'static,
    {
        self.receivers.push(Receiver {
            target,
            queue: queue.clone(),
            call: erase_handler(target, handler),
        });
    }

    /// Replaces the receivers with the receivers of `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags: neither the output of `build`
    /// nor the style of the widget can depend on the receivers.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.receivers.clone_from(&new.receivers);
        UpdateFlags::empty()
    }

    /// Whether a handler is registered for this event. For the system only:
    /// widgets must not depend on their receivers.
    pub(crate) fn has_receivers(&self) -> bool {
        !self.receivers.is_empty()
    }

    /// For tests only: widgets must not depend on their receivers.
    #[cfg(test)]
    pub(crate) fn receiver_count(&self) -> usize {
        self.receivers.len()
    }
}

impl<E: Clone + Send + 'static> EventEmitter<E> {
    /// Schedules a call of every registered receiver.
    ///
    /// Calls that do not fit into the event queue are discarded with a warning
    /// (see `EventQueueSender::push`).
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

/// A handler registered for a delivered event, callable on any widget:
/// it checks the type of the widget itself.
type DeliveredHandlerFn<E, R> =
    dyn Fn(&mut dyn Widget, Event<'_, E>) -> anyhow::Result<R> + Send + Sync;

/// A handler registered for a delivered event (see `DeliveredEvent`):
/// what to call and on which widget. `R` is the output of the handler.
pub(crate) struct DeliveredHandler<E, R> {
    target: WidgetId,
    call: Arc<DeliveredHandlerFn<E, R>>,
}

impl<E, R> DeliveredHandler<E, R> {
    fn new<W: Widget>(target: WidgetId, handler: impl Handler<W, E, R>) -> Self {
        Self {
            target,
            call: Arc::new(move |widget: &mut dyn Widget, event: Event<'_, E>| {
                let Some(widget) = widget.downcast_mut::<W>() else {
                    bail!(
                        "event handler expects a widget of type {}, got {widget:?}",
                        type_name::<W>()
                    );
                };
                handler(widget, event)
            }),
        }
    }

    /// The widget that must be passed to `call`.
    pub(crate) fn target(&self) -> WidgetId {
        self.target
    }

    /// Calls the handler on the target widget, passing it an `Event`
    /// created from `context`.
    ///
    /// Returns an error if the handler fails or if the type of `widget`
    /// is not the type the handler was registered for.
    pub(crate) fn call(
        &self,
        widget: &mut dyn Widget,
        data: E,
        context: EventContext<'_>,
    ) -> anyhow::Result<R> {
        (self.call)(widget, Event::with_context(data, context, self.target))
    }
}

impl<E, R> Clone for DeliveredHandler<E, R> {
    fn clone(&self) -> Self {
        Self {
            target: self.target,
            call: self.call.clone(),
        }
    }
}

/// An event that the system delivers to a widget (e.g. a mouse or a keyboard event):
/// the handlers that the parent of the widget has registered for it.
///
/// Unlike an event that originates from a widget (see `EventEmitter`), a delivered event
/// is handled by the widget itself, with a function of a widget extension trait
/// (e.g. `WidgetWithMouseEvents::mouse_input`). The parent can register handlers
/// that are called before and after it, with the builder methods `before_<event>`
/// and `after_<event>`:
///
/// 1. The *before* handlers are called, in the order of registration. A before handler
///    returns whether it has consumed the event. If it has, nothing else is called.
/// 2. The handler of the widget itself is called. It can consume the event as well,
///    if that event can be consumed.
/// 3. If the event was not consumed, the *after* handlers are called.
///
/// An event consumed by a before handler is treated in the same way as an event
/// consumed by the widget.
///
/// The handlers are called immediately when the event is delivered, not through
/// the event queue. A handler that returns an error is logged as a warning
/// and doesn't consume the event.
///
/// A widget knows nothing about these handlers, so replacing them
/// does not count as a modification of the widget.
pub struct DeliveredEvent<E> {
    before: Vec<DeliveredHandler<E, bool>>,
    after: Vec<DeliveredHandler<E, ()>>,
}

impl<E> DeliveredEvent<E> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `handler` to be called before the widget's own handler of this event.
    ///
    /// `ctx` identifies the widget being built, which is the one the handler is called on.
    /// The handler is normally a method of that widget (`Self::handler`,
    /// taking `Event<'_, E>` and returning `anyhow::Result<bool>`). If it returns `true`,
    /// the event is consumed: the widget's own handler is not called.
    pub fn add_before_handler<W: Widget>(
        &mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, E, bool>,
    ) {
        self.before
            .push(DeliveredHandler::new(ctx.target(), handler));
    }

    /// Registers `handler` to be called after the widget's own handler of this event,
    /// unless the event was consumed by a before handler or by the widget.
    ///
    /// `ctx` identifies the widget being built, which is the one the handler is called on.
    /// The handler is normally a method of that widget (`Self::handler`,
    /// taking `Event<'_, E>` and returning `anyhow::Result<()>`).
    pub fn add_after_handler<W: Widget>(
        &mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, E>,
    ) {
        self.after
            .push(DeliveredHandler::new(ctx.target(), handler));
    }

    /// Replaces the handlers with the handlers of `new`.
    ///
    /// To be called from `Widget::update`. Returns no flags: neither the output of `build`
    /// nor the style of the widget can depend on the handlers.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        self.before.clone_from(&new.before);
        self.after.clone_from(&new.after);
        UpdateFlags::empty()
    }

    /// Numbers of the before handlers and of the after handlers.
    /// For tests only: widgets must not depend on these handlers.
    #[cfg(test)]
    pub(crate) fn handler_counts(&self) -> (usize, usize) {
        (self.before.len(), self.after.len())
    }

    /// The handlers that are called before the widget's own handler.
    pub(crate) fn before(&self) -> &[DeliveredHandler<E, bool>] {
        &self.before
    }

    /// The handlers that are called after the widget's own handler.
    pub(crate) fn after(&self) -> &[DeliveredHandler<E, ()>] {
        &self.after
    }
}

impl<E> Default for DeliveredEvent<E> {
    fn default() -> Self {
        Self {
            before: Vec::new(),
            after: Vec::new(),
        }
    }
}

impl<E> Clone for DeliveredEvent<E> {
    fn clone(&self) -> Self {
        Self {
            before: self.before.clone(),
            after: self.after.clone(),
        }
    }
}

impl<E> Debug for DeliveredEvent<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeliveredEvent")
            .field("before", &self.before.len())
            .field("after", &self.after.len())
            .finish()
    }
}

/// A handler of an event with data `E`, called on a widget of type `W`:
/// a method of the widget or any function with the same signature.
///
/// To pass an event of a built widget on as an event of the widget being built,
/// use a handler that emits it. `#[derive(Widget)]` generates such a handler
/// for each event of the widget as the associated function `forward_<event>`:
///
/// ```text
/// fn forward_triggered() -> impl Handler<Self, TriggeredData> {
///     |this, event| {
///         this.triggered.emit(event.into_data());
///         Ok(())
///     }
/// }
/// ```
///
/// It is used as `on_triggered(ctx, Self::forward_triggered())`.
///
/// `R` is the output of the handler. It's `()` for all handlers except the ones
/// that are called before a widget handles an event that was delivered to it
/// (see `DeliveredEvent`): such a handler is a `Handler<W, E, bool>`. It returns
/// whether it has consumed the event. If it has, the widget the event
/// was delivered to doesn't handle it.
pub trait Handler<W, E, R = ()>:
    Fn(&mut W, Event<'_, E>) -> anyhow::Result<R> + Send + Sync + 'static
{
}

impl<W, E, R, F> Handler<W, E, R> for F where
    F: Fn(&mut W, Event<'_, E>) -> anyhow::Result<R> + Send + Sync + 'static
{
}
