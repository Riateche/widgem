use {
    super::*,
    crate::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        key::KeyPath,
        system::{System, SystemContext},
        test_widgets::{advance_time, log_builds, test_app},
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon, update_field},
        widgets::Text,
    },
    derive_more::Debug,
    tracing_test::traced_test,
};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn widget(value: u64) -> WidgetId {
    WidgetId::for_tests(value)
}

fn callback() -> Arc<ReceiverFn<()>> {
    Arc::new(|_widget: &mut dyn Widget, _event: Event<'_, ()>| {})
}

/// Adds a timer of the widget that ticks once.
fn once(timers: &mut Timers, widget_id: u64, deadline: Instant, duration: Duration) -> Timer {
    timers.add(widget(widget_id), deadline, duration, false, callback())
}

/// Adds a timer of the widget that ticks repeatedly.
fn repeating(timers: &mut Timers, widget_id: u64, deadline: Instant, duration: Duration) -> Timer {
    timers.add(widget(widget_id), deadline, duration, true, callback())
}

/// Runs a pass and returns the widgets whose timers have ticked, in the order of the ticks.
fn ticks(timers: &mut Timers, now: Instant) -> Vec<WidgetId> {
    timers.start_pass();
    let mut widgets = Vec::new();
    while let Some((widget_id, _)) = timers.pop_ready(now) {
        widgets.push(widget_id);
    }
    widgets
}

// Storage.

#[test]
fn one_shot_timer_ticks_once_at_deadline() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = once(&mut timers, 1, start + ms(100), ms(100));
    assert_eq!(timers.next_deadline(), Some(start + ms(100)));
    assert_eq!(ticks(&mut timers, start + ms(99)), []);
    assert_eq!(ticks(&mut timers, start + ms(100)), [widget(1)]);
    assert_eq!(timers.next_deadline(), None);
    assert_eq!(ticks(&mut timers, start + ms(1000)), []);
    // The timer exists while it has a handle.
    assert_eq!(timers.len(), 1);
    drop(timer);
    assert_eq!(timers.len(), 0);
}

#[test]
fn repeating_timer_ticks_every_interval() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let _timer = repeating(&mut timers, 1, start + ms(30), ms(10));
    assert_eq!(ticks(&mut timers, start + ms(29)), []);
    assert_eq!(ticks(&mut timers, start + ms(30)), [widget(1)]);
    assert_eq!(timers.next_deadline(), Some(start + ms(40)));
    assert_eq!(ticks(&mut timers, start + ms(39)), []);
    // The next tick is counted from the time the previous one was due.
    assert_eq!(ticks(&mut timers, start + ms(45)), [widget(1)]);
    assert_eq!(timers.next_deadline(), Some(start + ms(50)));
}

#[test]
fn repeating_timer_skips_missed_ticks() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let _timer = repeating(&mut timers, 1, start + ms(10), ms(10));
    assert_eq!(ticks(&mut timers, start + ms(55)), [widget(1)]);
    assert_eq!(timers.next_deadline(), Some(start + ms(65)));
    assert_eq!(ticks(&mut timers, start + ms(55)), []);
}

#[test]
fn timer_ticks_once_per_pass() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let _timer = repeating(&mut timers, 1, start, Duration::ZERO);
    assert_eq!(ticks(&mut timers, start), [widget(1)]);
    assert_eq!(ticks(&mut timers, start), [widget(1)]);
    // A timer that is always ready doesn't hold back the others.
    let _other = once(&mut timers, 2, start + ms(1), ms(1));
    assert_eq!(ticks(&mut timers, start + ms(1)), [widget(1), widget(2)]);
}

#[test]
fn earliest_tick_is_first() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let _late = once(&mut timers, 1, start + ms(20), ms(20));
    let _early = once(&mut timers, 2, start + ms(10), ms(10));
    let _same = once(&mut timers, 3, start + ms(10), ms(10));
    assert_eq!(timers.next_deadline(), Some(start + ms(10)));
    assert_eq!(
        ticks(&mut timers, start + ms(20)),
        [widget(2), widget(3), widget(1)]
    );
}

#[test]
fn reset_counts_duration_from_now() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = once(&mut timers, 1, start + ms(100), ms(100));
    timers.reset(&timer, start + ms(60));
    assert_eq!(ticks(&mut timers, start + ms(100)), []);
    assert_eq!(ticks(&mut timers, start + ms(160)), [widget(1)]);
    // A timer that has ticked is started again.
    timers.reset(&timer, start + ms(200));
    assert_eq!(timers.next_deadline(), Some(start + ms(300)));
    assert_eq!(ticks(&mut timers, start + ms(300)), [widget(1)]);
}

#[test]
fn reset_to_sets_deadline() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = repeating(&mut timers, 1, start + ms(100), ms(100));
    timers.reset_to(&timer, start + ms(30));
    assert_eq!(ticks(&mut timers, start + ms(30)), [widget(1)]);
    // The interval is not changed.
    assert_eq!(timers.next_deadline(), Some(start + ms(130)));
    timers.reset_to(&timer, start + ms(500));
    assert_eq!(ticks(&mut timers, start + ms(130)), []);
    assert_eq!(ticks(&mut timers, start + ms(500)), [widget(1)]);
}

#[test]
fn set_interval_changes_duration_and_resets() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = repeating(&mut timers, 1, start + ms(100), ms(100));
    timers.set_interval(&timer, ms(30), start + ms(90));
    assert_eq!(ticks(&mut timers, start + ms(100)), []);
    assert_eq!(ticks(&mut timers, start + ms(120)), [widget(1)]);
    assert_eq!(ticks(&mut timers, start + ms(150)), [widget(1)]);

    // The duration of a timer that is not repeating is used when it's reset.
    let single = once(&mut timers, 2, start + ms(1000), ms(1000));
    timers.set_interval(&single, ms(5), start + ms(150));
    assert_eq!(ticks(&mut timers, start + ms(155)), [widget(2)]);
    timers.reset(&single, start + ms(160));
    assert_eq!(ticks(&mut timers, start + ms(165)), [widget(2)]);
    assert_eq!(ticks(&mut timers, start + ms(170)), []);
}

#[test]
fn cancelled_timer_does_not_tick_until_reset() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = repeating(&mut timers, 1, start + ms(10), ms(10));
    timers.cancel(&timer);
    assert_eq!(timers.next_deadline(), None);
    assert_eq!(ticks(&mut timers, start + ms(100)), []);
    assert_eq!(timers.len(), 1);
    // Cancelling again changes nothing.
    timers.cancel(&timer);

    timers.reset(&timer, start + ms(100));
    assert_eq!(ticks(&mut timers, start + ms(110)), [widget(1)]);
    assert_eq!(ticks(&mut timers, start + ms(120)), [widget(1)]);
    timers.cancel(&timer);
    timers.reset_to(&timer, start + ms(121));
    assert_eq!(ticks(&mut timers, start + ms(121)), [widget(1)]);
}

#[test]
fn waiting_timer_works_without_handles() {
    let mut timers = Timers::new();
    let start = Instant::now();
    drop(once(&mut timers, 1, start + ms(10), ms(10)));
    drop(repeating(&mut timers, 2, start + ms(10), ms(10)));
    assert_eq!(timers.len(), 2);
    assert_eq!(ticks(&mut timers, start + ms(10)), [widget(1), widget(2)]);
    // The timer that has ticked for the last time is removed.
    assert_eq!(timers.len(), 1);
    assert_eq!(ticks(&mut timers, start + ms(20)), [widget(2)]);
    assert_eq!(timers.len(), 1);
}

#[test]
fn idle_timer_is_removed_when_all_handles_are_dropped() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = repeating(&mut timers, 1, start + ms(10), ms(10));
    let clone = timer.clone();
    timers.cancel(&timer);
    drop(timer);
    assert_eq!(timers.len(), 1);
    // The remaining handle works.
    timers.reset(&clone, start);
    assert_eq!(ticks(&mut timers, start + ms(10)), [widget(1)]);
    timers.cancel(&clone);
    drop(clone);
    assert_eq!(timers.len(), 0);
}

#[test]
fn timer_without_handles_is_removed_when_cancelled_by_tick() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let timer = once(&mut timers, 1, start + ms(10), ms(10));
    let clone = timer.clone();
    drop(timer);
    drop(clone);
    assert_eq!(timers.len(), 1);
    assert_eq!(ticks(&mut timers, start + ms(10)), [widget(1)]);
    assert_eq!(timers.len(), 0);
}

#[test]
fn remove_widget_removes_its_timers() {
    let mut timers = Timers::new();
    let start = Instant::now();
    let first = once(&mut timers, 1, start + ms(10), ms(10));
    let second = repeating(&mut timers, 1, start + ms(20), ms(20));
    let cancelled = once(&mut timers, 1, start + ms(30), ms(30));
    timers.cancel(&cancelled);
    let _other = once(&mut timers, 2, start + ms(40), ms(40));
    timers.remove_widget(widget(1));
    assert_eq!(timers.len(), 1);
    assert_eq!(timers.next_deadline(), Some(start + ms(40)));

    // The handles of the removed timers do nothing.
    timers.reset(&first, start);
    timers.reset_to(&second, start);
    timers.set_interval(&cancelled, ms(1), start);
    timers.cancel(&first);
    assert_eq!(timers.len(), 1);
    assert_eq!(ticks(&mut timers, start + ms(40)), [widget(2)]);
    // Removing a widget that has no timers is fine.
    timers.remove_widget(widget(1));
    timers.remove_widget(widget(3));
}

#[traced_test]
#[test]
fn timer_of_other_timers_is_ignored() {
    let mut timers = Timers::new();
    let mut other_timers = Timers::new();
    let start = Instant::now();
    let _timer = once(&mut timers, 1, start + ms(10), ms(10));
    // It has the same id as the timer above.
    let other = once(&mut other_timers, 2, start + ms(10), ms(10));
    timers.cancel(&other);
    timers.reset_to(&other, start + ms(500));
    assert!(logs_contain("timer belongs to another application"));
    assert_eq!(ticks(&mut timers, start + ms(10)), [widget(1)]);
}

#[traced_test]
#[test]
fn dropped_handles_that_do_not_fit_are_reported() {
    let mut timers = Timers::with_dropped_capacity(1);
    let start = Instant::now();
    let first = once(&mut timers, 1, start + ms(10), ms(10));
    let second = once(&mut timers, 2, start + ms(10), ms(10));
    timers.cancel(&first);
    timers.cancel(&second);
    drop(first);
    assert!(!logs_contain("too many dropped timers"));
    drop(second);
    assert!(logs_contain("too many dropped timers"));
    // The timer whose handle is not accounted for stays until its widget is removed.
    assert_eq!(timers.len(), 1);
    timers.remove_widget(widget(2));
    assert_eq!(timers.len(), 0);
}

#[traced_test]
#[test]
fn handle_dropped_after_timers_is_reported() {
    let mut timers = Timers::new();
    let timer = once(&mut timers, 1, Instant::now(), ms(10));
    drop(timers);
    drop(timer);
    assert!(logs_contain(
        "timer is dropped after the application it belongs to"
    ));
}

// Timers of the widgets of an application.

/// Counts the ticks of its timers and shows the number.
#[derive(Debug, Clone)]
struct Ticker {
    label: String,
    #[debug(skip)]
    common: WidgetCommon,
    ticks: u32,
    /// Number of calls of `postpone`.
    postponed: u32,
    /// The timer that `postpone` resets.
    timer: Option<Timer>,
    /// The widget that `update` was called for when the label changed.
    updated_as: Option<WidgetId>,
}

impl Ticker {
    fn new(label: &str) -> Self {
        Self {
            label: label.into(),
            common: WidgetCommon::default(),
            ticks: 0,
            postponed: 0,
            timer: None,
            updated_as: None,
        }
    }

    fn tick(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.ticks += 1;
        Ok(())
    }

    fn postpone(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        self.postponed += 1;
        if let Some(timer) = &self.timer {
            event.system().reset_timer(timer);
        }
        Ok(())
    }

    fn cancel(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if let Some(timer) = &self.timer {
            event.system().cancel_timer(timer);
        }
        Ok(())
    }
}

impl Build for Ticker {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new()
            .with_text(format!("{} ticks={}", self.label, self.ticks))
            .arc()
            .into())
    }
}

impl Widget for Ticker {
    /// Starts a timer of 10 ms when the label changes.
    fn update(
        &mut self,
        new: &dyn Widget,
        mut event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            label,
            common,
            ticks: _,
            postponed: _,
            timer: _,
            updated_as: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = update_field(&mut self.label, label);
        if !flags.is_empty() {
            self.updated_as = Some(event.system().widget_id());
            event.system().add_timer(ms(10), Self::tick);
        }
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

/// What a `Host` builds with the key `child`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Child {
    #[default]
    Ticker,
    RenamedTicker,
    Text,
    Nothing,
}

/// Builds a `Ticker`, another widget in its place, or nothing.
#[derive(Debug, Clone, Default)]
struct Host {
    child: Child,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Host {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let output = BuildOutput::new();
        match self.child {
            Child::Ticker => output.with_child(Ticker::new("first").with_key("child").arc()),
            Child::RenamedTicker => {
                output.with_child(Ticker::new("second").with_key("child").arc())
            }
            Child::Text => output.with_child(Text::new().with_text("text").with_key("child").arc()),
            Child::Nothing => Ok(output),
        }
    }
}

impl Widget for Host {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { child, common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = update_field(&mut self.child, child);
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

const TICKER: &str = ".child";

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn ticker_id(app: &App) -> WidgetId {
    app.ui().find(&path(TICKER)).unwrap()
}

fn ticker(app: &App) -> &Ticker {
    app.ui().widget_at::<Ticker>(&path(TICKER)).unwrap()
}

/// The text that the `Ticker` shows.
fn shown(app: &App) -> &str {
    let path = path(".child.#0");
    app.ui().widget_at::<Text>(&path).unwrap().text()
}

/// Calls `f` the way a handler of an event of the `Ticker` is called.
fn in_ticker<R>(app: &mut App, f: impl FnOnce(&mut Ticker, &mut SystemContext<'_>) -> R) -> R {
    let id = ticker_id(app);
    let (tree, system) = app.ui_and_system_mut();
    let widget = tree.widget_mut(id).unwrap();
    let ticker = widget.downcast_mut::<Ticker>().unwrap();
    let mut event = Event::new((), system, id);
    f(ticker, event.system())
}

/// Makes the `Host` build another child and brings the tree up to date.
fn set_child(app: &mut App, child: Child) {
    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap().child = child;
    tree.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

fn timer_count(app: &mut App) -> usize {
    app.system_mut().timers_mut().len()
}

#[test]
fn clock_of_tests_moves_only_when_advanced() {
    let mut system = System::new();
    let start = system.now();
    assert_eq!(system.now(), start);
    system.advance_clock(ms(250));
    assert_eq!(system.now(), start + ms(250));
}

#[test]
fn add_timer_calls_callback_once_and_rebuilds() {
    let mut app = test_app(Host::default()).unwrap();
    let id = ticker_id(&app);
    let start = app.system().now();
    assert_eq!(app.next_timer_deadline(), None);
    in_ticker(&mut app, |_, system| {
        system.add_timer(ms(100), Ticker::tick);
    });
    assert_eq!(app.next_timer_deadline(), Some(start + ms(100)));
    let builds = log_builds(app.ui_mut());

    advance_time(&mut app, ms(99));
    assert_eq!(ticker(&app).ticks, 0);
    assert_eq!(builds.take(), []);
    advance_time(&mut app, ms(1));
    assert_eq!(ticker(&app).ticks, 1);
    // The text it shows has changed, so the text is built as well.
    let text = app.ui().find(&path(".child.#0")).unwrap();
    assert_eq!(builds.take(), [id, text]);
    assert_eq!(shown(&app), "first ticks=1");

    // The timer had no handles, so it's removed after the tick.
    assert_eq!(app.next_timer_deadline(), None);
    assert_eq!(timer_count(&mut app), 0);
    advance_time(&mut app, ms(1000));
    assert_eq!(ticker(&app).ticks, 1);
}

#[test]
fn add_timer_at_ticks_at_instant() {
    let mut app = test_app(Host::default()).unwrap();
    let start = app.system().now();
    let timer = in_ticker(&mut app, |_, system| {
        system.add_timer_at(start + ms(40), Ticker::tick)
    });
    advance_time(&mut app, ms(39));
    assert_eq!(ticker(&app).ticks, 0);
    advance_time(&mut app, ms(1));
    assert_eq!(ticker(&app).ticks, 1);

    // Resetting it uses the time that was left when it was created.
    app.system_mut().reset_timer(&timer);
    assert_eq!(app.next_timer_deadline(), Some(start + ms(80)));
    advance_time(&mut app, ms(40));
    assert_eq!(ticker(&app).ticks, 2);
}

#[test]
fn add_interval_ticks_repeatedly() {
    let mut app = test_app(Host::default()).unwrap();
    in_ticker(&mut app, |_, system| {
        system.add_interval(ms(20), Ticker::tick);
    });
    advance_time(&mut app, ms(19));
    assert_eq!(ticker(&app).ticks, 0);
    for expected in 1..=5 {
        advance_time(&mut app, ms(20));
        assert_eq!(ticker(&app).ticks, expected);
    }
    assert_eq!(shown(&app), "first ticks=5");
    // Processing the events again without moving the clock changes nothing.
    app.process_events().unwrap();
    assert_eq!(ticker(&app).ticks, 5);
}

#[test]
fn add_interval_at_sets_first_tick() {
    let mut app = test_app(Host::default()).unwrap();
    let start = app.system().now();
    in_ticker(&mut app, |_, system| {
        system.add_interval_at(start + ms(100), ms(10), Ticker::tick);
    });
    advance_time(&mut app, ms(99));
    assert_eq!(ticker(&app).ticks, 0);
    advance_time(&mut app, ms(1));
    assert_eq!(ticker(&app).ticks, 1);
    advance_time(&mut app, ms(10));
    assert_eq!(ticker(&app).ticks, 2);
    advance_time(&mut app, ms(9));
    assert_eq!(ticker(&app).ticks, 2);
}

#[test]
fn timer_changes_through_system_apply() {
    let mut app = test_app(Host::default()).unwrap();
    let timer = in_ticker(&mut app, |_, system| {
        system.add_interval(ms(50), Ticker::tick)
    });
    let start = app.system().now();
    advance_time(&mut app, ms(40));
    app.system_mut().reset_timer(&timer);
    advance_time(&mut app, ms(40));
    assert_eq!(ticker(&app).ticks, 0);
    advance_time(&mut app, ms(10));
    assert_eq!(ticker(&app).ticks, 1);

    app.system_mut().reset_timer_to(&timer, start + ms(95));
    advance_time(&mut app, ms(5));
    assert_eq!(ticker(&app).ticks, 2);

    app.system_mut().set_interval(&timer, ms(7));
    advance_time(&mut app, ms(7));
    assert_eq!(ticker(&app).ticks, 3);
    advance_time(&mut app, ms(7));
    assert_eq!(ticker(&app).ticks, 4);

    app.system_mut().cancel_timer(&timer);
    assert_eq!(app.next_timer_deadline(), None);
    advance_time(&mut app, ms(100));
    assert_eq!(ticker(&app).ticks, 4);
    app.system_mut().reset_timer(&timer);
    advance_time(&mut app, ms(7));
    assert_eq!(ticker(&app).ticks, 5);
}

#[test]
fn reset_in_callback_prevents_tick_that_is_due() {
    let mut app = test_app(Host::default()).unwrap();
    // Both timers are due at the same time; `postpone` is called first.
    in_ticker(&mut app, |ticker, system| {
        system.add_timer(ms(10), Ticker::postpone);
        ticker.timer = Some(system.add_timer(ms(10), Ticker::tick));
    });
    advance_time(&mut app, ms(10));
    assert_eq!(ticker(&app).postponed, 1);
    assert_eq!(ticker(&app).ticks, 0);
    advance_time(&mut app, ms(9));
    assert_eq!(ticker(&app).ticks, 0);
    advance_time(&mut app, ms(1));
    assert_eq!(ticker(&app).ticks, 1);
}

#[test]
fn cancel_in_callback_prevents_tick_that_is_due() {
    let mut app = test_app(Host::default()).unwrap();
    in_ticker(&mut app, |ticker, system| {
        system.add_timer(ms(10), Ticker::cancel);
        ticker.timer = Some(system.add_interval(ms(10), Ticker::tick));
    });
    advance_time(&mut app, ms(100));
    advance_time(&mut app, ms(100));
    assert_eq!(ticker(&app).ticks, 0);
    // The cancelled timer exists while the widget has its handle.
    assert_eq!(timer_count(&mut app), 1);
    in_ticker(&mut app, |ticker, _| ticker.timer = None);
    assert_eq!(timer_count(&mut app), 0);
}

#[test]
fn timers_are_removed_with_widget() {
    let mut app = test_app(Host::default()).unwrap();
    let timer = in_ticker(&mut app, |ticker, system| {
        ticker.timer = Some(system.add_interval(ms(10), Ticker::tick));
        system.add_timer(ms(10), Ticker::tick);
        system.add_timer(ms(500), Ticker::tick)
    });
    assert_eq!(timer_count(&mut app), 3);
    set_child(&mut app, Child::Nothing);
    assert_eq!(timer_count(&mut app), 0);
    assert_eq!(app.next_timer_deadline(), None);

    // A handle that outlives the widget does nothing, and nothing ticks.
    app.system_mut().reset_timer(&timer);
    assert_eq!(app.next_timer_deadline(), None);
    set_child(&mut app, Child::Ticker);
    advance_time(&mut app, ms(1000));
    assert_eq!(ticker(&app).ticks, 0);
}

#[test]
fn timers_are_removed_with_widget_replaced_by_another_type() {
    let mut app = test_app(Host::default()).unwrap();
    in_ticker(&mut app, |_, system| {
        system.add_interval(ms(10), Ticker::tick);
    });
    set_child(&mut app, Child::Text);
    assert_eq!(timer_count(&mut app), 0);
    advance_time(&mut app, ms(100));
    let text = app.ui().widget_at::<Text>(&path(TICKER)).unwrap();
    assert_eq!(text.text(), "text");
}

#[test]
fn timers_are_kept_when_widget_is_updated() {
    let mut app = test_app(Host::default()).unwrap();
    in_ticker(&mut app, |_, system| {
        system.add_timer(ms(100), Ticker::tick);
    });
    set_child(&mut app, Child::RenamedTicker);
    advance_time(&mut app, ms(100));
    // The timer above and the timer added by `update`.
    assert_eq!(ticker(&app).ticks, 2);
    assert_eq!(shown(&app), "second ticks=2");
}

#[test]
fn update_receives_event_of_updated_widget() {
    let mut app = test_app(Host::default()).unwrap();
    let id = ticker_id(&app);
    assert_eq!(ticker(&app).updated_as, None);
    set_child(&mut app, Child::RenamedTicker);
    assert_eq!(ticker(&app).updated_as, Some(id));
    assert_eq!(ticker(&app).ticks, 0);
    // The timer added by `update` belongs to the widget.
    advance_time(&mut app, ms(10));
    assert_eq!(ticker(&app).ticks, 1);
}

#[traced_test]
#[test]
fn failed_callback_is_logged() {
    fn fail(_ticker: &mut Ticker, _event: Event<'_, ()>) -> anyhow::Result<()> {
        anyhow::bail!("out of ticks")
    }

    let mut app = test_app(Host::default()).unwrap();
    in_ticker(&mut app, |_, system| {
        system.add_timer(ms(1), fail);
        // A callback for a widget of another type is not called.
        system.add_timer(ms(1), |_: &mut Text, _| panic!("called on a wrong widget"));
    });
    advance_time(&mut app, ms(1));
    assert!(logs_contain("event handler failed: out of ticks"));
    assert!(logs_contain("event handler expects a widget of type"));
}
