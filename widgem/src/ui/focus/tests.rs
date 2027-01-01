use {
    crate::types::{PpxSuffix, Rect},
    crate::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::Event,
        input::{
            FocusEvent, FocusReason, InputMethodEvent, KeyEvents, KeyboardInput,
            WidgetWithKeyEvents,
        },
        key::{Key, KeyPath},
        style::{Style, Theme, WidgetWithStyle},
        system::SystemContext,
        test_widgets::{KeyCode, key_input, test_app_builder},
        tree::WidgetId,
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
        widgets::{Block, Text, Window},
    },
    derive_more::Debug,
    std::{
        mem,
        sync::{Arc, Mutex},
    },
    winit::{
        event::{ElementState, Ime},
        keyboard::{ModifiersState, NamedKey},
    },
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

/// A widget that reports the keyboard and focus events dispatched to it to `log`,
/// starting with `name`. Its class is `name`.
#[derive(Debug, Clone)]
struct Probe {
    name: &'static str,
    log: Log,
    /// Whether `keyboard_input` and `input_method_event` consume the event.
    consume: bool,
    /// Path of the key event delegate relative to this widget.
    delegate: Option<&'static str>,
    children: Children,
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Probe {
    fn new(name: &'static str, scene: &Scene) -> Self {
        let mut probe = Self {
            name,
            log: scene.log.clone(),
            consume: scene.consuming.contains(&name),
            delegate: None,
            children: Children::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
        }
        .with_class(name)
        .with_enabled(!scene.disabled.contains(&name))
        .with_current(scene.current.contains(&name));
        if scene.hidden.contains(&name) {
            probe = probe.with_class("hidden");
        }
        if scene.unfocusable.contains(&name) {
            probe = probe.with_focusable(false);
        }
        probe.common.set_sorting_key(scene.sorting_key(name));
        probe
    }

    fn with_delegate(mut self, delegate: Option<&'static str>) -> Self {
        self.delegate = delegate;
        self
    }

    fn with_child(mut self, widget: WidgetArc) -> Self {
        self.children.add(widget).unwrap();
        self
    }

    fn report(&self, event: String) {
        self.log.push(format!("{} {event}", self.name));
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
            delegate,
            children,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.name = name;
        self.log = log.clone();
        self.consume = *consume;
        self.delegate = *delegate;
        let mut flags = UpdateFlags::default();
        flags |= self.children.update(children);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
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

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<Style> for Probe {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Probe {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Probe {}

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
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.report(format!("key {:?}", event.data().state));
        Ok(self.consume)
    }

    fn input_method_event(&mut self, event: Event<'_, InputMethodEvent>) -> anyhow::Result<bool> {
        self.report(format!("ime {:?}", event.data().ime()));
        Ok(self.consume)
    }

    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        self.report(format!("focus {:?}", event.data()));
        Ok(())
    }

    fn key_event_delegate(&self) -> Option<KeyPath> {
        self.delegate.map(path)
    }
}

const CSS: &str = "
    .hidden { display: none }
    Probe:focus { width: 7px }
    Probe:focus > .inner { height: 3px }
";

/// The root widget. Builds a window with probes:
///
/// ```text
/// .0              Window
/// .0.a            Probe
/// .0.box          Block
/// .0.box.b        Probe; its delegate is `inner`
/// .0.box.b.inner  Probe, not focusable
/// .0.box.c        Probe
/// .0.label        Text
/// .0.popup        Window
/// .0.popup.p      Probe
/// .0.popup.q      Probe
/// .0.z            Probe
/// ```
///
/// The lists contain names of probes, and `box` for the layout.
#[derive(Debug, Clone)]
struct Scene {
    log: Log,
    /// Probes that consume the events.
    consuming: Vec<&'static str>,
    /// Widgets that are explicitly disabled.
    disabled: Vec<&'static str>,
    /// Widgets that have the `hidden` class.
    hidden: Vec<&'static str>,
    /// Probes that use `with_focusable(false)`, in addition to `inner`.
    unfocusable: Vec<&'static str>,
    /// Widgets that are not built.
    removed: Vec<&'static str>,
    /// Probes that are current (see `Widget::with_current`).
    current: Vec<&'static str>,
    /// Sorting keys of the widgets that have them (see `Widget::with_sorting_key`).
    sorting_keys: Vec<(&'static str, i32)>,
    /// Whether `z` is added to the window before the other widgets.
    z_is_first: bool,
    /// Path of the delegate of `b`, relative to it.
    b_delegate: Option<&'static str>,
    /// Whether before and after handlers are registered for the focus events of `a`
    /// and whether the before handler consumes the events. The handlers report
    /// the events to `log`, starting with `before a` and `after a`.
    watching_a: Option<bool>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            log: Log::default(),
            consuming: Vec::new(),
            disabled: Vec::new(),
            hidden: Vec::new(),
            unfocusable: vec!["inner"],
            removed: Vec::new(),
            current: Vec::new(),
            sorting_keys: Vec::new(),
            z_is_first: false,
            b_delegate: Some(".inner"),
            watching_a: None,
            common: WidgetCommon::default(),
        }
    }
}

impl Scene {
    fn consuming(mut self, name: &'static str) -> Self {
        self.consuming.push(name);
        self
    }

    fn without(mut self, names: &[&'static str]) -> Self {
        self.removed.extend(names);
        self
    }

    fn before_a_focus(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<bool> {
        self.log.push(format!("before a focus {:?}", event.data()));
        Ok(self.watching_a == Some(true))
    }

    fn after_a_focus(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        self.log.push(format!("after a focus {:?}", event.data()));
        Ok(())
    }

    fn sorting_key(&self, name: &str) -> Option<Key> {
        let mut keys = self.sorting_keys.iter();
        let (_, key) = keys.find(|(widget, _)| *widget == name)?;
        Some(Key::from(*key))
    }

    /// Sets the sorting key of a widget, replacing the one that it had.
    fn set_sorting_key(&mut self, name: &'static str, key: i32) {
        self.sorting_keys.retain(|(widget, _)| *widget != name);
        self.sorting_keys.push((name, key));
    }

    /// Returns the probe unless it's removed.
    fn probe(&self, name: &'static str) -> Option<Probe> {
        (!self.removed.contains(&name)).then(|| Probe::new(name, self))
    }
}

impl Build for Scene {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut window = Window::new("main");
        let z = self.probe("z").map(|z| z.with_key("z").arc());
        if let Some(z) = z.clone()
            && self.z_is_first
        {
            window = window.with_child(z)?;
        }
        if let Some(mut a) = self.probe("a") {
            if self.watching_a.is_some() {
                a = a
                    .before_focus_event(ctx, Self::before_a_focus)
                    .after_focus_event(ctx, Self::after_a_focus);
            }
            window = window.with_child(a.with_key("a").arc())?;
        }
        if !self.removed.contains(&"box") {
            let mut layout = Block::new().with_enabled(!self.disabled.contains(&"box"));
            layout.common_mut().set_sorting_key(self.sorting_key("box"));
            if self.hidden.contains(&"box") {
                layout = layout.with_class("hidden");
            }
            if let Some(b) = self.probe("b") {
                let inner = Probe::new("inner", self);
                let b = b
                    .with_delegate(self.b_delegate)
                    .with_child(inner.with_key("inner").arc());
                layout = layout.with_child(b.with_key("b").arc())?;
            }
            if let Some(c) = self.probe("c") {
                layout = layout.with_child(c.with_key("c").arc())?;
            }
            window = window.with_child(layout.with_key("box").arc())?;
        }
        window = window.with_child(Text::new().with_text("label").with_key("label").arc())?;
        if !self.removed.contains(&"popup") {
            let mut popup = Window::new("popup");
            popup
                .common_mut()
                .set_sorting_key(self.sorting_key("popup"));
            if let Some(p) = self.probe("p") {
                popup = popup.with_child(p.with_key("p").arc())?;
            }
            if let Some(q) = self.probe("q") {
                popup = popup.with_child(q.with_key("q").arc())?;
            }
            window = window.with_child(popup.with_key("popup").arc())?;
        }
        if let Some(z) = z
            && !self.z_is_first
        {
            window = window.with_child(z)?;
        }
        Ok(window.arc().into())
    }
}

impl Widget for Scene {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let new = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        *self = new.clone();
        Ok(UpdateFlags::data_modified)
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

const WINDOW: &str = ".#0";
const A: &str = ".#0.a";
const B: &str = ".#0.box.b";
const INNER: &str = ".#0.box.b.inner";
const C: &str = ".#0.box.c";
const LABEL: &str = ".#0.label";
const POPUP: &str = ".#0.popup";
const P: &str = ".#0.popup.p";
const Q: &str = ".#0.popup.q";
const Z: &str = ".#0.z";

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn tab() -> KeyboardInput {
    KeyboardInput::named(NamedKey::Tab, ElementState::Pressed)
}

fn shift_tab() -> KeyboardInput {
    tab().with_modifiers(ModifiersState::SHIFT)
}

fn letter() -> KeyboardInput {
    key_input(KeyCode::Char('x'), ElementState::Pressed)
}

/// An application of a `Scene` and what is used to send keyboard events to it.
struct Fixture {
    app: App,
    log: Log,
    window: WidgetId,
}

impl Fixture {
    /// Creates the application. The reports of the creation are in `log`.
    fn new(scene: Scene) -> Self {
        let log = scene.log.clone();
        let app = test_app_builder(scene)
            .with_theme(Theme::empty())
            .with_css(CSS)
            .unwrap()
            .build()
            .unwrap();
        let window = app.ui().find(&path(WINDOW)).unwrap();
        let fixture = Self { app, log, window };
        fixture.check_lists();
        fixture
    }

    /// Checks that the lists of focusable widgets, which are updated incrementally,
    /// are what a traversal of the whole tree finds.
    fn check_lists(&self) {
        let tree = self.app.ui();
        for window in tree.windows() {
            let mut expected = Vec::new();
            // Widgets in the reverse order of their keys.
            let children = |id: WidgetId| tree.node(id).unwrap().children().values().rev();
            let mut stack: Vec<WidgetId> = children(window).copied().collect();
            while let Some(id) = stack.pop() {
                let widget = tree.widget(id).unwrap();
                if widget.is::<Window>() {
                    continue;
                }
                let is_focusable = widget
                    .as_widget_with_key_events()
                    .is_some_and(|widget| widget.is_focusable());
                let is_hidden = tree.inherited_style(id).unwrap().is_hidden;
                if is_focusable && tree.is_enabled(id).unwrap() && !is_hidden {
                    expected.push(id);
                }
                stack.extend(children(id));
            }
            let listed: Vec<WidgetId> = tree.focusable_widgets(window).collect();
            assert_eq!(listed, expected, "window {window}");
        }
    }

    /// Creates the application and discards the reports of the creation.
    fn started(scene: Scene) -> Self {
        let fixture = Self::new(scene);
        fixture.log.take();
        fixture
    }

    fn id(&self, at: &str) -> WidgetId {
        self.app.ui().find(&path(at)).unwrap()
    }

    /// Returns the path of the widget.
    fn path_of(&self, id: WidgetId) -> String {
        self.app.ui().path_of(id).unwrap().to_string()
    }

    /// Path of the focused widget of the window at the path.
    fn focused_in(&self, window: &str) -> Option<String> {
        let focused = self.app.ui().focused_widget(self.id(window))?;
        Some(self.path_of(focused))
    }

    /// Path of the focused widget of the main window.
    fn focused(&self) -> Option<String> {
        self.focused_in(WINDOW)
    }

    /// Paths of the focusable widgets of the window at the path.
    fn focusable_in(&self, window: &str) -> Vec<String> {
        let ids = self.app.ui().focusable_widgets(self.id(window));
        ids.map(|id| self.path_of(id)).collect()
    }

    /// Paths of the focusable widgets of the main window.
    fn focusable(&self) -> Vec<String> {
        self.focusable_in(WINDOW)
    }

    /// Paths of the widgets that have the `:focus` pseudo-class.
    fn with_focus_pseudoclass(&self) -> Vec<String> {
        let paths = [A, B, INNER, C, LABEL, POPUP, P, Q, Z, WINDOW];
        let existing = paths.into_iter().filter_map(|at| {
            let id = self.app.ui().find(&path(at))?;
            Some((at, id))
        });
        existing
            .filter(|(_, id)| self.app.ui().is_focused(*id).unwrap())
            .map(|(at, _)| at.to_string())
            .collect()
    }

    /// Sends a keyboard event to the main window and returns what is reported.
    fn send(&mut self, input: KeyboardInput) -> Vec<String> {
        self.app.window_keyboard_input(self.window, input).unwrap();
        self.log.take()
    }

    /// Changes the scene, builds it and returns what is reported.
    fn change(&mut self, change: impl FnOnce(&mut Scene)) -> Vec<String> {
        let root = self.app.ui().root();
        let widget = self.app.ui_mut().widget_mut(root).unwrap();
        change(widget.downcast_mut().unwrap());
        let (tree, system) = self.app.ui_and_system_mut();
        tree.expand(system, root).unwrap();
        self.app.process_events().unwrap();
        self.check_lists();
        self.log.take()
    }

    fn width(&self, at: &str) -> Option<i32> {
        let style = self.app.ui().item_style(self.id(at)).unwrap();
        style.width.map(|width| width.to_i32())
    }

    fn height(&self, at: &str) -> Option<i32> {
        let style = self.app.ui().item_style(self.id(at)).unwrap();
        style.height.map(|height| height.to_i32())
    }
}

// The list of focusable widgets.

#[test]
fn focusable_widgets_are_listed_in_tree_order() {
    let fixture = Fixture::new(Scene::default());
    // `inner` is not focusable, the label and the containers don't support focus,
    // and the widgets of the nested window belong to it.
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    assert_eq!(fixture.focusable_in(POPUP), [P, Q]);
    // A widget that is not a window has no list.
    assert_eq!(fixture.focusable_in(A), Vec::<String>::new());
}

#[test]
fn unfocusable_disabled_and_hidden_widgets_are_not_listed() {
    let scene = |change: fn(&mut Scene)| {
        let mut scene = Scene::default();
        change(&mut scene);
        Fixture::new(scene).focusable()
    };
    assert_eq!(scene(|scene| scene.unfocusable.push("b")), [A, C, Z]);
    assert_eq!(scene(|scene| scene.disabled.push("b")), [A, C, Z]);
    assert_eq!(scene(|scene| scene.hidden.push("c")), [A, B, Z]);
    // A widget in a disabled or hidden container is disabled or hidden too.
    assert_eq!(scene(|scene| scene.disabled.push("box")), [A, Z]);
    assert_eq!(scene(|scene| scene.hidden.push("box")), [A, Z]);
    // A focusable override makes a widget focusable.
    assert_eq!(
        scene(|scene| scene.unfocusable.clear()),
        [A, B, INNER, C, Z]
    );
}

#[test]
fn list_follows_changes_of_widgets() {
    let mut fixture = Fixture::started(Scene::default());
    fixture.change(|scene| scene.unfocusable.push("c"));
    assert_eq!(fixture.focusable(), [A, B, Z]);
    fixture.change(|scene| scene.unfocusable.retain(|name| *name != "c"));
    assert_eq!(fixture.focusable(), [A, B, C, Z]);

    fixture.change(|scene| scene.disabled.push("box"));
    assert_eq!(fixture.focusable(), [A, Z]);
    fixture.change(|scene| scene.disabled.clear());
    assert_eq!(fixture.focusable(), [A, B, C, Z]);

    fixture.change(|scene| scene.hidden.push("box"));
    assert_eq!(fixture.focusable(), [A, Z]);
    fixture.change(|scene| scene.hidden.clear());
    assert_eq!(fixture.focusable(), [A, B, C, Z]);

    fixture.change(|scene| scene.removed.push("b"));
    assert_eq!(fixture.focusable(), [A, C, Z]);
    fixture.change(|scene| scene.removed.push("box"));
    assert_eq!(fixture.focusable(), [A, Z]);
    // New widgets are inserted at their place in the tree.
    fixture.change(|scene| scene.removed.clear());
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
}

#[test]
fn focusable_widgets_are_listed_in_the_order_of_sorting_keys() {
    let mut scene = Scene::default();
    scene.set_sorting_key("a", 5);
    scene.set_sorting_key("c", 1);
    scene.set_sorting_key("b", 2);
    scene.set_sorting_key("p", 1);
    let fixture = Fixture::new(scene);
    // The widgets without a sorting key go first.
    assert_eq!(fixture.focusable(), [C, B, Z, A]);
    assert_eq!(fixture.focusable_in(POPUP), [Q, P]);
    // The first widget of the list is focused.
    assert_eq!(fixture.focused().as_deref(), Some(C));
    assert_eq!(fixture.focused_in(POPUP).as_deref(), Some(Q));
}

#[test]
fn list_follows_the_order_in_which_widgets_are_added() {
    let mut fixture = Fixture::started(Scene::default());
    let (a, z) = (fixture.id(A), fixture.id(Z));
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
    // The keys of the widgets do not matter. A widget that is added at another place
    // is the same widget, and the focus stays where it is.
    assert_eq!(fixture.change(|scene| scene.z_is_first = true), [""; 0]);
    assert_eq!(fixture.focusable(), [Z, A, B, C]);
    assert_eq!((fixture.id(A), fixture.id(Z)), (a, z));
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // Widgets that are removed and added keep the order of the others.
    fixture.change(|scene| scene.removed.push("a"));
    assert_eq!(fixture.focusable(), [Z, B, C]);
    fixture.change(|scene| scene.removed.clear());
    assert_eq!(fixture.focusable(), [Z, A, B, C]);

    // The sorting key goes first.
    fixture.change(|scene| scene.set_sorting_key("a", 1));
    assert_eq!(fixture.focusable(), [Z, B, C, A]);
    fixture.change(|scene| scene.z_is_first = false);
    assert_eq!(fixture.focusable(), [B, C, Z, A]);
    assert_eq!(fixture.id(Z), z);
}

#[test]
fn list_follows_changes_of_sorting_keys() {
    let mut fixture = Fixture::started(Scene::default());
    let a = fixture.id(A);
    let c = fixture.id(C);
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    // A moved widget is the same widget, and it keeps the focus.
    assert_eq!(
        fixture.change(|scene| scene.set_sorting_key("a", 5)),
        [""; 0]
    );
    assert_eq!(fixture.focusable(), [B, C, Z, A]);
    assert_eq!(fixture.id(A), a);
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // The widgets inside a moved widget are moved with it.
    fixture.change(|scene| scene.set_sorting_key("box", 9));
    assert_eq!(fixture.focusable(), [Z, A, B, C]);
    assert_eq!(fixture.id(C), c);
    fixture.change(|scene| scene.set_sorting_key("b", 1));
    assert_eq!(fixture.focusable(), [Z, A, C, B]);

    // A widget added after that is inserted at its place.
    fixture.change(|scene| scene.removed.push("b"));
    assert_eq!(fixture.focusable(), [Z, A, C]);
    fixture.change(|scene| scene.removed.clear());
    assert_eq!(fixture.focusable(), [Z, A, C, B]);
    fixture.change(|scene| scene.unfocusable.clear());
    assert_eq!(fixture.focusable(), [Z, A, C, B, INNER]);
    fixture.change(|scene| scene.unfocusable.push("inner"));

    // Moving a window doesn't change the order of its own widgets.
    fixture.change(|scene| scene.set_sorting_key("popup", 7));
    assert_eq!(fixture.focusable(), [Z, A, C, B]);
    assert_eq!(fixture.focusable_in(POPUP), [P, Q]);
    fixture.change(|scene| scene.removed.push("p"));
    fixture.change(|scene| scene.removed.clear());
    assert_eq!(fixture.focusable_in(POPUP), [P, Q]);
    fixture.change(|scene| scene.set_sorting_key("p", 1));
    assert_eq!(fixture.focusable_in(POPUP), [Q, P]);
    assert_eq!(fixture.focusable(), [Z, A, C, B]);

    // Without the sorting keys, the widgets are in the order in which they are added.
    fixture.change(|scene| scene.sorting_keys.clear());
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    assert_eq!(fixture.focusable_in(POPUP), [P, Q]);
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // A moved widget can be removed.
    fixture.change(|scene| scene.set_sorting_key("box", 9));
    fixture.change(|scene| scene.removed.push("box"));
    assert_eq!(fixture.focusable(), [A, Z]);
}

#[test]
fn list_of_removed_window_is_forgotten() {
    let mut fixture = Fixture::started(Scene::default());
    let popup = fixture.id(POPUP);
    assert_eq!(fixture.app.ui().focusable_widgets(popup).count(), 2);
    assert!(fixture.app.ui().focused_widget(popup).is_some());
    assert_eq!(fixture.change(|scene| scene.removed.push("popup")), [""; 0]);
    assert_eq!(fixture.app.ui().focusable_widgets(popup).count(), 0);
    assert_eq!(fixture.app.ui().focused_widget(popup), None);
    // The main window is not affected.
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

// Automatic focus.

#[test]
fn first_focusable_widget_is_focused_at_start() {
    let fixture = Fixture::new(Scene::default());
    assert_eq!(fixture.focused().as_deref(), Some(A));
    assert_eq!(fixture.focused_in(POPUP).as_deref(), Some(P));
    let mut reports = fixture.log.take();
    reports.sort();
    assert_eq!(reports, ["a focus In(Auto)", "p focus In(Auto)"]);
    assert_eq!(fixture.with_focus_pseudoclass(), [A, P]);
}

#[test]
fn delegate_of_focused_widget_is_focused_with_it() {
    let fixture = Fixture::new(Scene::default().without(&["a", "popup"]));
    assert_eq!(fixture.focused().as_deref(), Some(B));
    assert_eq!(
        fixture.log.take(),
        ["b focus In(Auto)", "inner focus In(Auto)"]
    );
    assert_eq!(fixture.with_focus_pseudoclass(), [B, INNER]);
}

#[test]
fn window_without_focusable_widgets_has_no_focus() {
    let names = ["a", "box", "z", "popup"];
    let mut fixture = Fixture::new(Scene::default().without(&names));
    assert_eq!(fixture.focused(), None);
    assert_eq!(fixture.focusable(), Vec::<String>::new());
    assert_eq!(fixture.log.take(), [""; 0]);
    // Keys are not dispatched to anybody.
    assert_eq!(fixture.send(letter()), [""; 0]);
    assert_eq!(fixture.send(tab()), [""; 0]);

    // The first widget that appears is focused.
    let reports = fixture.change(|scene| scene.removed.retain(|name| *name != "z"));
    assert_eq!(reports, ["z focus In(Auto)"]);
    assert_eq!(fixture.focused().as_deref(), Some(Z));
}

#[test]
fn new_widget_does_not_take_focus() {
    let mut fixture = Fixture::started(Scene::default().without(&["a"]));
    assert_eq!(fixture.focused().as_deref(), Some(B));
    // It goes before the focused widget in the list.
    let reports = fixture.change(|scene| scene.removed.clear());
    assert_eq!(reports, [""; 0]);
    assert_eq!(fixture.focusable(), [A, B, C, Z]);
    assert_eq!(fixture.focused().as_deref(), Some(B));
}

#[test]
fn focus_moves_to_first_widget_when_focused_widget_cannot_have_it() {
    type Change = fn(&mut Scene);
    let cases: [(Change, &[&str]); 5] = [
        // A removed widget is not notified.
        (|scene| scene.removed.push("c"), &[]),
        (|scene| scene.disabled.push("c"), &["c focus Out"]),
        (|scene| scene.disabled.push("box"), &["c focus Out"]),
        (|scene| scene.hidden.push("box"), &["c focus Out"]),
        (|scene| scene.unfocusable.push("c"), &["c focus Out"]),
    ];
    for (change, expected) in cases {
        let mut fixture = Fixture::started(Scene::default());
        let c = fixture.id(C);
        fixture.app.set_focus(c, FocusReason::Mouse).unwrap();
        assert_eq!(fixture.log.take(), ["a focus Out", "c focus In(Mouse)"]);

        let reports = fixture.change(change);
        let mut expected = expected.to_vec();
        expected.push("a focus In(Auto)");
        assert_eq!(reports, expected);
        assert_eq!(fixture.focused().as_deref(), Some(A));
        assert_eq!(fixture.with_focus_pseudoclass(), [A, P]);
    }
}

#[test]
fn changed_delegate_is_notified() {
    let mut fixture = Fixture::started(Scene::default().without(&["a"]));
    assert_eq!(fixture.with_focus_pseudoclass(), [B, INNER, P]);
    let reports = fixture.change(|scene| scene.b_delegate = None);
    assert_eq!(reports, ["inner focus Out"]);
    assert_eq!(fixture.with_focus_pseudoclass(), [B, P]);
    assert_eq!(fixture.focused().as_deref(), Some(B));

    let reports = fixture.change(|scene| scene.b_delegate = Some(".inner"));
    assert_eq!(reports, ["inner focus In(Auto)"]);
    assert_eq!(fixture.with_focus_pseudoclass(), [B, INNER, P]);
}

// Dispatch.

#[test]
fn keyboard_input_goes_to_focused_widget_and_its_delegates() {
    let mut fixture = Fixture::started(Scene::default());
    assert_eq!(fixture.send(letter()), ["a key Pressed"]);
    let release = key_input(KeyCode::Char('x'), ElementState::Released);
    assert_eq!(fixture.send(release), ["a key Released"]);

    let b = fixture.id(B);
    fixture.app.set_focus(b, FocusReason::Mouse).unwrap();
    fixture.log.take();
    assert_eq!(
        fixture.send(letter()),
        ["b key Pressed", "inner key Pressed"]
    );

    // The delegate doesn't get what the focused widget consumes.
    fixture.change(|scene| scene.consuming.push("b"));
    assert_eq!(fixture.send(letter()), ["b key Pressed"]);
}

#[test]
fn input_method_event_goes_to_focused_widget_and_its_delegates() {
    let mut fixture = Fixture::started(Scene::default().without(&["a"]).consuming("inner"));
    let event = InputMethodEvent::new(Ime::Commit("text".into()));
    fixture
        .app
        .window_input_method_event(fixture.window, event.clone())
        .unwrap();
    assert_eq!(
        fixture.log.take(),
        [r#"b ime Commit("text")"#, r#"inner ime Commit("text")"#]
    );

    // Nothing happens in a window without a focused widget.
    let mut fixture = Fixture::started(Scene::default().without(&["a", "box", "z"]));
    fixture
        .app
        .window_input_method_event(fixture.window, event)
        .unwrap();
    assert_eq!(fixture.log.take(), [""; 0]);
}

#[test]
fn each_window_has_its_own_focus() {
    let mut fixture = Fixture::started(Scene::default());
    let popup = fixture.id(POPUP);
    fixture.app.window_keyboard_input(popup, letter()).unwrap();
    assert_eq!(fixture.log.take(), ["p key Pressed"]);
    fixture.app.window_keyboard_input(popup, tab()).unwrap();
    assert_eq!(
        fixture.log.take(),
        ["p key Pressed", "p focus Out", "q focus In(Keyboard)"]
    );
    assert_eq!(fixture.focused_in(POPUP).as_deref(), Some(Q));
    assert_eq!(fixture.focused().as_deref(), Some(A));
    assert_eq!(fixture.with_focus_pseudoclass(), [A, Q]);
}

// Tab.

#[test]
fn tab_moves_focus_to_next_widget_and_wraps() {
    let mut fixture = Fixture::started(Scene::default());
    assert_eq!(
        fixture.send(tab()),
        [
            // The focused widget gets the key first.
            "a key Pressed",
            "a focus Out",
            "b focus In(Keyboard)",
            "inner focus In(Keyboard)",
        ]
    );
    assert_eq!(fixture.focused().as_deref(), Some(B));
    assert_eq!(
        fixture.send(tab()),
        [
            "b key Pressed",
            "inner key Pressed",
            "b focus Out",
            "inner focus Out",
            "c focus In(Keyboard)",
        ]
    );
    assert_eq!(
        fixture.send(tab()),
        ["c key Pressed", "c focus Out", "z focus In(Keyboard)"]
    );
    // The first widget follows the last one.
    assert_eq!(
        fixture.send(tab()),
        ["z key Pressed", "z focus Out", "a focus In(Keyboard)"]
    );
    assert_eq!(fixture.focused().as_deref(), Some(A));
    assert_eq!(fixture.with_focus_pseudoclass(), [A, P]);
}

#[test]
fn tab_follows_sorting_keys() {
    let mut scene = Scene::default();
    scene.set_sorting_key("box", 1);
    let mut fixture = Fixture::started(scene);
    assert_eq!(fixture.focusable(), [A, Z, B, C]);
    fixture.send(tab());
    assert_eq!(fixture.focused().as_deref(), Some(Z));
    fixture.send(tab());
    assert_eq!(fixture.focused().as_deref(), Some(B));

    // The focus continues from the new position of the focused widget.
    fixture.change(|scene| scene.set_sorting_key("b", 3));
    assert_eq!(fixture.focusable(), [A, Z, C, B]);
    assert_eq!(fixture.focused().as_deref(), Some(B));
    fixture.send(tab());
    assert_eq!(fixture.focused().as_deref(), Some(A));
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(B));
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(C));
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(Z));
}

#[test]
fn shift_tab_moves_focus_to_previous_widget_and_wraps() {
    let mut fixture = Fixture::started(Scene::default());
    // The last widget precedes the first one.
    assert_eq!(
        fixture.send(shift_tab()),
        ["a key Pressed", "a focus Out", "z focus In(Keyboard)"]
    );
    assert_eq!(
        fixture.send(shift_tab()),
        ["z key Pressed", "z focus Out", "c focus In(Keyboard)"]
    );
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(B));
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

#[test]
fn consumed_tab_does_not_move_focus() {
    let mut fixture = Fixture::started(Scene::default().consuming("a"));
    assert_eq!(fixture.send(tab()), ["a key Pressed"]);
    assert_eq!(fixture.send(shift_tab()), ["a key Pressed"]);
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // The same if a delegate consumes it.
    let mut fixture = Fixture::started(Scene::default().without(&["a"]).consuming("inner"));
    assert_eq!(fixture.send(tab()), ["b key Pressed", "inner key Pressed"]);
    assert_eq!(fixture.focused().as_deref(), Some(B));
}

#[test]
fn only_press_of_plain_tab_or_shift_tab_moves_focus() {
    let mut fixture = Fixture::started(Scene::default());
    let release = KeyboardInput::named(NamedKey::Tab, ElementState::Released);
    assert_eq!(fixture.send(release), ["a key Released"]);
    for modifiers in [
        ModifiersState::CONTROL,
        ModifiersState::ALT,
        ModifiersState::SUPER,
        ModifiersState::CONTROL | ModifiersState::SHIFT,
    ] {
        assert_eq!(
            fixture.send(tab().with_modifiers(modifiers)),
            ["a key Pressed"],
            "{modifiers:?}"
        );
    }
    assert_eq!(fixture.send(letter()), ["a key Pressed"]);
    let enter = key_input(KeyCode::Enter, ElementState::Pressed);
    assert_eq!(fixture.send(enter), ["a key Pressed"]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

#[test]
fn tab_with_single_focusable_widget_keeps_focus() {
    let mut fixture = Fixture::started(Scene::default().without(&["box", "z"]));
    assert_eq!(fixture.send(tab()), ["a key Pressed"]);
    assert_eq!(fixture.send(shift_tab()), ["a key Pressed"]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

#[test]
fn tab_skips_widgets_that_cannot_be_focused() {
    let mut scene = Scene::default();
    scene.disabled.push("b");
    scene.hidden.push("c");
    let mut fixture = Fixture::started(scene);
    fixture.send(tab());
    assert_eq!(fixture.focused().as_deref(), Some(Z));
    fixture.send(shift_tab());
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

// Explicit focus.

#[test]
fn set_focus_moves_focus_with_reason() {
    let mut fixture = Fixture::started(Scene::default());
    let [a, z] = [A, Z].map(|at| fixture.id(at));
    fixture.app.set_focus(z, FocusReason::Mouse).unwrap();
    assert_eq!(fixture.log.take(), ["a focus Out", "z focus In(Mouse)"]);
    assert_eq!(fixture.focused().as_deref(), Some(Z));

    // Focusing the focused widget does nothing.
    fixture.app.set_focus(z, FocusReason::Keyboard).unwrap();
    assert_eq!(fixture.log.take(), [""; 0]);

    fixture.app.set_focus(a, FocusReason::Keyboard).unwrap();
    assert_eq!(fixture.log.take(), ["z focus Out", "a focus In(Keyboard)"]);
}

#[test]
fn set_focus_rejects_widgets_that_cannot_be_focused() {
    let mut scene = Scene::default();
    scene.disabled.push("c");
    let mut fixture = Fixture::started(scene);
    for at in [INNER, C, LABEL, WINDOW, "root"] {
        let id = fixture.id(at);
        let error = fixture.app.set_focus(id, FocusReason::Mouse).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("widget {id} cannot receive the focus"),
            "{at}"
        );
    }
    let missing = WidgetId::for_tests(1000);
    assert!(fixture.app.set_focus(missing, FocusReason::Mouse).is_err());
    assert_eq!(fixture.log.take(), [""; 0]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

// The pseudo-class.

/// Makes the widget ask for the focus like it does in an event handler,
/// then processes the events.
fn request_focus(fixture: &mut Fixture, id: WidgetId) {
    SystemContext::new(fixture.app.system_mut(), id).request_focus();
    fixture.app.process_events().unwrap();
}

#[test]
fn widget_that_asks_for_focus_receives_it() {
    let mut fixture = Fixture::started(Scene::default());
    let [a, z] = [A, Z].map(|at| fixture.id(at));
    request_focus(&mut fixture, z);
    assert_eq!(fixture.log.take(), ["a focus Out", "z focus In(Request)"]);
    assert_eq!(fixture.focused().as_deref(), Some(Z));

    // The last request wins.
    SystemContext::new(fixture.app.system_mut(), a).request_focus();
    request_focus(&mut fixture, z);
    assert_eq!(fixture.focused().as_deref(), Some(Z));
}

#[test]
fn request_of_widget_that_cannot_be_focused_is_ignored() {
    let mut scene = Scene::default();
    scene.disabled.push("c");
    let mut fixture = Fixture::started(scene);
    for at in [INNER, C, LABEL, WINDOW, "root"] {
        let id = fixture.id(at);
        request_focus(&mut fixture, id);
    }
    request_focus(&mut fixture, WidgetId::for_tests(1000));
    assert_eq!(fixture.log.take(), [""; 0]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

#[test]
fn focus_pseudoclass_is_applied_to_focused_widget_and_its_delegates() {
    let mut fixture = Fixture::started(Scene::default());
    assert_eq!(fixture.width(A), Some(7));
    assert_eq!(fixture.width(B), None);
    assert_eq!(fixture.height(INNER), None);

    fixture.send(tab());
    assert_eq!(fixture.width(A), None);
    assert_eq!(fixture.width(B), Some(7));
    // The delegate has the pseudo-class too, and it matches rules
    // that depend on the pseudo-class of its ancestor.
    assert_eq!(fixture.width(INNER), Some(7));
    assert_eq!(fixture.height(INNER), Some(3));

    fixture.send(tab());
    assert_eq!(fixture.width(B), None);
    assert_eq!(fixture.width(INNER), None);
    assert_eq!(fixture.height(INNER), None);
    assert_eq!(fixture.width(C), Some(7));
}

// Focus of the window.

#[test]
fn window_focus_change_is_reported_to_focused_widget_which_keeps_focus() {
    let mut fixture = Fixture::started(Scene::default().without(&["a"]));
    let window = fixture.window;
    assert!(!fixture.app.ui().is_window_focused(window));

    fixture.app.window_focus_changed(window, true).unwrap();
    assert_eq!(
        fixture.log.take(),
        [
            "b focus WindowFocusChanged(true)",
            "inner focus WindowFocusChanged(true)",
        ]
    );
    assert!(fixture.app.ui().is_window_focused(window));
    // The same state is not reported again.
    fixture.app.window_focus_changed(window, true).unwrap();
    assert_eq!(fixture.log.take(), [""; 0]);

    fixture.app.window_focus_changed(window, false).unwrap();
    assert_eq!(
        fixture.log.take(),
        [
            "b focus WindowFocusChanged(false)",
            "inner focus WindowFocusChanged(false)",
        ]
    );
    assert!(!fixture.app.ui().is_window_focused(window));
    assert_eq!(fixture.focused().as_deref(), Some(B));
    assert_eq!(fixture.with_focus_pseudoclass(), [B, INNER, P]);
    // The other window is not affected.
    assert!(!fixture.app.ui().is_window_focused(fixture.id(POPUP)));
}

#[test]
fn enabled_input_method_gets_cursor_area_again() {
    let mut fixture = Fixture::started(Scene::default());
    let window = fixture.window;
    let area = Rect::from_xywh(1.ppx(), 2.ppx(), 3.ppx(), 4.ppx());
    fn native_ime(fixture: &mut Fixture) -> &mut super::NativeIme {
        let window = fixture.window;
        let focus = &mut fixture.app.ui_mut().focus;
        &mut focus.windows.get_mut(&window).unwrap().native_ime
    }
    native_ime(&mut fixture).cursor_area = Some(area);
    // Other events keep what the OS window was told.
    let commit = InputMethodEvent::new(Ime::Commit("text".into()));
    fixture
        .app
        .window_input_method_event(window, commit)
        .unwrap();
    assert_eq!(native_ime(&mut fixture).cursor_area, Some(area));

    let enabled = InputMethodEvent::new(Ime::Enabled);
    fixture
        .app
        .window_input_method_event(window, enabled)
        .unwrap();
    assert_eq!(native_ime(&mut fixture).cursor_area, None);
}

// Modifiers.

#[test]
fn modifiers_are_stored_per_window() {
    let mut fixture = Fixture::started(Scene::default());
    let (window, popup) = (fixture.window, fixture.id(POPUP));
    assert_eq!(fixture.app.ui().modifiers(window), ModifiersState::empty());
    let modifiers = ModifiersState::SHIFT | ModifiersState::ALT;
    fixture.app.modifiers_changed(window, modifiers).unwrap();
    assert_eq!(fixture.app.ui().modifiers(window), modifiers);
    assert_eq!(fixture.app.ui().modifiers(popup), ModifiersState::empty());
    fixture
        .app
        .modifiers_changed(window, ModifiersState::empty())
        .unwrap();
    assert_eq!(fixture.app.ui().modifiers(window), ModifiersState::empty());
    // The focus is not affected.
    assert_eq!(fixture.focused().as_deref(), Some(A));
    assert_eq!(fixture.log.take(), [""; 0]);
}

// Errors.

#[test]
fn window_methods_reject_other_widgets() {
    let mut fixture = Fixture::started(Scene::default());
    let a = fixture.id(A);
    let expected = format!("widget {a} is not a Window");
    let error = fixture.app.window_keyboard_input(a, letter()).unwrap_err();
    assert_eq!(error.to_string(), expected);
    let event = InputMethodEvent::new(Ime::Enabled);
    let error = fixture.app.window_input_method_event(a, event).unwrap_err();
    assert_eq!(error.to_string(), expected);
    let error = fixture
        .app
        .modifiers_changed(a, ModifiersState::SHIFT)
        .unwrap_err();
    assert_eq!(error.to_string(), expected);
    assert_eq!(fixture.log.take(), [""; 0]);
}

#[test]
fn before_and_after_handlers_receive_focus_events() {
    let scene = Scene {
        watching_a: Some(false),
        ..Scene::default().without(&["popup"])
    };
    let mut fixture = Fixture::new(scene);
    assert_eq!(
        fixture.log.take(),
        [
            "before a focus In(Auto)",
            "a focus In(Auto)",
            "after a focus In(Auto)"
        ]
    );
    let z = fixture.id(".#0.z");
    fixture.app.set_focus(z, FocusReason::Mouse).unwrap();
    assert_eq!(
        fixture.log.take(),
        [
            "before a focus Out",
            "a focus Out",
            "after a focus Out",
            "z focus In(Mouse)"
        ]
    );
}

#[test]
fn focus_event_consumed_by_before_handler_is_not_delivered_to_the_widget() {
    let scene = Scene {
        watching_a: Some(true),
        ..Scene::default().without(&["popup"])
    };
    let mut fixture = Fixture::new(scene);
    assert_eq!(fixture.log.take(), ["before a focus In(Auto)"]);
    // The focus changes anyway.
    assert_eq!(fixture.focused().as_deref(), Some(".#0.a"));
    assert_eq!(fixture.with_focus_pseudoclass(), [".#0.a"]);
    let z = fixture.id(".#0.z");
    fixture.app.set_focus(z, FocusReason::Mouse).unwrap();
    assert_eq!(
        fixture.log.take(),
        ["before a focus Out", "z focus In(Mouse)"]
    );
    assert_eq!(fixture.focused().as_deref(), Some(".#0.z"));
}

// Current widget.

/// A scene where `inner` can receive the focus itself instead of being the delegate of `b`.
fn scene_with_focusable_inner() -> Scene {
    Scene {
        unfocusable: Vec::new(),
        b_delegate: None,
        ..Scene::default()
    }
}

#[test]
fn widget_that_becomes_current_receives_focus() {
    let mut fixture = Fixture::started(Scene::default());
    assert_eq!(fixture.focused().as_deref(), Some(A));

    let reports = fixture.change(|scene| scene.current = vec!["c"]);
    assert_eq!(
        reports,
        ["a focus Out", "c focus In(Current)"],
        "{reports:?}"
    );
    assert_eq!(fixture.focused().as_deref(), Some(C));
    // The other window has its own focus.
    assert_eq!(fixture.with_focus_pseudoclass(), [C, P]);

    // The focus follows the current widget.
    let reports = fixture.change(|scene| scene.current = vec!["z"]);
    assert_eq!(reports, ["c focus Out", "z focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(Z));

    // Nothing happens while the same widget is current.
    assert!(
        fixture
            .change(|scene| scene.consuming = vec!["a"])
            .is_empty()
    );
    assert_eq!(fixture.focused().as_deref(), Some(Z));
}

#[test]
fn widget_that_is_current_at_start_is_focused() {
    let fixture = Fixture::new(Scene {
        current: vec!["c"],
        ..Scene::default()
    });
    let mut reports = fixture.log.take();
    reports.sort();
    assert_eq!(reports, ["c focus In(Current)", "p focus In(Auto)"]);
    assert_eq!(fixture.focused().as_deref(), Some(C));
}

#[test]
fn each_window_follows_its_own_current_widget() {
    let mut fixture = Fixture::started(Scene::default());
    let reports = fixture.change(|scene| scene.current = vec!["q"]);
    assert_eq!(reports, ["p focus Out", "q focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(A));
    assert_eq!(fixture.focused_in(POPUP).as_deref(), Some(Q));
}

#[test]
fn current_widget_that_cannot_receive_focus_is_ignored() {
    let mut fixture = Fixture::started(Scene::default());
    // `inner` is not focusable.
    assert!(
        fixture
            .change(|scene| scene.current = vec!["inner"])
            .is_empty()
    );
    assert_eq!(fixture.focused().as_deref(), Some(A));

    let reports = fixture.change(|scene| {
        scene.disabled = vec!["c"];
        scene.current = vec!["c"];
    });
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // It doesn't receive the focus later, when it can.
    assert!(fixture.change(|scene| scene.disabled.clear()).is_empty());
    assert_eq!(fixture.focused().as_deref(), Some(A));
}

#[test]
fn focus_goes_to_closest_focusable_widget_above_one_that_is_not_current_anymore() {
    let mut fixture = Fixture::started(scene_with_focusable_inner());
    let reports = fixture.change(|scene| scene.current = vec!["inner"]);
    assert_eq!(reports, ["a focus Out", "inner focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(INNER));

    let reports = fixture.change(|scene| scene.current.clear());
    assert_eq!(reports, ["inner focus Out", "b focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(B));

    // `b` was not current, so nothing follows.
    assert!(fixture.change(|scene| scene.current.clear()).is_empty());
    assert_eq!(fixture.focused().as_deref(), Some(B));
}

#[test]
fn focus_goes_above_when_new_current_widget_cannot_receive_it() {
    let mut fixture = Fixture::started(scene_with_focusable_inner());
    fixture.change(|scene| scene.current = vec!["inner"]);
    assert_eq!(fixture.focused().as_deref(), Some(INNER));

    let reports = fixture.change(|scene| {
        scene.unfocusable = vec!["c"];
        scene.current = vec!["c"];
    });
    assert_eq!(reports, ["inner focus Out", "b focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(B));
}

#[test]
fn focus_stays_when_no_widget_above_can_receive_it() {
    let mut fixture = Fixture::started(Scene::default());
    fixture.change(|scene| scene.current = vec!["c"]);
    assert_eq!(fixture.focused().as_deref(), Some(C));

    assert!(fixture.change(|scene| scene.current.clear()).is_empty());
    assert_eq!(fixture.focused().as_deref(), Some(C));
}

#[test]
fn focus_stays_when_widget_that_is_not_current_anymore_does_not_have_it() {
    let mut fixture = Fixture::started(scene_with_focusable_inner());
    fixture.change(|scene| scene.current = vec!["inner"]);
    assert_eq!(fixture.focused().as_deref(), Some(INNER));
    fixture.send(tab());
    assert_eq!(fixture.focused().as_deref(), Some(C));

    assert!(fixture.change(|scene| scene.current.clear()).is_empty());
    assert_eq!(fixture.focused().as_deref(), Some(C));
}

#[test]
fn removed_current_widget_is_forgotten() {
    let mut fixture = Fixture::started(Scene::default());
    fixture.change(|scene| scene.current = vec!["c"]);
    assert_eq!(fixture.focused().as_deref(), Some(C));

    // The focus goes to the first widget, as for any removed widget.
    let reports = fixture.change(|scene| scene.removed = vec!["c"]);
    assert_eq!(reports, ["a focus In(Auto)"]);
    assert_eq!(fixture.focused().as_deref(), Some(A));

    // A new widget that is current receives the focus.
    let reports = fixture.change(|scene| scene.removed.clear());
    assert_eq!(reports, ["a focus Out", "c focus In(Current)"]);
    assert_eq!(fixture.focused().as_deref(), Some(C));
}
