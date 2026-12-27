use {
    crate::declarative::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::Event,
        input::{KeyEvents, KeyboardInput, WidgetWithKeyEvents},
        key::{Key, KeyPath},
        test_widgets::{KeyCode, key_input, log_builds, test_app},
        tree::WidgetId,
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
        widgets::Block,
    },
    anyhow::bail,
    derive_more::Debug,
    std::{
        mem,
        sync::{Arc, Mutex},
    },
    tracing_test::traced_test,
    winit::event::ElementState,
};

/// List of reports of the widgets of a `Scene`. Clones share the list.
#[derive(Debug, Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, entry: String) {
        self.0.lock().unwrap().push(entry);
    }

    /// Returns the reports added since the previous call.
    fn take(&self) -> Vec<String> {
        mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A widget that reports the keyboard events dispatched to it to `log`,
/// starting with `name`.
#[derive(Debug, Clone)]
struct Probe {
    name: &'static str,
    log: Log,
    /// Whether `keyboard_input` consumes the event.
    consume: bool,
    /// Whether `keyboard_input` fails.
    fail: bool,
    /// Path of the key event delegate relative to this widget.
    delegate: Option<&'static str>,
    children: Children,
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    common: WidgetCommon,
    /// The widget that the last keyboard event was created for, according to the event.
    handled_as: Option<WidgetId>,
}

impl Probe {
    fn new(name: &'static str, scene: &Scene) -> Self {
        Self {
            name,
            log: scene.log.clone(),
            consume: scene.consuming.contains(&name),
            fail: scene.failing == Some(name),
            delegate: None,
            children: Children::default(),
            key_events: KeyEvents::default(),
            common: WidgetCommon::default(),
            handled_as: None,
        }
    }

    fn with_delegate(mut self, delegate: Option<&'static str>) -> Self {
        self.delegate = delegate;
        self
    }

    fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> Self {
        self.children.add(key, widget).unwrap();
        self
    }
}

impl Build for Probe {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Probe {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            name,
            log,
            consume,
            fail,
            delegate,
            children,
            key_events,
            common,
            handled_as: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.name = name;
        self.log = log.clone();
        self.consume = *consume;
        self.fail = *fail;
        self.delegate = *delegate;
        let mut flags = UpdateFlags::default();
        flags |= self.children.update(children);
        flags |= self.key_events.update(key_events);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_key_events_mut(&mut self) -> Option<&mut dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<KeyEvents> for Probe {
    fn as_ref(&self) -> &KeyEvents {
        &self.key_events
    }
}

impl AsMut<KeyEvents> for Probe {
    fn as_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl WidgetWithKeyEvents for Probe {
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.log
            .push(format!("{} key {:?}", self.name, event.data().state));
        self.handled_as = Some(event.system().widget_id());
        if self.fail {
            bail!("{} failed", self.name);
        }
        Ok(self.consume)
    }

    fn key_event_delegate(&self) -> Option<KeyPath> {
        self.delegate.map(path)
    }
}

/// The root widget. It builds probes and a text, and registers after handlers
/// for the `keyboard_input` events of the probes, which report them to `log`
/// starting with `after`. The before handlers (see `with_before_handlers`)
/// report them starting with `before`:
///
/// ```text
/// root            Scene
/// .0              Probe "host"
/// .0.inner        Probe "inner"
/// .0.inner.leaf   Probe "leaf"
/// .0.label        Block
/// ```
#[derive(Debug, Clone, Default, Widget)]
struct Scene {
    log: Log,
    /// Names of the probes that consume the events.
    consuming: Vec<&'static str>,
    /// Name of the probe whose callback fails.
    failing: Option<&'static str>,
    /// Path, relative to the `host` probe, that it names as its delegate.
    host_delegate: Option<&'static str>,
    /// Path, relative to the `inner` probe, that it names as its delegate.
    inner_delegate: Option<&'static str>,
    /// Whether before handlers are registered for the events of the probes.
    before_handlers: bool,
    /// Names of the probes whose events are consumed by the before handlers.
    consuming_before: Vec<&'static str>,
    /// Name of the probe that is disabled.
    disabled: Option<&'static str>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Scene {
    /// A scene where `host` delegates to `inner`, and `inner` delegates to `leaf`.
    fn chain() -> Self {
        Self {
            host_delegate: Some(".inner"),
            inner_delegate: Some(".leaf"),
            ..Self::default()
        }
    }

    fn consuming(mut self, name: &'static str) -> Self {
        self.consuming.push(name);
        self
    }

    /// Makes the scene register before handlers for the events of the probes.
    fn with_before_handlers(mut self) -> Self {
        self.before_handlers = true;
        self
    }

    /// Makes the before handler registered for the events of the probe consume them.
    fn consuming_before(mut self, name: &'static str) -> Self {
        self.consuming_before.push(name);
        self.with_before_handlers()
    }

    /// Reports an event of a probe received by a before handler and returns
    /// whether the handler consumes it.
    fn before(&mut self, name: &str, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.log
            .push(format!("before {name} key {:?}", event.data().state));
        Ok(self.consuming_before.contains(&name))
    }

    /// Reports an event of a probe received by an after handler.
    fn after(&mut self, name: &str, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.log
            .push(format!("after {name} key {:?}", event.data().state));
        Ok(())
    }

    fn before_host_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.before("host", event)
    }

    fn before_inner_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.before("inner", event)
    }

    fn before_leaf_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.before("leaf", event)
    }

    fn after_host_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.after("host", event)
    }

    fn after_inner_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.after("inner", event)
    }

    fn after_leaf_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.after("leaf", event)
    }
}

impl Build for Scene {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut leaf = Probe::new("leaf", self).after_keyboard_input(ctx, Self::after_leaf_key);
        let mut inner = Probe::new("inner", self)
            .with_delegate(self.inner_delegate)
            .after_keyboard_input(ctx, Self::after_inner_key);
        let mut host = Probe::new("host", self)
            .with_delegate(self.host_delegate)
            .after_keyboard_input(ctx, Self::after_host_key);
        if self.before_handlers {
            leaf = leaf.before_keyboard_input(ctx, Self::before_leaf_key);
            inner = inner.before_keyboard_input(ctx, Self::before_inner_key);
            host = host.before_keyboard_input(ctx, Self::before_host_key);
        }
        let leaf = leaf.with_enabled(self.disabled != Some("leaf"));
        let inner = inner.with_enabled(self.disabled != Some("inner"));
        let host = host.with_enabled(self.disabled != Some("host"));
        let inner = inner.with_child("leaf", leaf.arc());
        let host = host
            .with_child("inner", inner.arc())
            .with_child("label", Block::new().arc());
        Ok(host.arc().into())
    }
}

const HOST: &str = ".0";
const INNER: &str = ".0.inner";
const LEAF: &str = ".0.inner.leaf";
const LABEL: &str = ".0.label";

struct Fixture {
    app: App,
    log: Log,
}

impl Fixture {
    fn new(scene: Scene) -> Self {
        let log = scene.log.clone();
        let app = test_app(scene).unwrap();
        Self { app, log }
    }

    fn id(&self, at: &str) -> WidgetId {
        self.app.ui().find(&path(at)).unwrap()
    }

    /// Dispatches a key event to the widget at the path and processes the events.
    /// Returns whether the event was consumed and the reports of the widgets.
    fn send(&mut self, at: &str, action: ElementState) -> (bool, Vec<String>) {
        let is_consumed = self.app.keyboard_input(&path(at), key(action)).unwrap();
        (is_consumed, self.log.take())
    }

    /// Presses a key in the widget at the path.
    fn press(&mut self, at: &str) -> (bool, Vec<String>) {
        self.send(at, ElementState::Pressed)
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn key(action: ElementState) -> KeyboardInput {
    key_input(KeyCode::Char('a'), action)
}

#[test]
fn event_goes_to_widget_only_if_it_has_no_delegate() {
    let mut fixture = Fixture::new(Scene::default());
    assert_eq!(
        fixture.press(HOST),
        (
            false,
            vec![
                "host key Pressed".to_string(),
                // The handler registered by the parent is called after the dispatch.
                "after host key Pressed".to_string(),
            ]
        )
    );
    assert_eq!(
        fixture.press(LEAF),
        (
            false,
            vec![
                "leaf key Pressed".to_string(),
                "after leaf key Pressed".to_string()
            ]
        )
    );
}

#[test]
fn unconsumed_event_goes_down_the_delegate_chain() {
    let mut fixture = Fixture::new(Scene::chain());
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            // The after handlers of a widget are called before the event
            // goes on to its delegate.
            "host key Pressed",
            "after host key Pressed",
            "inner key Pressed",
            "after inner key Pressed",
            "leaf key Pressed",
            "after leaf key Pressed",
        ]
    );

    // Releases are dispatched in the same way.
    let (is_consumed, reports) = fixture.send(HOST, ElementState::Released);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "host key Released",
            "after host key Released",
            "inner key Released",
            "after inner key Released",
            "leaf key Released",
            "after leaf key Released",
        ]
    );
}

#[test]
fn event_of_delegate_belongs_to_delegate() {
    let mut fixture = Fixture::new(Scene::chain());
    fixture.press(HOST);
    for at in [HOST, INNER, LEAF] {
        let probe = fixture.app.ui().widget_at::<Probe>(&path(at)).unwrap();
        assert_eq!(probe.handled_as, Some(fixture.id(at)), "{at}");
    }
}

#[test]
fn dispatch_can_start_at_delegate() {
    let mut fixture = Fixture::new(Scene::chain());
    let (is_consumed, reports) = fixture.press(INNER);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "inner key Pressed",
            "after inner key Pressed",
            "leaf key Pressed",
            "after leaf key Pressed",
        ]
    );
}

#[test]
fn consumed_event_is_not_passed_to_delegate() {
    let mut fixture = Fixture::new(Scene::chain().consuming("host"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    // The after handlers of the consumer are not called.
    assert_eq!(reports, ["host key Pressed"]);

    let mut fixture = Fixture::new(Scene::chain().consuming("inner"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(
        reports,
        [
            "host key Pressed",
            "after host key Pressed",
            "inner key Pressed"
        ]
    );

    let mut fixture = Fixture::new(Scene::chain().consuming("leaf"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(reports.len(), 5);
}

#[test]
fn widgets_that_received_event_are_returned_and_built() {
    let mut fixture = Fixture::new(Scene::chain().consuming("inner"));
    let [host, inner] = [HOST, INNER].map(|at| fixture.id(at));
    let (tree, system) = fixture.app.ui_and_system_mut();
    let (is_consumed, touched) = tree
        .keyboard_input(system, host, key(ElementState::Pressed))
        .unwrap();
    assert!(is_consumed);
    // The scene has handled the event of the host with its after handler.
    let root = fixture.id("root");
    assert_eq!(touched, [host, root, inner]);
    fixture.app.process_events().unwrap();
    fixture.log.take();

    let builds = log_builds(fixture.app.ui_mut());
    fixture.press(HOST);
    // The handlers of the scene are called first, then everything is built once.
    assert_eq!(builds.take()[..3], [root, host, inner]);
}

#[traced_test]
#[test]
fn failed_callback_does_not_consume_and_after_handlers_are_called() {
    let mut scene = Scene::chain().consuming("host");
    scene.failing = Some("host");
    let mut fixture = Fixture::new(scene);
    let host = fixture.id(HOST);
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "host key Pressed",
            "after host key Pressed",
            "inner key Pressed",
            "after inner key Pressed",
            "leaf key Pressed",
            "after leaf key Pressed",
        ]
    );
    assert!(logs_contain(&format!(
        "`keyboard_input` handler failed: host failed id={host}"
    )));
}

#[test]
fn delegate_can_be_on_any_nested_level() {
    // The host skips `inner`.
    let mut fixture = Fixture::new(Scene {
        host_delegate: Some(".inner.leaf"),
        ..Scene::default()
    });
    let [root, host, leaf] = ["root", HOST, LEAF].map(|at| fixture.id(at));
    let (tree, system) = fixture.app.ui_and_system_mut();
    let (is_consumed, touched) = tree
        .keyboard_input(system, host, key(ElementState::Pressed))
        .unwrap();
    assert!(!is_consumed);
    assert_eq!(touched, [host, root, leaf, root]);
    fixture.app.process_events().unwrap();
    assert_eq!(
        fixture.log.take(),
        [
            "host key Pressed",
            "after host key Pressed",
            "leaf key Pressed",
            "after leaf key Pressed",
        ]
    );

    // A nested delegate can consume the event and can have its own delegate.
    let mut fixture = Fixture::new(Scene {
        host_delegate: Some(".inner.leaf"),
        ..Scene::default().consuming("leaf")
    });
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(reports.len(), 3);
}

/// Presses a key in the host of a scene where the host names `delegate` as its delegate.
/// Checks that only the host receives the event and that `warning` is logged
/// with the id of the host. Returns the id.
fn press_with_bad_delegate(delegate: &'static str) -> WidgetId {
    let mut fixture = Fixture::new(Scene {
        host_delegate: Some(delegate),
        ..Scene::default()
    });
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(!is_consumed);
    assert_eq!(reports, ["host key Pressed", "after host key Pressed"]);
    fixture.id(HOST)
}

#[traced_test]
#[test]
fn delegate_that_is_not_a_descendant_is_ignored_with_warning() {
    let host = press_with_bad_delegate(".missing");
    assert!(logs_contain(&format!(
        "key event delegate `.missing` is not a descendant of the widget id={host}"
    )));
    // The first key is found, the second one is not.
    press_with_bad_delegate(".inner.missing");
    assert!(logs_contain(&format!(
        "key event delegate `.inner.missing` is not a descendant of the widget id={host}"
    )));
    // A path is relative to the widget, not to the root.
    press_with_bad_delegate(".0.inner");
    assert!(logs_contain(&format!(
        "key event delegate `.0.inner` is not a descendant of the widget id={host}"
    )));
}

#[traced_test]
#[test]
fn widget_cannot_be_its_own_delegate() {
    let host = press_with_bad_delegate("root");
    assert!(logs_contain(&format!(
        "key event delegate of the widget is the widget itself id={host}"
    )));
}

#[traced_test]
#[test]
fn delegate_without_key_events_is_ignored_with_warning() {
    let host = press_with_bad_delegate(".label");
    assert!(logs_contain(&format!(
        "key event delegate `.label` does not have keyboard events id={host}"
    )));
}

#[test]
fn dispatch_to_unknown_widget_or_widget_without_key_events_is_an_error() {
    let mut fixture = Fixture::new(Scene::chain());
    let label = fixture.id(LABEL);
    let (tree, system) = fixture.app.ui_and_system_mut();
    let error = tree
        .keyboard_input(system, label, key(ElementState::Pressed))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("widget {label} does not have keyboard events")
    );
    let missing = WidgetId::for_tests(1000);
    let error = tree
        .keyboard_input(system, missing, key(ElementState::Pressed))
        .unwrap_err();
    assert_eq!(error.to_string(), format!("no widget {missing}"));
    assert_eq!(fixture.log.take(), Vec::<String>::new());
}

#[test]
fn before_handler_is_called_before_the_widget() {
    let mut fixture = Fixture::new(Scene::chain().with_before_handlers());
    let (is_consumed, reports) = fixture.press(INNER);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "before inner key Pressed",
            "inner key Pressed",
            "after inner key Pressed",
            "before leaf key Pressed",
            "leaf key Pressed",
            "after leaf key Pressed",
        ]
    );

    // An event consumed by the widget is not passed to the after handlers.
    let mut fixture = Fixture::new(Scene::chain().with_before_handlers().consuming("leaf"));
    let (is_consumed, reports) = fixture.press(LEAF);
    assert!(is_consumed);
    assert_eq!(reports, ["before leaf key Pressed", "leaf key Pressed"]);
}

#[test]
fn event_consumed_by_before_handler_goes_no_further() {
    let mut fixture = Fixture::new(Scene::chain().consuming_before("inner"));
    let [root, inner] = ["root", INNER].map(|at| fixture.id(at));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    // Neither `inner`, nor its after handler, nor its delegate receive the event.
    assert_eq!(
        reports,
        [
            "before host key Pressed",
            "host key Pressed",
            "after host key Pressed",
            "before inner key Pressed",
        ]
    );
    let probe = fixture.app.ui().widget_at::<Probe>(&path(INNER)).unwrap();
    assert_eq!(probe.handled_as, None);

    // Only the widget whose handler was called is touched.
    let (tree, system) = fixture.app.ui_and_system_mut();
    let (is_consumed, touched) = tree
        .keyboard_input(system, inner, key(ElementState::Released))
        .unwrap();
    assert!(is_consumed);
    assert_eq!(touched, [root]);
    assert_eq!(fixture.log.take(), ["before inner key Released"]);
}

#[test]
fn disabled_widgets_do_not_receive_events() {
    // The widget the event is dispatched to is disabled.
    let mut scene = Scene::chain();
    scene.disabled = Some("host");
    let mut fixture = Fixture::new(scene);
    assert_eq!(fixture.press(HOST), (false, vec![]));
    // Its descendants are disabled with it.
    assert_eq!(fixture.press(LEAF), (false, vec![]));

    // The dispatch stops at a disabled delegate.
    let mut scene = Scene::chain();
    scene.disabled = Some("inner");
    let mut fixture = Fixture::new(scene);
    assert_eq!(
        fixture.press(HOST),
        (
            false,
            vec![
                "host key Pressed".to_string(),
                "after host key Pressed".to_string(),
            ]
        )
    );
}
