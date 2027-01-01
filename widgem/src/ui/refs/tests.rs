use {
    super::*,
    crate::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        key::KeyPath,
        property::Property,
        system::SystemContext,
        test_widgets::{Proxy, keyed, log_builds, log_events, log_lifecycle, test_app_with_font},
        widget::{Build, Widget, WidgetArc, WidgetCommon},
        widget_ref::{DynWidgetRef, WidgetRef},
        widgets::Block,
    },
    anyhow::bail,
    derive_more::Debug,
    tracing_test::traced_test,
};

/// Receives calls.
#[derive(Debug, Clone, Widget)]
struct Buddy {
    /// The payloads of the calls.
    received: Vec<u32>,
    /// The widgets that the calls were made on, according to their events.
    called_as: Vec<WidgetId>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Buddy {
    /// Fails if the payload is 0.
    fn hello(&mut self, mut event: Event<'_, u32>) -> anyhow::Result<()> {
        if *event.data() == 0 {
            bail!("zero is not accepted");
        }
        self.called_as.push(event.system().widget_id());
        self.received.push(event.into_data());
        Ok(())
    }
}

impl Build for Buddy {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

/// Has a reference to a `Buddy` as a property.
#[derive(Debug, Clone, Widget)]
struct Caller {
    #[property(copy)]
    buddy: Property<WidgetRef<Buddy>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Caller {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

/// Builds a `Buddy` at `.buddy` and a `Caller` with a reference to it at `.caller`.
#[derive(Debug, Clone, Widget)]
struct Pair {
    /// Whether the reference is the one kept in the widget and not the one
    /// created in `build`.
    is_stored: bool,
    stored: WidgetRef<Buddy>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Pair {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let built = ctx.new_ref();
        let buddy = if self.is_stored { self.stored } else { built };
        BuildOutput::new()
            .with_child(Buddy::new().with_ref(buddy).with_key("buddy").arc())?
            .with_child(Caller::new().with_buddy(buddy).with_key("caller").arc())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Block {
    let mut layout = Block::new();
    for (key, child) in children {
        layout = layout.with_child(keyed(key, child)).unwrap();
    }
    layout
}

/// Creates an application whose root widget is a `Proxy` that builds `content` at `.0`.
fn app(content: impl Widget) -> App {
    test_app_with_font(Proxy::new(content.arc()))
}

/// Replaces the widget built by the root `Proxy`.
fn set_content(app: &mut App, content: impl Widget) {
    let root = app.ui().root();
    let widget = app.ui_mut().widget_mut(root).unwrap();
    widget.downcast_mut::<Proxy>().unwrap().content = content.arc();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
}

/// Builds the `Pair` at `.0` again.
fn rebuild_pair(app: &mut App, change: impl FnOnce(&mut Pair)) {
    let pair = id(app, ".#0");
    let widget = app.ui_mut().widget_mut(pair).unwrap();
    change(widget.downcast_mut().unwrap());
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, pair).unwrap();
    app.process_events().unwrap();
}

/// Sends a call of `Buddy::hello` on behalf of the root widget.
fn call(app: &mut App, target: WidgetRef<Buddy>, payload: u32) {
    let root = app.ui().root();
    SystemContext::new(app.system_mut(), root).call_widget(target, Buddy::hello, payload);
}

fn received(app: &App, at: &str) -> Vec<u32> {
    let buddy = app.ui().widget_at::<Buddy>(&path(at)).unwrap();
    buddy.received.clone()
}

fn caller_ref(app: &App, at: &str) -> WidgetRef<Buddy> {
    app.ui().widget_at::<Caller>(&path(at)).unwrap().buddy()
}

/// The references attached to the widget, according to the widget and to the registry.
fn attached(app: &App, at: &str) -> Vec<WidgetRefId> {
    let id = id(app, at);
    let refs = app.ui().widget(id).unwrap().common().refs().to_vec();
    assert_eq!(app.ui().refs.refs_of(id), refs);
    refs
}

/// Paths of the widgets that the reference is attached to.
fn widgets_of(app: &App, widget_ref: impl Into<DynWidgetRef>) -> Vec<String> {
    let widgets = app.ui().refs.widgets_of(widget_ref.into().id());
    widgets
        .map(|id| app.ui().path_of(id).unwrap().to_string())
        .collect()
}

// Registry.

#[test]
fn attached_refs_are_found_and_forgotten() {
    let (a, b) = (WidgetRef::new(), DynWidgetRef::new());
    let buddy = || Buddy::new().with_ref(a).with_dyn_ref(b).with_ref(a);
    let mut app = app(layout(vec![
        ("buddy", buddy().arc()),
        ("plain", Buddy::new().arc()),
        ("other", Caller::new().with_dyn_ref(b).arc()),
    ]));
    assert_eq!(attached(&app, ".#0.buddy"), [a.id(), b.id()]);
    assert_eq!(attached(&app, ".#0.plain"), []);
    assert_eq!(widgets_of(&app, a), [".#0.buddy"]);
    assert_eq!(widgets_of(&app, b), [".#0.buddy", ".#0.other"]);
    assert_eq!(widgets_of(&app, DynWidgetRef::new()), [""; 0]);
    assert_eq!(app.ui().refs.sizes(), (2, 2));

    // A widget that is built without a reference loses it.
    let other = Caller::new().arc();
    set_content(
        &mut app,
        layout(vec![("buddy", buddy().arc()), ("other", other)]),
    );
    assert_eq!(widgets_of(&app, b), [".#0.buddy"]);
    assert_eq!(app.ui().refs.sizes(), (1, 2));

    set_content(&mut app, layout(vec![]));
    assert_eq!(widgets_of(&app, a), [""; 0]);
    assert_eq!(app.ui().refs.sizes(), (0, 0));
}

#[test]
fn ref_created_in_build_is_stable_and_its_users_are_not_modified() {
    let mut app = app(Pair::new());
    let buddy = caller_ref(&app, ".#0.caller");
    assert_eq!(attached(&app, ".#0.buddy"), [buddy.id()]);

    let builds = log_builds(app.ui_mut());
    let lifecycle = log_lifecycle(app.ui_mut());
    for _ in 0..2 {
        rebuild_pair(&mut app, |_| {});
        assert_eq!(caller_ref(&app, ".#0.caller"), buddy);
        assert_eq!(attached(&app, ".#0.buddy"), [buddy.id()]);
        // The widgets that have received the reference are not built again.
        assert_eq!(builds.take(), [id(&app, ".#0")]);
        assert_eq!(lifecycle.take(), []);
    }
    // Their built values are equal to the widgets, so they are not modified at all.
    for (at, built) in [
        (".#0.buddy", Buddy::new().with_ref(buddy).arc()),
        (".#0.caller", Caller::new().with_buddy(buddy).arc()),
    ] {
        let id = id(&app, at);
        let (ui, system) = app.ui_and_system_mut();
        let event = Event::new((), system, id);
        let flags = ui.widget_mut(id).unwrap().update(&*built, event);
        assert_eq!(flags, Ok(UpdateFlags::empty()), "{at}");
    }

    call(&mut app, buddy, 7);
    app.process_events().unwrap();
    assert_eq!(received(&app, ".#0.buddy"), [7]);
}

#[test]
fn another_ref_modifies_the_widgets_that_receive_it() {
    let mut app = app(Pair::new());
    let built = caller_ref(&app, ".#0.caller");
    let builds = log_builds(app.ui_mut());
    rebuild_pair(&mut app, |pair| pair.is_stored = true);
    let stored = caller_ref(&app, ".#0.caller");
    assert_ne!(stored, built);
    assert_eq!(attached(&app, ".#0.buddy"), [stored.id()]);
    assert_eq!(widgets_of(&app, built), [""; 0]);
    assert_eq!(app.ui().refs.sizes(), (1, 1));
    // The widget that has the reference as a property is built again, so it can
    // pass the reference on. The widget that the reference is attached to is not.
    assert_eq!(builds.take(), [id(&app, ".#0"), id(&app, ".#0.caller")]);
}

#[test]
fn ref_kept_in_hidden_field_is_stable() {
    let mut app = app(Pair::new());
    rebuild_pair(&mut app, |pair| pair.is_stored = true);
    let stored = caller_ref(&app, ".#0.caller");
    rebuild_pair(&mut app, |_| {});
    assert_eq!(caller_ref(&app, ".#0.caller"), stored);
    assert_eq!(attached(&app, ".#0.buddy"), [stored.id()]);

    // A new built value of the widget has another reference, and it's not taken.
    set_content(&mut app, Pair::new());
    rebuild_pair(&mut app, |pair| assert!(pair.is_stored));
    assert_eq!(caller_ref(&app, ".#0.caller").id(), stored.id());
}

// Calls.

#[test]
fn call_is_queued_and_made_on_the_widget_of_the_ref() {
    let buddy = WidgetRef::new();
    let mut app = app(layout(vec![
        ("a", Buddy::new().arc()),
        ("buddy", Buddy::new().with_ref(buddy).arc()),
    ]));
    let events = log_events(app.ui_mut());
    call(&mut app, buddy, 1);
    call(&mut app, buddy, 2);
    // Nothing is called until the events are handled.
    assert_eq!(received(&app, ".#0.buddy"), [0; 0]);
    assert_eq!(events.take(), []);

    app.process_events().unwrap();
    assert_eq!(received(&app, ".#0.buddy"), [1, 2]);
    assert_eq!(received(&app, ".#0.a"), [0; 0]);
    let id = id(&app, ".#0.buddy");
    assert_eq!(events.take(), [id, id]);
    // The event is an event of the widget that is called.
    let widget = app.ui().widget_at::<Buddy>(&path(".#0.buddy")).unwrap();
    assert_eq!(widget.called_as, [id, id]);
}

#[traced_test]
#[test]
fn failed_call_is_logged() {
    let buddy = WidgetRef::new();
    let mut app = app(Buddy::new().with_ref(buddy));
    call(&mut app, buddy, 0);
    app.process_events().unwrap();
    assert_eq!(received(&app, ".#0"), [0; 0]);
    assert!(logs_contain("widget call failed: zero is not accepted"));
}

#[traced_test]
#[test]
fn call_of_ref_without_a_widget_is_discarded() {
    let buddy = WidgetRef::new();
    let mut app = app(layout(vec![("buddy", Buddy::new().with_ref(buddy).arc())]));
    let events = log_events(app.ui_mut());
    call(&mut app, WidgetRef::new(), 1);
    app.process_events().unwrap();
    assert_eq!(events.take(), []);

    // The widget is removed before the call is made.
    call(&mut app, buddy, 2);
    let root = app.ui().root();
    let widget = app.ui_mut().widget_mut(root).unwrap();
    widget.downcast_mut::<Proxy>().unwrap().content = layout(vec![]).arc();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
    assert_eq!(events.take(), []);
    assert!(!logs_contain("WARN"));
    assert!(!logs_contain("ERROR"));
}

#[traced_test]
#[test]
fn call_of_ref_with_two_widgets_is_made_on_the_first() {
    let buddy = WidgetRef::new();
    let mut app = app(layout(vec![
        ("first", Buddy::new().with_ref(buddy).arc()),
        ("second", Buddy::new().with_ref(buddy).arc()),
    ]));
    assert!(id(&app, ".#0.first") < id(&app, ".#0.second"));
    call(&mut app, buddy, 3);
    app.process_events().unwrap();
    assert_eq!(received(&app, ".#0.first"), [3]);
    assert_eq!(received(&app, ".#0.second"), [0; 0]);
    assert!(logs_contain(
        "widget reference is attached to multiple widgets"
    ));
}

#[traced_test]
#[test]
fn call_of_widget_of_another_type_is_not_made() {
    let buddy = WidgetRef::<Buddy>::new();
    let mut app = app(layout(vec![(
        "caller",
        Caller::new().with_dyn_ref(buddy.into()).arc(),
    )]));
    call(&mut app, buddy, 4);
    app.process_events().unwrap();
    assert!(logs_contain("widget reference expects a widget of type"));
    assert!(logs_contain("Buddy, got Caller"));
}

#[traced_test]
#[test]
fn dyn_call_is_made_on_a_widget_of_any_type() {
    let target = DynWidgetRef::new();
    let mut app = app(layout(vec![(
        "buddy",
        Buddy::new().with_dyn_ref(target).arc(),
    )]));
    let root = app.ui().root();
    let system = SystemContext::new(app.system_mut(), root);
    system.call_dyn_widget(
        target,
        |widget: &mut dyn Widget, event: Event<'_, &str>| {
            let buddy = widget.downcast_mut::<Buddy>().unwrap();
            buddy.received.push(event.data().len() as u32);
            Ok(())
        },
        "hello",
    );
    system.call_dyn_widget(
        target,
        |_: &mut dyn Widget, event: Event<'_, &str>| bail!("no {}", event.data()),
        "way",
    );
    app.process_events().unwrap();
    assert_eq!(received(&app, ".#0.buddy"), [5]);
    assert!(logs_contain("widget call failed: no way"));
}
