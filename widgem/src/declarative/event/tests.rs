use {
    super::*,
    crate::declarative::{
        key::KeyPath,
        render_output::RenderOutput,
        system::System,
        test_widgets::{TestTree, log_renders},
        widget::{Render, TypeMismatch, UpdateFlags, WidgetBox, WidgetCommon, update_field},
        widgets::Text,
    },
    anyhow::bail,
    tracing_test::traced_test,
};

/// Emits `triggered` when a test asks it to.
#[derive(Debug, Clone, Default, Widget)]
struct Source {
    triggered: EventEmitter<u32>,
    common: WidgetCommon,
}

impl Render for Source {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(RenderOutput::new())
    }
}

/// Renders a `Source` and forwards its `triggered` event to its own `triggered` event.
#[derive(Debug, Clone, Default, Widget)]
struct Relay {
    triggered: EventEmitter<u32>,
    common: WidgetCommon,
}

impl Render for Relay {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Source::new()
            .on_triggered(ctx, Self::forward_triggered())
            .arc()
            .into())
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
    common: WidgetCommon,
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

    fn add(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.total += event.into_data();
        self.total_changed.emit(self.total);
        Ok(())
    }

    /// Changes `total` and then fails.
    fn fail(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.total += 1;
        bail!("cannot handle {}", event.data())
    }
}

impl Render for Counter {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        if self.use_relay {
            let mut relay = Relay::new();
            for _ in 0..self.handlers {
                relay = relay.on_triggered(ctx, Self::add);
            }
            Ok(relay.arc().into())
        } else {
            let mut source = Source::new();
            for _ in 0..self.handlers {
                source = source.on_triggered(ctx, Self::add);
            }
            Ok(source.arc().into())
        }
    }
}

impl Widget for Counter {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            handlers,
            use_relay,
            total: _,
            total_changed,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.handlers, handlers);
        flags |= update_field(&mut self.use_relay, use_relay);
        flags |= self.total_changed.update(total_changed);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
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

/// Invokes the oldest queued call, which must be for `target`, on `widget`.
fn run_one(queue: &EventQueueReceiver, target: WidgetId, widget: &mut dyn Widget) {
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), target);
    call.invoke(widget, &mut System::new());
}

/// Invokes all queued calls on `widget`, including the ones added in the process.
/// Returns the targets of the calls.
fn run(queue: &EventQueueReceiver, widget: &mut dyn Widget) -> Vec<WidgetId> {
    let mut targets = Vec::new();
    while let Some(call) = queue.pop() {
        targets.push(call.target());
        call.invoke(widget, &mut System::new());
    }
    targets
}

#[test]
fn event_data() {
    let mut system = System::new();
    let event = Event::new(5, &mut system);
    assert_eq!(*event.data(), 5);
    assert_eq!(event.into_data(), 5);
}

#[test]
fn event_gives_access_to_system() {
    let mut system = System::new();
    let mut event = Event::new((), &mut system);
    event.system().add_css("Text { width: 1px }").unwrap();
    assert!(event.system().add_css("Text > { width: 1px }").is_err());
    assert_eq!(system.style_sheets().rules().len(), 1);
}

#[test]
fn handler_gets_the_system_of_the_caller() {
    fn add_css(_counter: &mut Counter, mut event: Event<'_, &'static str>) -> anyhow::Result<()> {
        let css = *event.data();
        event.system().add_css(css)
    }

    let (sender, queue) = new_queue();
    let mut emitter = EventEmitter::new();
    emitter.add_handler(&RenderContext::new(id(1), &sender), add_css);
    emitter.emit("Text { width: 1px }");
    emitter.emit("Image { width: 2px }");

    // The event is created from the queued data and the system that is passed here.
    let mut counter = Counter::new(0);
    let mut first = System::new();
    let mut second = System::new();
    queue.pop().unwrap().invoke(&mut counter, &mut first);
    assert_eq!(first.style_sheets().rules().len(), 1);
    assert_eq!(second.style_sheets().rules().len(), 0);
    queue.pop().unwrap().invoke(&mut counter, &mut second);
    assert_eq!(first.style_sheets().rules().len(), 1);
    assert_eq!(second.style_sheets().rules().len(), 1);
}

/// Returns a call that adds `value` to `total` of a `Counter`.
fn add_to_total(value: u32) -> impl FnOnce(&mut dyn Widget, &mut System) + Send {
    move |widget, _system| {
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
    call.invoke(&mut counter, &mut System::new());
    assert_eq!(counter.total, 1);
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(2));
    call.invoke(&mut counter, &mut System::new());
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
    sender.push(id(1), |_, _| {});
    clone.push(id(2), |_, _| {});
    drop(sender);
    clone.push(id(3), |_, _| {});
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
    sender.push(id(4), |_, _| {});
    assert!(logs_contain("event queue is closed, event discarded id=#4"));
}

#[test]
fn queue_debug() {
    let (sender, queue) = new_queue();
    sender.push(id(1), |_, _| {});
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
    assert_eq!(emitter.receiver_count(), 0);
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
    assert_ne!(emitter.receiver_count(), 0);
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
    queue.pop().unwrap().invoke(&mut text, &mut System::new());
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
        |counter: &mut Counter, event: Event<'_, u32>| {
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
    call.invoke(&mut counter, &mut System::new());
    assert_eq!(counter.total, 5);

    // The handler has emitted `total_changed(5)`.
    let call = queue.pop().unwrap();
    assert_eq!(call.target(), id(9));
    counter.total_changed = EventEmitter::new();
    call.invoke(&mut counter, &mut System::new());
    assert_eq!(counter.total, 10);
    assert!(queue.is_empty());
}

/// Returns a relay with the specified targets of its event, and an emitter
/// with that event registered as a handler, as rendering the relay as widget 5 would do.
fn relay(queue: &EventQueueSender, targets: &[u64]) -> (Relay, EventEmitter<u32>) {
    let relay = Relay {
        triggered: emitter(queue, targets),
        common: WidgetCommon::default(),
    };
    let mut inner = EventEmitter::new();
    inner.add_handler(
        &RenderContext::new(id(5), queue),
        Relay::forward_triggered(),
    );
    (relay, inner)
}

#[test]
fn forward_emits_event_of_forwarding_widget() {
    let (sender, queue) = new_queue();
    let (mut relay, inner) = relay(&sender, &[1, 2]);
    assert_eq!(inner.receiver_count(), 1);

    // The forwarding widget is called first and emits its own event.
    inner.emit(3);
    run_one(&queue, id(5), &mut relay);
    let mut counter = Counter::new(0);
    assert_eq!(run(&queue, &mut counter), [id(1), id(2)]);
    assert_eq!(counter.total, 6);
}

#[test]
fn forward_of_event_without_receivers_emits_nothing() {
    let (sender, queue) = new_queue();
    let (mut relay, inner) = relay(&sender, &[]);
    assert_eq!(inner.receiver_count(), 1);
    inner.emit(3);
    run_one(&queue, id(5), &mut relay);
    assert!(queue.is_empty());
}

#[test]
fn forward_uses_current_receivers() {
    let (sender, queue) = new_queue();
    let (mut relay, inner) = relay(&sender, &[1]);
    let mut counter = Counter::new(0);

    relay.triggered.update(&emitter(&sender, &[2, 3]));
    inner.emit(3);
    run_one(&queue, id(5), &mut relay);
    assert_eq!(run(&queue, &mut counter), [id(2), id(3)]);

    relay.triggered.update(&EventEmitter::new());
    inner.emit(3);
    run_one(&queue, id(5), &mut relay);
    assert!(queue.is_empty());
}

#[test]
fn forward_can_be_combined_with_methods() {
    let (sender, queue) = new_queue();
    let (_relay, mut inner) = relay(&sender, &[1]);
    inner.add_handler(&RenderContext::new(id(6), &sender), Counter::add);
    assert_eq!(inner.receiver_count(), 2);
    inner.emit(3);
    assert_eq!(queue.pop().unwrap().target(), id(5));
    assert_eq!(queue.pop().unwrap().target(), id(6));
}

#[test]
#[traced_test]
fn forward_called_on_wrong_widget_logs_error() {
    let (sender, queue) = new_queue();
    let (_relay, inner) = relay(&sender, &[1]);
    inner.emit(3);
    assert_eq!(run(&queue, &mut Counter::new(0)), [id(5)]);
    assert!(queue.is_empty());
    assert!(logs_contain("event handler expects a widget of type"));
}

#[test]
fn update_replaces_receivers() {
    let (sender, queue) = new_queue();
    let mut persistent = emitter(&sender, &[1, 2]);
    let copy = persistent.clone();
    assert_eq!(copy.receiver_count(), 2);

    persistent.update(&emitter(&sender, &[3]));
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

fn build(root: Counter) -> (TestTree, EventQueueReceiver) {
    let (sender, queue) = new_queue();
    let mut tree = TestTree::new(root.boxed(), sender);
    let root = tree.root();
    tree.expand(root).unwrap();
    (tree, queue)
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn counter(tree: &mut TestTree) -> &mut Counter {
    let root = tree.root();
    tree.widget_mut(root).unwrap().downcast_mut().unwrap()
}

/// Invokes all queued calls on their targets. Returns the targets.
fn process(tree: &mut TestTree, queue: &EventQueueReceiver) -> Vec<WidgetId> {
    let mut targets = Vec::new();
    while let Some(call) = queue.pop() {
        let target = call.target();
        targets.push(target);
        call.invoke(&mut **tree.widget_mut(target).unwrap(), &mut System::new());
    }
    targets
}

#[test]
fn render_registers_handler_for_rendered_widget() {
    let (mut tree, queue) = build(Counter::new(1));
    let root = tree.root();
    let source = tree.widget_at::<Source>(&path(".0")).unwrap();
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
    let source = tree.widget_at::<Source>(&path(".0")).unwrap();
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root, root, root]);
    assert_eq!(counter(&mut tree).total, 12);
}

#[test]
fn reconciliation_replaces_receivers() {
    let (mut tree, queue) = build(Counter::new(2));
    let root = tree.root();
    let source_id = tree.find(&path(".0")).unwrap();

    counter(&mut tree).handlers = 1;
    tree.expand(root).unwrap();
    // The source is the same persistent widget.
    assert_eq!(tree.find(&path(".0")).unwrap(), source_id);
    let source = tree.widget_at::<Source>(&path(".0")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);

    counter(&mut tree).handlers = 0;
    tree.expand(root).unwrap();
    let source = tree.widget_at::<Source>(&path(".0")).unwrap();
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
    let source = tree.widget_at::<Source>(&path(".0")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [root]);
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn forward_through_rendered_widget() {
    let (mut tree, queue) = build(Counter::with_relay(1));
    let root = tree.root();
    let relay = tree.widget_at::<Relay>(&path(".0")).unwrap();
    assert_eq!(relay.triggered.receiver_count(), 1);
    let source = tree.widget_at::<Source>(&path(".0.0")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);

    // The event of the source goes to the relay, which emits its own event.
    let relay = tree.find(&path(".0")).unwrap();
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [relay, root]);
    assert_eq!(counter(&mut tree).total, 4);
}

#[test]
fn forward_follows_reconciliation() {
    let (mut tree, queue) = build(Counter::with_relay(1));
    let root = tree.root();
    let relay = tree.find(&path(".0")).unwrap();
    let renders = log_renders(&mut tree);

    // The relay is not rendered again, but the source reaches its new receivers.
    counter(&mut tree).handlers = 2;
    tree.expand(root).unwrap();
    assert_eq!(renders.take(), [root]);
    let source = tree.widget_at::<Source>(&path(".0.0")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [relay, root, root]);
    assert_eq!(counter(&mut tree).total, 8);

    // The source still calls the relay, which no longer has receivers.
    counter(&mut tree).handlers = 0;
    tree.expand(root).unwrap();
    assert_eq!(renders.take(), [root]);
    let source = tree.widget_at::<Source>(&path(".0.0")).unwrap();
    assert_eq!(source.triggered.receiver_count(), 1);
    source.triggered.emit(4);
    assert_eq!(process(&mut tree, &queue), [relay]);
    assert_eq!(counter(&mut tree).total, 8);
}
