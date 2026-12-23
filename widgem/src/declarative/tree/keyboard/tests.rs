use {
    crate::declarative::{
        app::App,
        children::Children,
        event::Event,
        input::{Action, KeyCode, KeyEvents, KeyboardInput, WidgetWithKeyEvents},
        key::{Key, KeyPath},
        render_context::RenderContext,
        render_output::RenderOutput,
        test_widgets::{log_renders, test_app},
        tree::WidgetId,
        widget::{Render, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
        widgets::Layout,
    },
    anyhow::bail,
    std::{
        mem,
        sync::{Arc, Mutex},
    },
    tracing_test::traced_test,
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
    key_events: KeyEvents,
    common: WidgetCommon,
    /// The widget that the last keyboard event was created for, according to the event.
    /// It's the state of a persistent widget.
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

impl Render for Probe {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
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

impl WidgetWithKeyEvents for Probe {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.log
            .push(format!("{} key {:?}", self.name, event.data().action()));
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

/// The root widget. It renders probes and a text, and reports the `keyboard_input`
/// events of the probes to `log`:
///
/// ```text
/// root            Scene
/// .0              Probe "host"
/// .0.inner        Probe "inner"
/// .0.inner.leaf   Probe "leaf"
/// .0.label        Layout
/// ```
#[derive(Debug, Clone, Default, Widget)]
struct Scene {
    #[hidden]
    log: Log,
    /// Names of the probes that consume the events.
    #[hidden]
    consuming: Vec<&'static str>,
    /// Name of the probe whose callback fails.
    #[hidden]
    failing: Option<&'static str>,
    /// Path, relative to the `host` probe, that it names as its delegate.
    #[hidden]
    host_delegate: Option<&'static str>,
    /// Path, relative to the `inner` probe, that it names as its delegate.
    #[hidden]
    inner_delegate: Option<&'static str>,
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

    fn report(&mut self, name: &str, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.log
            .push(format!("on {name} key {:?}", event.data().action()));
        Ok(())
    }

    fn host_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.report("host", event)
    }

    fn inner_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.report("inner", event)
    }

    fn leaf_key(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        self.report("leaf", event)
    }
}

impl Render for Scene {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let leaf = Probe::new("leaf", self).on_keyboard_input(ctx, Self::leaf_key);
        let inner = Probe::new("inner", self)
            .with_delegate(self.inner_delegate)
            .on_keyboard_input(ctx, Self::inner_key)
            .with_child("leaf", leaf.arc());
        let host = Probe::new("host", self)
            .with_delegate(self.host_delegate)
            .on_keyboard_input(ctx, Self::host_key)
            .with_child("inner", inner.arc())
            .with_child("label", Layout::new().arc());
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
        self.app.tree().find(&path(at)).unwrap()
    }

    /// Dispatches a key event to the widget at the path and processes the events.
    /// Returns whether the event was consumed and the reports of the widgets.
    fn send(&mut self, at: &str, action: Action) -> (bool, Vec<String>) {
        let is_consumed = self.app.keyboard_input(&path(at), key(action)).unwrap();
        (is_consumed, self.log.take())
    }

    /// Presses a key in the widget at the path.
    fn press(&mut self, at: &str) -> (bool, Vec<String>) {
        self.send(at, Action::Down)
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn key(action: Action) -> KeyboardInput {
    KeyboardInput::new(KeyCode::Char('a'), action)
}

#[test]
fn event_goes_to_widget_only_if_it_has_no_delegate() {
    let mut fixture = Fixture::new(Scene::default());
    assert_eq!(
        fixture.press(HOST),
        (
            false,
            vec![
                "host key Down".to_string(),
                // The handler registered by the parent is called after the dispatch.
                "on host key Down".to_string(),
            ]
        )
    );
    assert_eq!(
        fixture.press(LEAF),
        (
            false,
            vec!["leaf key Down".to_string(), "on leaf key Down".to_string()]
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
            "host key Down",
            "inner key Down",
            "leaf key Down",
            // The event of each widget that has received the input is emitted.
            "on host key Down",
            "on inner key Down",
            "on leaf key Down",
        ]
    );

    // Releases are dispatched in the same way.
    let (is_consumed, reports) = fixture.send(HOST, Action::Up);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "host key Up",
            "inner key Up",
            "leaf key Up",
            "on host key Up",
            "on inner key Up",
            "on leaf key Up",
        ]
    );
}

#[test]
fn event_of_delegate_belongs_to_delegate() {
    let mut fixture = Fixture::new(Scene::chain());
    fixture.press(HOST);
    for at in [HOST, INNER, LEAF] {
        let probe = fixture.app.tree().widget_at::<Probe>(&path(at)).unwrap();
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
            "inner key Down",
            "leaf key Down",
            "on inner key Down",
            "on leaf key Down",
        ]
    );
}

#[test]
fn consumed_event_is_not_passed_to_delegate() {
    let mut fixture = Fixture::new(Scene::chain().consuming("host"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    // The event of the consumer is still emitted.
    assert_eq!(reports, ["host key Down", "on host key Down"]);

    let mut fixture = Fixture::new(Scene::chain().consuming("inner"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(
        reports,
        [
            "host key Down",
            "inner key Down",
            "on host key Down",
            "on inner key Down",
        ]
    );

    let mut fixture = Fixture::new(Scene::chain().consuming("leaf"));
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(reports.len(), 6);
}

#[test]
fn widgets_that_received_event_are_returned_and_rendered() {
    let mut fixture = Fixture::new(Scene::chain().consuming("inner"));
    let [host, inner] = [HOST, INNER].map(|at| fixture.id(at));
    let (tree, system) = fixture.app.tree_and_system_mut();
    let (is_consumed, touched) = tree
        .keyboard_input(system, host, key(Action::Down))
        .unwrap();
    assert!(is_consumed);
    assert_eq!(touched, [host, inner]);
    fixture.app.process_events().unwrap();
    fixture.log.take();

    let renders = log_renders(fixture.app.tree_mut());
    fixture.press(HOST);
    // The handlers of the scene are called first, then everything is rendered once.
    let root = fixture.id("root");
    assert_eq!(renders.take()[..3], [root, host, inner]);
}

#[traced_test]
#[test]
fn failed_callback_does_not_consume_and_event_is_still_emitted() {
    let mut scene = Scene::chain().consuming("host");
    scene.failing = Some("host");
    let mut fixture = Fixture::new(scene);
    let host = fixture.id(HOST);
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(!is_consumed);
    assert_eq!(
        reports,
        [
            "host key Down",
            "inner key Down",
            "leaf key Down",
            "on host key Down",
            "on inner key Down",
            "on leaf key Down",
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
    let [host, leaf] = [HOST, LEAF].map(|at| fixture.id(at));
    let (tree, system) = fixture.app.tree_and_system_mut();
    let (is_consumed, touched) = tree
        .keyboard_input(system, host, key(Action::Down))
        .unwrap();
    assert!(!is_consumed);
    assert_eq!(touched, [host, leaf]);
    fixture.app.process_events().unwrap();
    assert_eq!(
        fixture.log.take(),
        [
            "host key Down",
            "leaf key Down",
            "on host key Down",
            "on leaf key Down",
        ]
    );

    // A nested delegate can consume the event and can have its own delegate.
    let mut fixture = Fixture::new(Scene {
        host_delegate: Some(".inner.leaf"),
        ..Scene::default().consuming("leaf")
    });
    let (is_consumed, reports) = fixture.press(HOST);
    assert!(is_consumed);
    assert_eq!(reports.len(), 4);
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
    assert_eq!(reports, ["host key Down", "on host key Down"]);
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
    let (tree, system) = fixture.app.tree_and_system_mut();
    let error = tree
        .keyboard_input(system, label, key(Action::Down))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("widget {label} does not have keyboard events")
    );
    let missing = WidgetId::for_tests(1000);
    let error = tree
        .keyboard_input(system, missing, key(Action::Down))
        .unwrap_err();
    assert_eq!(error.to_string(), format!("no widget {missing}"));
    assert_eq!(fixture.log.take(), Vec::<String>::new());
}
