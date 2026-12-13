use {
    super::*,
    crate::declarative::{
        key::KeyPath,
        tree::Tree,
        widget::{TypeMismatch, WidgetArc, WidgetBox},
        widgets::Text,
    },
    anyhow::bail,
    tracing_test::traced_test,
};

/// Emits `triggered` when a test asks it to.
#[derive(Debug, Clone, Default)]
struct Source {
    triggered: EventEmitter<u32>,
}

impl Source {
    fn new() -> Self {
        Self::default()
    }

    fn on_triggered<M>(mut self, ctx: &RenderContext<'_>, handler: impl Handler<u32, M>) -> Self {
        self.triggered.add_handler(ctx, handler);
        self
    }
}

impl Widget for Source {
    fn can_render(&self) -> bool {
        false
    }

    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        bail!("Source is an atomic widget and cannot be rendered")
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { triggered } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.triggered = triggered.clone();
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Source` and forwards its `triggered` event to its own `triggered` event.
#[derive(Debug, Clone, Default)]
struct Relay {
    triggered: EventEmitter<u32>,
}

impl Relay {
    fn new() -> Self {
        Self::default()
    }

    fn on_triggered<M>(mut self, ctx: &RenderContext<'_>, handler: impl Handler<u32, M>) -> Self {
        self.triggered.add_handler(ctx, handler);
        self
    }
}

impl Widget for Relay {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Source::new()
            .on_triggered(ctx, self.triggered.forward())
            .arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { triggered } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.triggered = triggered.clone();
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Source` (or a `Relay` if `use_relay` is set) and handles its `triggered` event
/// `handlers` times, adding the event data to `total` each time.
/// Emits `total_changed` with the new total.
#[derive(Debug, Clone, Default)]
struct Counter {
    handlers: usize,
    use_relay: bool,
    total: u32,
    total_changed: EventEmitter<u32>,
}

impl Counter {
    fn new(handlers: usize) -> Self {
        Self {
            handlers,
            ..Self::default()
        }
    }

    fn with_relay(handlers: usize) -> Self {
        Self {
            handlers,
            use_relay: true,
            ..Self::default()
        }
    }

    fn add(&mut self, event: Event<u32>) -> anyhow::Result<()> {
        self.total += event.into_data();
        self.total_changed.emit(self.total);
        Ok(())
    }

    /// Changes `total` and then fails.
    fn fail(&mut self, event: Event<u32>) -> anyhow::Result<()> {
        self.total += 1;
        bail!("cannot handle {}", event.data())
    }
}

impl Widget for Counter {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        if self.use_relay {
            let mut relay = Relay::new();
            for _ in 0..self.handlers {
                relay = relay.on_triggered(ctx, Self::add);
            }
            Ok(relay.arc())
        } else {
            let mut source = Source::new();
            for _ in 0..self.handlers {
                source = source.on_triggered(ctx, Self::add);
            }
            Ok(source.arc())
        }
    }

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self {
            handlers,
            use_relay,
            total: _,
            total_changed,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.handlers = *handlers;
        self.use_relay = *use_relay;
        self.total_changed = total_changed.clone();
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

fn new_queue() -> (EventQueueSender, EventQueueReceiver) {
    event_queue(DEFAULT_EVENT_QUEUE_CAPACITY)
}

fn id(value: u64) -> WidgetId {
    WidgetId::for_tests(value)
}

/// Returns an emitter with one `Counter::add` handler per specified target.
fn emitter(queue: &EventQueueSender, targets: &[u64]) -> EventEmitter<u32> {
    let mut emitter = EventEmitter::new();
    for target in targets {
        emitter.add_handler(&RenderContext::new(id(*target), queue), Counter::add);
    }
    emitter
}

/// Invokes all queued calls on `widget`, including the ones added in the process.
/// Returns the targets of the calls.
fn run(queue: &EventQueueReceiver, widget: &mut dyn Widget) -> Vec<WidgetId> {
    let mut targets = Vec::new();
    while let Some(call) = queue.pop() {
        targets.push(call.target());
        call.invoke(widget);
    }
    targets
}

#[test]
fn event_data() {
    let event = Event::new(5);
    assert_eq!(*event.data(), 5);
    assert_eq!(event.clone().into_data(), 5);
    assert_eq!(event, Event::new(5));
}

/// Returns a call that adds `value` to `total` of a `Counter`.
fn add_to_total(value: u32) -> impl FnOnce(&mut dyn Widget) + Send {
    move |widget| {
        if let Some(counter) = widget.downcast_mut::<Counter>() {
            counter.total += value;
        }
    }
}

#[test]
fn queue_is_first_in_first_out() {
    let (sender, queue) = new_queue();
    assert!(queue.is_empty());
    assert!(queue.pop().is_none());

    sender.push(id(1), add_to_total(1));
    sender.push(id(2), add_to_total(10));
    assert_eq!(queue.len(), 2);
    assert!(!queue.is_empty());

    let mut counter = Counter::new(0);
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(1));
    call.invoke(&mut counter);
    assert_eq!(counter.total, 1);
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(2));
    call.invoke(&mut counter);
    assert_eq!(counter.total, 11);
    assert!(queue.pop().is_none());
}

#[test]
fn queue_capacity() {
    assert_eq!(new_queue().1.capacity(), DEFAULT_EVENT_QUEUE_CAPACITY);
    assert_eq!(event_queue(2).1.capacity(), 2);
}

#[traced_test]
#[test]
fn full_queue_discards_calls_with_warning() {
    let (sender, queue) = event_queue(2);
    sender.push(id(1), add_to_total(1));
    sender.push(id(2), add_to_total(10));
    assert!(!logs_contain("event queue is full"));
    sender.push(id(3), add_to_total(100));
    assert_eq!(queue.len(), 2);
    logs_assert(|lines: &[&str]| {
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("event queue is full"))
            .collect();
        if lines.len() != 1 {
            return Err(format!("expected 1 warning, got {lines:?}"));
        }
        let line = lines[0];
        if !line.contains("WARN") || !line.ends_with("event queue is full, event discarded id=#3") {
            return Err(format!("unexpected warning: {line}"));
        }
        Ok(())
    });

    // The queue accepts calls again when there is room.
    let mut counter = Counter::new(0);
    assert_eq!(queue.pop().unwrap().target(), id(1));
    sender.push(id(4), add_to_total(1000));
    assert_eq!(run(&queue, &mut counter), [id(2), id(4)]);
    assert_eq!(counter.total, 1010);
}

#[traced_test]
#[test]
fn emit_into_full_queue_discards_events() {
    let (sender, queue) = event_queue(3);
    let emitter = emitter(&sender, &[7, 8]);
    emitter.emit(1);
    emitter.emit(10);
    emitter.emit(100);
    assert!(logs_contain("event queue is full, event discarded id=#8"));
    let mut counter = Counter::new(0);
    assert_eq!(run(&queue, &mut counter), [id(7), id(8), id(7)]);
    assert_eq!(counter.total, 12);
}

#[test]
fn sender_clone_adds_to_same_queue() {
    let (sender, queue) = new_queue();
    let clone = sender.clone();
    sender.push(id(1), |_| {});
    clone.push(id(2), |_| {});
    drop(sender);
    clone.push(id(3), |_| {});
    let targets: Vec<_> = std::iter::from_fn(|| queue.pop())
        .map(|call| call.target())
        .collect();
    assert_eq!(targets, [id(1), id(2), id(3)]);
}

#[traced_test]
#[test]
fn closed_queue_discards_calls_with_warning() {
    let (sender, queue) = new_queue();
    drop(queue);
    assert!(!logs_contain("event queue is closed"));
    sender.push(id(4), |_| {});
    assert!(logs_contain("event queue is closed, event discarded id=#4"));
}

#[test]
fn queue_debug() {
    let (sender, queue) = new_queue();
    sender.push(id(1), |_| {});
    assert_eq!(format!("{queue:?}"), "EventQueueReceiver { len: 1 }");
    assert_eq!(format!("{sender:?}"), "EventQueueSender { .. }");
    let call = queue.pop().unwrap();
    assert_eq!(
        format!("{call:?}"),
        "QueuedCall { target: WidgetId(1), .. }"
    );
}

#[test]
fn emit_without_receivers_does_nothing() {
    let (sender, queue) = new_queue();
    let emitter = emitter(&sender, &[]);
    assert_eq!(emitter.receiver_count(), 0);
    assert!(!emitter.has_receivers());
    emitter.emit(1);
    assert!(queue.is_empty());
}

#[test]
fn emit_only_enqueues_call() {
    let (sender, queue) = new_queue();
    let emitter = emitter(&sender, &[7]);
    let mut counter = Counter::new(0);
    emitter.emit(5);
    assert_eq!(counter.total, 0);
    assert_eq!(queue.len(), 1);

    assert_eq!(run(&queue, &mut counter), [id(7)]);
    assert_eq!(counter.total, 5);
}

#[test]
fn emit_enqueues_one_call_per_receiver() {
    let (sender, queue) = new_queue();
    let emitter = emitter(&sender, &[7, 7, 8]);
    assert_eq!(emitter.receiver_count(), 3);
    assert!(emitter.has_receivers());
    let mut counter = Counter::new(0);
    emitter.emit(5);
    emitter.emit(1);
    assert_eq!(
        run(&queue, &mut counter),
        [id(7), id(7), id(8), id(7), id(7), id(8)]
    );
    assert_eq!(counter.total, 18);
}

#[traced_test]
#[test]
fn widget_of_other_type_is_logged_as_error() {
    let (sender, queue) = new_queue();
    let emitter = emitter(&sender, &[7]);
    emitter.emit(5);
    let mut text = Text::new("a");
    queue.pop().unwrap().invoke(&mut text);
    assert_eq!(text.text(), "a");

    logs_assert(|lines: &[&str]| {
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("event handler expects"))
            .collect();
        if lines.len() != 1 {
            return Err(format!("expected 1 error, got {lines:?}"));
        }
        let line = lines[0];
        if !line.contains("ERROR")
            || !line.contains("event handler expects a widget of type ")
            || !line.contains("Counter, got Text")
            || !line.ends_with("id=#7")
        {
            return Err(format!("unexpected error: {line}"));
        }
        Ok(())
    });
}

#[traced_test]
#[test]
fn handler_error_is_logged_as_warning() {
    let (sender, queue) = new_queue();
    let mut emitter = EventEmitter::new();
    emitter.add_handler(&RenderContext::new(id(7), &sender), Counter::fail);
    emitter.add_handler(&RenderContext::new(id(7), &sender), Counter::add);
    let mut counter = Counter::new(0);
    emitter.emit(5);
    // The failure does not affect other handlers.
    assert_eq!(run(&queue, &mut counter), [id(7), id(7)]);
    assert_eq!(counter.total, 6);

    logs_assert(|lines: &[&str]| {
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("event handler failed"))
            .collect();
        if lines.len() != 1 {
            return Err(format!("expected 1 warning, got {lines:?}"));
        }
        let line = lines[0];
        if !line.contains("WARN") || !line.ends_with("event handler failed: cannot handle 5 id=#7")
        {
            return Err(format!("unexpected warning: {line}"));
        }
        Ok(())
    });
}

#[traced_test]
#[test]
fn successful_handler_logs_nothing() {
    let (sender, queue) = new_queue();
    let emitter = emitter(&sender, &[7]);
    emitter.emit(5);
    run(&queue, &mut Counter::new(0));
    assert!(!logs_contain("event handler failed"));
}

#[test]
fn closure_handler() {
    let (sender, queue) = new_queue();
    let mut emitter = EventEmitter::new();
    emitter.add_handler(
        &RenderContext::new(id(7), &sender),
        |counter: &mut Counter, event: Event<u32>| {
            counter.total += event.data() * 10;
            Ok(())
        },
    );
    let mut counter = Counter::new(0);
    emitter.emit(5);
    run(&queue, &mut counter);
    assert_eq!(counter.total, 50);
}

#[test]
fn handler_can_emit_events() {
    let (sender, queue) = new_queue();
    let mut counter = Counter::new(0);
    // `total_changed` of the counter is handled by the counter itself.
    counter.total_changed = emitter(&sender, &[9]);
    let emitter = emitter(&sender, &[7]);
    emitter.emit(5);

    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(7));
    call.invoke(&mut counter);
    assert_eq!(counter.total, 5);

    // The handler has emitted `total_changed(5)`.
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(9));
    counter.total_changed = EventEmitter::new();
    call.invoke(&mut counter);
    assert_eq!(counter.total, 10);
    assert!(queue.is_empty());
}

#[test]
fn forward_relays_to_receivers_of_other_event() {
    let (sender, queue) = new_queue();
    let outer = emitter(&sender, &[1, 2]);
    let mut inner = EventEmitter::new();
    // The context of the forwarding widget is not a target.
    inner.add_handler(&RenderContext::new(id(5), &sender), outer.forward());
    assert_eq!(inner.receiver_count(), 2);

    let mut counter = Counter::new(0);
    inner.emit(3);
    assert_eq!(run(&queue, &mut counter), [id(1), id(2)]);
    assert_eq!(counter.total, 6);
}

#[test]
fn forward_of_event_without_receivers() {
    let (sender, queue) = new_queue();
    let outer = emitter(&sender, &[]);
    let mut inner = EventEmitter::new();
    inner.add_handler(&RenderContext::new(id(5), &sender), outer.forward());
    assert_eq!(inner.receiver_count(), 0);
    inner.emit(3);
    assert!(queue.is_empty());
}

#[test]
fn forward_is_snapshot() {
    let (sender, _queue) = new_queue();
    let mut outer = emitter(&sender, &[1]);
    let forward = outer.forward();
    outer.add_handler(&RenderContext::new(id(2), &sender), Counter::add);
    let mut inner = EventEmitter::new();
    inner.add_handler(&RenderContext::new(id(5), &sender), forward);
    assert_eq!(inner.receiver_count(), 1);
}

#[test]
fn forward_can_be_combined_with_methods() {
    let (sender, queue) = new_queue();
    let outer = emitter(&sender, &[1]);
    let mut inner = emitter(&sender, &[5]);
    inner.add_handler(&RenderContext::new(id(5), &sender), outer.forward());
    let mut counter = Counter::new(0);
    inner.emit(3);
    assert_eq!(run(&queue, &mut counter), [id(5), id(1)]);
}

#[test]
fn emitter_clone_and_replace() {
    let (sender, queue) = new_queue();
    let mut persistent = emitter(&sender, &[1, 2]);
    let copy = persistent.clone();
    assert_eq!(copy.receiver_count(), 2);

    // Reconciliation replaces the list of receivers.
    persistent = emitter(&sender, &[3]);
    let mut counter = Counter::new(0);
    persistent.emit(1);
    assert_eq!(run(&queue, &mut counter), [id(3)]);
    copy.emit(1);
    assert_eq!(run(&queue, &mut counter), [id(1), id(2)]);
}

#[test]
fn emitter_debug_shows_receiver_count() {
    let (sender, _queue) = new_queue();
    let emitter = emitter(&sender, &[1, 2]);
    assert_eq!(format!("{emitter:?}"), "EventEmitter { receivers: 2 }");
}

// Handlers registered by the render pass.

fn build(root: Counter) -> (Tree, EventQueueReceiver) {
    let (sender, queue) = new_queue();
    let mut tree = Tree::new(root.boxed(), sender);
    let root = tree.root();
    tree.expand(root).unwrap();
    (tree, queue)
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn counter(tree: &mut Tree) -> &mut Counter {
    let root = tree.root();
    tree.widget_mut(root).unwrap().downcast_mut().unwrap()
}

/// Invokes all queued calls on their targets. Returns the targets.
fn process(tree: &mut Tree, queue: &EventQueueReceiver) -> Vec<WidgetId> {
    let mut targets = Vec::new();
    while let Some(call) = queue.pop() {
        let target = call.target();
        targets.push(target);
        call.invoke(&mut **tree.widget_mut(target).unwrap());
    }
    targets
}

#[test]
fn render_registers_handler_for_rendered_widget() {
    let (mut tree, queue) = build(Counter::new(1));
    let root = tree.root();
    let source = tree.widget_at::<Source>(&path("/@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(queue.len(), 1);

    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn render_registers_multiple_handlers() {
    let (mut tree, queue) = build(Counter::new(3));
    let root = tree.root();
    let source = tree.widget_at::<Source>(&path("/@")).unwrap();
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root, root, root]);
    assert_eq!(counter(&mut tree).total, 12);
}

#[test]
fn reconciliation_replaces_receivers() {
    let (mut tree, queue) = build(Counter::new(2));
    let root = tree.root();
    let source_id = tree.find(&path("/@")).unwrap();

    counter(&mut tree).handlers = 1;
    tree.expand(root).unwrap();
    // The source is the same persistent widget.
    assert_eq!(tree.find(&path("/@")).unwrap(), source_id);
    let source = tree.widget_at::<Source>(&path("/@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);

    counter(&mut tree).handlers = 0;
    tree.expand(root).unwrap();
    let source = tree.widget_at::<Source>(&path("/@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 0);
    source.triggered.emit(4);
    assert!(queue.is_empty());
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn rerender_keeps_receivers_working() {
    let (mut tree, queue) = build(Counter::new(1));
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.expand(root).unwrap();
    let source = tree.widget_at::<Source>(&path("/@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn forward_through_rendered_widget() {
    let (mut tree, queue) = build(Counter::with_relay(1));
    let root = tree.root();
    let relay = tree.widget_at::<Relay>(&path("/@")).unwrap();
    assert_eq!(relay.triggered.receiver_count(), 1);
    let source = tree.widget_at::<Source>(&path("/@@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);

    // The event of the source goes directly to the handler of the relay's event.
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn forward_follows_reconciliation() {
    let (mut tree, queue) = build(Counter::with_relay(1));
    let root = tree.root();

    counter(&mut tree).handlers = 2;
    tree.expand(root).unwrap();
    let source = tree.widget_at::<Source>(&path("/@@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 2);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root, root]);
    assert_eq!(counter(&mut tree).total, 8);

    counter(&mut tree).handlers = 0;
    tree.expand(root).unwrap();
    let source = tree.widget_at::<Source>(&path("/@@")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 0);
}
