use {
    super::*,
    crate::{
        app::App,
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        input::{FocusEvent, KeyEvents, MouseEvents, WidgetWithKeyEvents},
        key::{Key, KeyPath},
        style::{Style, StyleSheet, Theme, WidgetWithStyle},
        test_widgets::{log_builds, test_app_builder},
        types::PpxSuffix,
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
        widgets::Window,
    },
    anyhow::bail,
    derive_more::Debug,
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

/// A container that reports the mouse and focus events dispatched to it to `log`,
/// starting with `name`. It's focusable if the scene says so.
#[derive(Debug, Clone)]
struct Probe {
    name: &'static str,
    log: Log,
    /// Events that the widget consumes: `input`, `scroll`, `move`.
    consumed: Vec<&'static str>,
    /// Whether `mouse_input` fails.
    fail: bool,
    /// The shape of the mouse pointer that the widget asks for.
    cursor_icon: Option<CursorIcon>,
    children: Children,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Probe {
    fn new(name: &'static str, scene: &Scene) -> Self {
        let consumed = scene.consumed.iter();
        Self {
            name,
            log: scene.log.clone(),
            consumed: consumed
                .filter(|(probe, _)| *probe == name)
                .map(|(_, event)| *event)
                .collect(),
            fail: scene.failing == Some(name),
            cursor_icon: scene
                .cursor_icons
                .iter()
                .find(|(probe, _)| *probe == name)
                .map(|(_, icon)| *icon),
            children: Children::default(),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
        }
        .with_class(name)
        .with_focusable(scene.focusable.contains(&name))
    }

    fn with_child(mut self, widget: WidgetArc) -> Self {
        self.children.add(widget).unwrap();
        self
    }

    fn report(&self, event: String) -> bool {
        self.log.push(format!("{} {event}", self.name));
        let kind = event.split(' ').next().unwrap();
        self.consumed.contains(&kind)
    }
}

fn format_pos(pos: Point) -> String {
    format!("{},{}", pos.x().to_i32(), pos.y().to_i32())
}

fn format_inside(is_inside: bool) -> &'static str {
    if is_inside { "inside" } else { "outside" }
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
            consumed,
            fail,
            cursor_icon,
            children,
            mouse_events,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.name = name;
        self.log = log.clone();
        self.consumed = consumed.clone();
        self.fail = *fail;
        self.cursor_icon = *cursor_icon;
        let mut flags = UpdateFlags::default();
        flags |= self.children.update(children);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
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
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        self.report(format!("focus {:?}", event.data()));
        Ok(())
    }
}

impl AsRef<MouseEvents> for Probe {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Probe {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Probe {
    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let data = event.data();
        let mut report = format!(
            "input {:?} {:?} {} {} clicks={}",
            data.state(),
            data.button(),
            format_pos(data.pos()),
            format_inside(data.is_inside()),
            data.num_clicks()
        );
        if !data.modifiers().is_empty() {
            report.push_str(&format!(" modifiers={:?}", data.modifiers()));
        }
        let consumed = self.report(report);
        if self.fail {
            bail!("{} cannot handle input", self.name);
        }
        Ok(consumed)
    }

    fn mouse_scroll(&mut self, event: Event<'_, MouseScrollEvent>) -> anyhow::Result<bool> {
        let data = event.data();
        Ok(self.report(format!(
            "scroll {:?} {:?} {}",
            data.delta(),
            data.touch_phase(),
            format_pos(data.pos())
        )))
    }

    fn mouse_enter(&mut self, event: Event<'_, MouseEnterEvent>) -> anyhow::Result<()> {
        self.report(format!("enter {}", format_pos(event.data().pos())));
        Ok(())
    }

    fn mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        let data = event.data();
        Ok(self.report(format!(
            "move {} {}",
            format_pos(data.pos()),
            format_inside(data.is_inside())
        )))
    }

    fn mouse_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<()> {
        self.report("leave".into());
        Ok(())
    }

    fn mouse_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.report("grab lost".into());
        Ok(())
    }

    fn cursor_icon(&self) -> Option<CursorIcon> {
        self.cursor_icon
    }
}

/// Sizes and positions of the widgets of a `Scene`.
const CSS: &str = "
    .a { width: 100px; height: 50px }
    .x { width: 40px; height: 20px }
    .b { position: absolute; left: 20px; top: 10px; width: 30px; height: 30px }
    .c { width: 100px; height: 30px }
    .d { width: 100px; height: 20px }
    .y { width: 50px; height: 20px }
    .n { width: 60px; height: 40px }
    .c:hover { padding: 3px }
";

/// The root widget. Builds a window with probes:
///
/// ```text
/// .0      Window
/// .0.a    0,0 100x50
/// .0.a.x  0,0 40x20
/// .0.b    20,10 30x30, over `a` and `x`
/// .0.c    0,50 100x30
/// .0.d    0,80 100x20, disabled
/// .0.d.y  0,80 50x20
/// .0.w    Window
/// .0.w.n  0,0 60x40
/// ```
///
/// It registers after handlers for the events of `a`, which report them to `log`,
/// starting with `after a`. The before handlers (see `with_before_a`) report them
/// starting with `before a`.
#[derive(Debug, Clone, Default)]
struct Scene {
    log: Log,
    /// Probes and the events they consume.
    consumed: Vec<(&'static str, &'static str)>,
    /// The probe whose `mouse_input` fails.
    failing: Option<&'static str>,
    /// Probes that can receive the keyboard focus.
    focusable: Vec<&'static str>,
    /// Probes and the shapes of the mouse pointer they ask for.
    cursor_icons: Vec<(&'static str, CursorIcon)>,
    without_c: bool,
    a_disabled: bool,
    /// Whether all children of the window except `b` have a sorting key,
    /// so `b` is the first of them (see `Widget::with_sorting_key`).
    b_is_first: bool,
    /// Whether the nested window accepts the mouse drags of other windows.
    nested_is_mouse_popup: bool,
    /// Whether before handlers are registered for the events of `a`
    /// and whether they consume the events.
    before_a: Option<bool>,
    /// Whether the before handlers fail.
    before_a_fails: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Scene {
    fn consuming(mut self, probe: &'static str, event: &'static str) -> Self {
        self.consumed.push((probe, event));
        self
    }

    fn with_cursor_icon(mut self, probe: &'static str, icon: CursorIcon) -> Self {
        self.cursor_icons.push((probe, icon));
        self
    }

    fn focusable(mut self, probes: &[&'static str]) -> Self {
        self.focusable.extend(probes);
        self
    }

    /// Makes the scene register before handlers for the events of `a`.
    /// They consume the events if `consume` is set.
    fn with_before_a(mut self, consume: bool) -> Self {
        self.before_a = Some(consume);
        self
    }

    /// Reports an event of `a` received by a before handler and returns
    /// whether the handler consumes it.
    fn before_a(&mut self, event: String) -> anyhow::Result<bool> {
        self.log.push(format!("before a {event}"));
        if self.before_a_fails {
            bail!("before a failed");
        }
        Ok(self.before_a == Some(true))
    }

    /// Reports an event of `a` received by an after handler.
    fn after_a(&mut self, event: String) -> anyhow::Result<()> {
        self.log.push(format!("after a {event}"));
        Ok(())
    }

    fn before_a_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        self.before_a(describe_input(event.data()))
    }

    fn before_a_scroll(&mut self, event: Event<'_, MouseScrollEvent>) -> anyhow::Result<bool> {
        self.before_a(format!("scroll {}", format_pos(event.data().pos())))
    }

    fn before_a_enter(&mut self, event: Event<'_, MouseEnterEvent>) -> anyhow::Result<bool> {
        self.before_a(format!("enter {}", format_pos(event.data().pos())))
    }

    fn before_a_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        self.before_a(format!("move {}", format_pos(event.data().pos())))
    }

    fn before_a_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<bool> {
        self.before_a("leave".into())
    }

    fn before_a_grab_lost(
        &mut self,
        _event: Event<'_, MouseGrabLostEvent>,
    ) -> anyhow::Result<bool> {
        self.before_a("grab lost".into())
    }

    fn after_a_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<()> {
        self.after_a(describe_input(event.data()))
    }

    fn after_a_scroll(&mut self, event: Event<'_, MouseScrollEvent>) -> anyhow::Result<()> {
        self.after_a(format!("scroll {}", format_pos(event.data().pos())))
    }

    fn after_a_enter(&mut self, event: Event<'_, MouseEnterEvent>) -> anyhow::Result<()> {
        self.after_a(format!("enter {}", format_pos(event.data().pos())))
    }

    fn after_a_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<()> {
        self.after_a(format!("move {}", format_pos(event.data().pos())))
    }

    fn after_a_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<()> {
        self.after_a("leave".into())
    }

    fn after_a_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.after_a("grab lost".into())
    }
}

fn describe_input(data: &MouseInputEvent) -> String {
    format!("input {:?} {}", data.state(), format_pos(data.pos()))
}

impl Build for Scene {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut a = Probe::new("a", self)
            .with_child(Probe::new("x", self).with_key("x").arc())
            .after_mouse_input(ctx, Self::after_a_input)
            .after_mouse_scroll(ctx, Self::after_a_scroll)
            .after_mouse_enter(ctx, Self::after_a_enter)
            .after_mouse_move(ctx, Self::after_a_move)
            .after_mouse_leave(ctx, Self::after_a_leave)
            .after_mouse_grab_lost(ctx, Self::after_a_grab_lost)
            .with_enabled(!self.a_disabled);
        if self.before_a.is_some() {
            a = a
                .before_mouse_input(ctx, Self::before_a_input)
                .before_mouse_scroll(ctx, Self::before_a_scroll)
                .before_mouse_enter(ctx, Self::before_a_enter)
                .before_mouse_move(ctx, Self::before_a_move)
                .before_mouse_leave(ctx, Self::before_a_leave)
                .before_mouse_grab_lost(ctx, Self::before_a_grab_lost);
        }
        let mut d = Probe::new("d", self)
            .with_child(Probe::new("y", self).with_key("y").arc())
            .with_enabled(false);
        let mut nested = Window::new("nested")
            .with_mouse_popup(self.nested_is_mouse_popup)
            .with_child(Probe::new("n", self).with_key("n").arc())?;
        let mut c = Probe::new("c", self);
        let sorting_key = self.b_is_first.then(|| Key::from(1));
        a.common_mut().set_sorting_key(sorting_key.clone());
        c.common_mut().set_sorting_key(sorting_key.clone());
        d.common_mut().set_sorting_key(sorting_key.clone());
        nested.common_mut().set_sorting_key(sorting_key);
        let mut window = Window::new("main")
            .with_child(a.with_key("a").arc())?
            .with_child(Probe::new("b", self).with_key("b").arc())?;
        if !self.without_c {
            window = window.with_child(c.with_key("c").arc())?;
        }
        let window = window
            .with_child(d.with_key("d").arc())?
            .with_child(nested.with_key("w").arc())?;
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

/// An application of a `Scene` and what is used to send mouse events to it.
struct Fixture {
    app: App,
    log: Log,
    window: WidgetId,
}

impl Fixture {
    fn new(scene: Scene) -> Self {
        let log = scene.log.clone();
        let app = test_app_builder(scene)
            .with_theme(Theme::empty())
            .with_css(CSS)
            .unwrap()
            .build()
            .unwrap();
        let window = app.ui().find(&path(".#0")).unwrap();
        Self { app, log, window }
    }

    fn id(&self, at: &str) -> WidgetId {
        self.app.ui().find(&path(at)).unwrap()
    }

    /// Moves the pointer and returns what is reported.
    fn move_to(&mut self, x: i32, y: i32) -> Vec<String> {
        let pos = Point::new(x.ppx(), y.ppx());
        self.app.cursor_moved(self.window, device(), pos).unwrap();
        self.log.take()
    }

    fn leave_window(&mut self) -> Vec<String> {
        self.app.cursor_left(self.window).unwrap();
        self.log.take()
    }

    fn input(&mut self, state: ElementState, button: MouseButton) -> Vec<String> {
        self.app
            .mouse_input(self.window, device(), state, button)
            .unwrap();
        self.log.take()
    }

    fn press(&mut self) -> Vec<String> {
        self.input(ElementState::Pressed, MouseButton::Left)
    }

    fn release(&mut self) -> Vec<String> {
        self.input(ElementState::Released, MouseButton::Left)
    }

    fn scroll(&mut self) -> Vec<String> {
        let delta = MouseScrollDelta::LineDelta(0.0, 1.0);
        self.app
            .mouse_wheel(self.window, device(), delta, TouchPhase::Moved)
            .unwrap();
        self.log.take()
    }

    fn lose_focus(&mut self) -> Vec<String> {
        self.app.window_focus_changed(self.window, false).unwrap();
        self.log.take()
    }

    /// Path of the widget that has the keyboard focus of the window.
    fn focused(&self) -> Option<String> {
        let focused = self.app.ui().focused_widget(self.window)?;
        Some(self.app.ui().path_of(focused).unwrap().to_string())
    }

    fn grabber(&self) -> Option<WidgetId> {
        self.app.ui().mouse_grabber(self.window)
    }

    /// Returns the paths of the widgets that have the `:hover` pseudo-class.
    fn hovered(&self) -> Vec<&'static str> {
        let paths = [
            ".#0", ".#0.a", ".#0.a.x", ".#0.b", ".#0.c", ".#0.d", ".#0.d.y", ".#0.w", ".#0.w.n",
        ];
        let is_hovered = |at: &&str| {
            let id = self.app.ui().find(&path(at));
            id.is_some_and(|id| self.app.ui().is_hovered(id).unwrap())
        };
        paths.into_iter().filter(is_hovered).collect()
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn device() -> DeviceId {
    DeviceId::dummy()
}

#[test]
fn scene_layout() {
    let fixture = Fixture::new(Scene::default());
    assert_eq!(
        fixture.app.ui().layout_dump(),
        "\
        .#0 0,0 100x100\n\
        .#0.a 0,0 100x50\n\
        .#0.a.x 0,0 40x20\n\
        .#0.b 20,10 30x30\n\
        .#0.c 0,50 100x30\n\
        .#0.d 0,80 100x20\n\
        .#0.d.y 0,0 50x20\n\
        .#0.w 0,0 60x40\n\
        .#0.w.n 0,0 60x40\n"
    );
}

#[test]
fn input_is_offered_to_topmost_widget_then_to_others_then_to_parent() {
    let mut fixture = Fixture::new(Scene::default());
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.press(),
        [
            "b input Pressed Left 10,5 inside clicks=1",
            "x input Pressed Left 30,15 inside clicks=1",
            "a input Pressed Left 30,15 inside clicks=1",
            // The after handler registered by the parent is called
            // when the widget has handled the event.
            "after a input Pressed 30,15"
        ]
    );
    // Nothing has consumed the press.
    assert_eq!(fixture.grabber(), None);
    assert_eq!(
        fixture.release(),
        [
            "b input Released Left 10,5 inside clicks=1",
            "x input Released Left 30,15 inside clicks=1",
            "a input Released Left 30,15 inside clicks=1",
            "after a input Released 30,15"
        ]
    );
}

#[test]
fn topmost_widget_is_the_last_one_in_the_order_of_sorting_keys() {
    // The names of the widgets that have received the events.
    let names = |reports: Vec<String>| -> Vec<String> {
        let names = reports.iter().map(|report| report.split(' ').next());
        names.map(|name| name.unwrap().to_owned()).collect()
    };
    let mut fixture = Fixture::new(Scene::default());
    let layout = |fixture: &Fixture| -> Vec<String> {
        let dump = fixture.app.ui().layout_dump();
        let mut lines: Vec<String> = dump.lines().map(String::from).collect();
        lines.sort();
        lines
    };
    let initial_layout = layout(&fixture);
    fixture.move_to(30, 15);
    assert_eq!(names(fixture.press()), ["b", "x", "a", "after"]);
    fixture.release();

    let (tree, system) = fixture.app.ui_and_system_mut();
    let root = tree.root();
    let scene = tree.widget_mut(root).unwrap();
    scene.downcast_mut::<Scene>().unwrap().b_is_first = true;
    tree.expand(system, root).unwrap();
    fixture.app.process_events().unwrap();
    fixture.log.take();
    // The widgets have the same positions: only `b` is absolute.
    assert_eq!(layout(&fixture), initial_layout);
    assert_eq!(names(fixture.press()), ["x", "a", "after", "b"]);
    fixture.release();

    let mut fixture = Fixture::new(Scene {
        b_is_first: true,
        ..Scene::default()
    });
    fixture.move_to(30, 15);
    assert_eq!(names(fixture.press()), ["x", "a", "after", "b"]);
}

#[test]
fn input_is_offered_only_to_widgets_under_pointer() {
    let mut fixture = Fixture::new(Scene::default());
    fixture.move_to(70, 45);
    assert_eq!(
        fixture.press(),
        [
            "a input Pressed Left 70,45 inside clicks=1",
            "after a input Pressed 70,45"
        ]
    );
    fixture.release();
    // The right and the bottom edges are not a part of a widget.
    // The position of the pointer doesn't matter for counting the clicks.
    fixture.move_to(50, 40);
    assert_eq!(
        fixture.press(),
        [
            "a input Pressed Left 50,40 inside clicks=2",
            "after a input Pressed 50,40"
        ]
    );
    fixture.release();
    fixture.move_to(49, 39);
    assert_eq!(
        fixture.press()[..2],
        [
            "b input Pressed Left 29,29 inside clicks=3",
            "a input Pressed Left 49,39 inside clicks=3",
        ]
    );
}

#[test]
fn consumed_input_is_not_propagated() {
    let mut fixture = Fixture::new(Scene::default().consuming("x", "input"));
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.press(),
        [
            "b input Pressed Left 10,5 inside clicks=1",
            "x input Pressed Left 30,15 inside clicks=1",
        ]
    );
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.a.x")));
}

#[traced_test]
#[test]
fn failed_callback_does_not_consume_and_event_is_still_emitted() {
    let scene = Scene {
        failing: Some("a"),
        ..Scene::default().consuming("a", "input")
    };
    let mut fixture = Fixture::new(scene);
    fixture.move_to(70, 45);
    assert_eq!(
        fixture.press(),
        [
            "a input Pressed Left 70,45 inside clicks=1",
            "after a input Pressed 70,45"
        ]
    );
    assert!(logs_contain(
        "`mouse_input` handler failed: a cannot handle input"
    ));
    assert_eq!(fixture.grabber(), None);
}

#[test]
fn disabled_widgets_do_not_receive_events() {
    let mut fixture = Fixture::new(Scene::default());
    assert_eq!(fixture.move_to(10, 85), [""; 0]);
    assert_eq!(fixture.press(), [""; 0]);
    assert_eq!(fixture.release(), [""; 0]);
    assert_eq!(fixture.scroll(), [""; 0]);
    // Only the window is entered.
    assert_eq!(fixture.hovered(), [".#0"]);
}

#[test]
fn nested_window_does_not_receive_events_of_outer_window() {
    let mut fixture = Fixture::new(Scene::default());
    // The pointer is within the rect that `n` has in its own window.
    assert_eq!(
        fixture.move_to(55, 30),
        [
            "a enter 55,30",
            "after a enter 55,30",
            "a move 55,30 inside",
            "after a move 55,30"
        ]
    );

    let nested = fixture.id(".#0.w");
    let pos = Point::new(55.ppx(), 30.ppx());
    fixture.app.cursor_moved(nested, device(), pos).unwrap();
    assert_eq!(fixture.log.take(), ["n enter 55,30", "n move 55,30 inside"]);
    assert_eq!(fixture.hovered(), [".#0", ".#0.a", ".#0.w", ".#0.w.n"]);
    // Each window has its own state.
    fixture.app.cursor_left(nested).unwrap();
    assert_eq!(fixture.log.take(), ["n leave"]);
    assert_eq!(fixture.hovered(), [".#0", ".#0.a"]);
}

#[test]
fn pointer_enters_and_leaves_widgets() {
    let mut fixture = Fixture::new(Scene::default());
    assert_eq!(fixture.hovered(), [""; 0]);
    assert_eq!(
        fixture.move_to(30, 15),
        [
            "b enter 10,5",
            "b move 10,5 inside",
            "x enter 30,15",
            "x move 30,15 inside",
            "a enter 30,15",
            "after a enter 30,15",
            "a move 30,15 inside",
            "after a move 30,15"
        ]
    );
    assert_eq!(fixture.hovered(), [".#0", ".#0.a", ".#0.a.x", ".#0.b"]);

    // No widget is entered twice.
    assert_eq!(
        fixture.move_to(31, 15),
        [
            "b move 11,5 inside",
            "x move 31,15 inside",
            "a move 31,15 inside",
            "after a move 31,15"
        ]
    );

    // The widgets that the pointer has left are notified first, in the order of entering.
    assert_eq!(
        fixture.move_to(70, 45),
        [
            "b leave",
            "x leave",
            "a move 70,45 inside",
            "after a move 70,45"
        ]
    );
    assert_eq!(fixture.hovered(), [".#0", ".#0.a"]);

    assert_eq!(
        fixture.move_to(10, 60),
        [
            "a leave",
            "after a leave",
            "c enter 10,10",
            "c move 10,10 inside"
        ]
    );
    assert_eq!(fixture.hovered(), [".#0", ".#0.c"]);

    assert_eq!(fixture.leave_window(), ["c leave"]);
    assert_eq!(fixture.hovered(), [""; 0]);
    // The position of the pointer is not known now.
    assert_eq!(fixture.press(), [""; 0]);
    assert_eq!(fixture.scroll(), [""; 0]);
}

#[test]
fn unchanged_position_is_ignored() {
    let mut fixture = Fixture::new(Scene::default());
    assert_eq!(fixture.move_to(10, 60).len(), 2);
    assert_eq!(fixture.move_to(10, 60), [""; 0]);
}

#[test]
fn consumed_move_is_not_propagated_and_parent_is_not_entered() {
    let mut fixture = Fixture::new(Scene::default().consuming("x", "move"));
    assert_eq!(fixture.move_to(5, 5), ["x enter 5,5", "x move 5,5 inside"]);
    assert_eq!(fixture.hovered(), [".#0.a.x"]);
    // The parent is entered when the pointer moves over a part of it
    // that is not covered by the child.
    assert_eq!(
        fixture.move_to(5, 30),
        [
            "x leave",
            "a enter 5,30",
            "after a enter 5,30",
            "a move 5,30 inside",
            "after a move 5,30"
        ]
    );
    // Moving over the child doesn't make the pointer leave the parent.
    assert_eq!(fixture.move_to(5, 5), ["x enter 5,5", "x move 5,5 inside"]);
    assert_eq!(fixture.hovered(), [".#0", ".#0.a", ".#0.a.x"]);
}

#[test]
fn hover_pseudoclass_changes_style() {
    let mut fixture = Fixture::new(Scene::default());
    let c = fixture.id(".#0.c");
    let padding = |fixture: &Fixture| fixture.app.ui().common_style(c).unwrap().padding.top;
    assert_eq!(padding(&fixture), 0.ppx());
    fixture.move_to(10, 60);
    assert_eq!(padding(&fixture), 3.ppx());
    fixture.move_to(10, 10);
    assert_eq!(padding(&fixture), 0.ppx());
}

#[test]
fn scroll_is_propagated_until_consumed() {
    let mut fixture = Fixture::new(Scene::default());
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.scroll(),
        [
            "b scroll LineDelta(0.0, 1.0) Moved 10,5",
            "x scroll LineDelta(0.0, 1.0) Moved 30,15",
            "a scroll LineDelta(0.0, 1.0) Moved 30,15",
            "after a scroll 30,15"
        ]
    );

    let mut fixture = Fixture::new(Scene::default().consuming("b", "scroll"));
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.scroll(),
        ["b scroll LineDelta(0.0, 1.0) Moved 10,5"]
    );
    // Scrolling doesn't start a mouse grab.
    assert_eq!(fixture.grabber(), None);
}

#[test]
fn widget_that_consumes_press_grabs_mouse_until_all_buttons_are_released() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    let c = fixture.id(".#0.c");
    fixture.move_to(10, 60);
    assert_eq!(
        fixture.press(),
        ["c input Pressed Left 10,10 inside clicks=1"]
    );
    assert_eq!(fixture.grabber(), Some(c));

    // All events are sent to the grabber. Other widgets are not entered,
    // and the grabber is not left.
    assert_eq!(fixture.move_to(30, 15), ["c move 30,-35 outside"]);
    assert_eq!(fixture.hovered(), [".#0", ".#0.c"]);
    assert_eq!(
        fixture.scroll(),
        ["c scroll LineDelta(0.0, 1.0) Moved 30,-35"]
    );
    assert_eq!(
        fixture.input(ElementState::Pressed, MouseButton::Right),
        ["c input Pressed Right 30,-35 outside clicks=1"]
    );
    assert_eq!(
        fixture.release(),
        ["c input Released Left 30,-35 outside clicks=1"]
    );
    assert_eq!(fixture.grabber(), Some(c));

    // The last release is still sent to the grabber. Then it's left.
    assert_eq!(
        fixture.input(ElementState::Released, MouseButton::Right),
        [
            "c input Released Right 30,-35 outside clicks=1",
            "c grab lost",
            "c leave"
        ]
    );
    assert_eq!(fixture.grabber(), None);
    assert_eq!(fixture.hovered(), [".#0"]);

    // The widgets under the pointer are entered when it moves.
    assert_eq!(fixture.move_to(30, 16)[0], "b enter 10,6");
}

#[test]
fn release_over_grabber_ends_grab() {
    let mut fixture = Fixture::new(Scene::default().consuming("a", "input"));
    fixture.move_to(70, 45);
    fixture.press();
    // The pointer is still over the grabber, so it's not left.
    // The grabber consumes the release, so the after handler of the parent
    // is only called for the lost grab.
    assert_eq!(
        fixture.release(),
        [
            "a input Released Left 70,45 inside clicks=1",
            "a grab lost",
            "after a grab lost"
        ]
    );
    assert_eq!(fixture.grabber(), None);
    // There is no grab to lose.
    assert_eq!(fixture.lose_focus(), [""; 0]);
}

#[test]
fn grabber_offers_events_to_its_children() {
    let mut fixture = Fixture::new(Scene::default().consuming("a", "input"));
    fixture.move_to(70, 45);
    fixture.press();
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.a")));
    assert_eq!(
        fixture.move_to(5, 5),
        [
            "x enter 5,5",
            "x move 5,5 inside",
            "a move 5,5 inside",
            "after a move 5,5"
        ]
    );
    // The press of another button is not sent to `b`.
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.input(ElementState::Pressed, MouseButton::Right),
        [
            "x input Pressed Right 30,15 inside clicks=1",
            "a input Pressed Right 30,15 inside clicks=1",
        ]
    );
}

#[test]
fn scroll_ends_grab_when_no_buttons_are_pressed() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    fixture.move_to(10, 10);
    // The release is not delivered while the pointer is outside of the window.
    fixture.leave_window();
    assert_eq!(fixture.release(), [""; 0]);
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.c")));

    fixture.move_to(10, 10);
    assert_eq!(
        fixture.scroll(),
        [
            "c scroll LineDelta(0.0, 1.0) Moved 10,-40",
            "c grab lost",
            "c leave"
        ]
    );
    assert_eq!(fixture.grabber(), None);
}

#[test]
fn losing_window_focus_ends_grab() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    // The pointer is still over the grabber.
    assert_eq!(fixture.lose_focus(), ["c grab lost"]);
    assert_eq!(fixture.grabber(), None);
    assert_eq!(fixture.hovered(), [".#0", ".#0.c"]);
    fixture.release();

    fixture.press();
    fixture.move_to(10, 10);
    assert_eq!(fixture.lose_focus(), ["c grab lost", "c leave"]);
    assert_eq!(fixture.grabber(), None);

    // Getting the focus or losing it without a grab does nothing.
    fixture
        .app
        .window_focus_changed(fixture.window, true)
        .unwrap();
    assert_eq!(fixture.lose_focus(), [""; 0]);
}

#[test]
fn disabling_grabber_ends_grab() {
    let mut fixture = Fixture::new(Scene::default().consuming("a", "input"));
    fixture.move_to(70, 45);
    fixture.press();
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.a")));
    fixture.move_to(10, 60);

    let (tree, system) = fixture.app.ui_and_system_mut();
    let root = tree.root();
    let scene = tree.widget_mut(root).unwrap();
    scene.downcast_mut::<Scene>().unwrap().a_disabled = true;
    tree.expand(system, root).unwrap();
    fixture.log.take();
    fixture.app.process_events().unwrap();
    // The handler of the parent is called as well.
    assert_eq!(
        fixture.log.take(),
        [
            "a grab lost",
            "after a grab lost",
            "a leave",
            "after a leave"
        ]
    );
    assert_eq!(fixture.grabber(), None);

    // It's reported once. The release is sent to the widget under the pointer.
    fixture.app.process_events().unwrap();
    assert_eq!(fixture.log.take(), [""; 0]);
    assert_eq!(
        fixture.release(),
        ["c input Released Left 10,10 inside clicks=1"]
    );
}

#[test]
fn hiding_grabber_ends_grab() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    let sheet = StyleSheet::parse(".c { display: none }").unwrap();
    fixture.app.system_mut().add_style_sheet(Arc::new(sheet));
    fixture.app.process_events().unwrap();
    assert_eq!(fixture.log.take(), ["c grab lost"]);
    assert_eq!(fixture.grabber(), None);
}

#[test]
fn change_of_other_widgets_keeps_grab() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    let sheet = StyleSheet::parse(".a { display: none }").unwrap();
    fixture.app.system_mut().add_style_sheet(Arc::new(sheet));
    fixture.app.process_events().unwrap();
    assert_eq!(fixture.log.take(), [""; 0]);
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.c")));
}

#[test]
fn events_for_removed_grabber_are_dropped() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    let c = fixture.id(".#0.c");
    assert_eq!(fixture.grabber(), Some(c));

    let (tree, system) = fixture.app.ui_and_system_mut();
    let root = tree.root();
    let scene = tree.widget_mut(root).unwrap();
    scene.downcast_mut::<Scene>().unwrap().without_c = true;
    tree.expand(system, root).unwrap();
    fixture.app.process_events().unwrap();
    assert!(!fixture.app.ui().contains(c));

    assert_eq!(fixture.move_to(30, 15), [""; 0]);
    assert_eq!(fixture.scroll(), [""; 0]);
    assert_eq!(fixture.release(), [""; 0]);
    // The grab still ends.
    assert_eq!(fixture.grabber(), None);
    assert_eq!(fixture.move_to(30, 16)[0], "b enter 10,6");
}

#[test]
fn presses_of_same_button_are_counted() {
    let mut fixture = Fixture::new(Scene::default());
    fixture.move_to(10, 60);
    assert_eq!(
        fixture.press(),
        ["c input Pressed Left 10,10 inside clicks=1"]
    );
    assert_eq!(
        fixture.release(),
        ["c input Released Left 10,10 inside clicks=1"]
    );
    assert_eq!(
        fixture.press(),
        ["c input Pressed Left 10,10 inside clicks=2"]
    );
    assert_eq!(
        fixture.release(),
        ["c input Released Left 10,10 inside clicks=2"]
    );
    assert_eq!(
        fixture.input(ElementState::Pressed, MouseButton::Right),
        ["c input Pressed Right 10,10 inside clicks=1"]
    );
    fixture.input(ElementState::Released, MouseButton::Right);

    std::thread::sleep(DOUBLE_CLICK_TIMEOUT);
    assert_eq!(
        fixture.input(ElementState::Pressed, MouseButton::Right),
        ["c input Pressed Right 10,10 inside clicks=1"]
    );
}

#[test]
fn widgets_that_received_events_are_built_again() {
    let mut fixture = Fixture::new(Scene::default());
    let (a, x, window) = (fixture.id(".#0.a"), fixture.id(".#0.a.x"), fixture.window);
    let builds = log_builds(fixture.app.ui_mut());
    fixture.move_to(5, 5);
    // The scene handles the events of `a` with its after handlers, so it's built too.
    let root = fixture.app.ui().root();
    let builds = builds.take();
    for id in [root, window, a, x] {
        assert_eq!(builds.iter().filter(|built| **built == id).count(), 1);
    }
}

#[test]
fn mouse_events_require_window() {
    let mut fixture = Fixture::new(Scene::default());
    let a = fixture.id(".#0.a");
    let app = &mut fixture.app;
    let pos = Point::default();
    let (pressed, left) = (ElementState::Pressed, MouseButton::Left);
    let delta = MouseScrollDelta::LineDelta(0.0, 1.0);
    let errors = [
        app.cursor_moved(a, device(), pos).unwrap_err(),
        app.cursor_left(a).unwrap_err(),
        app.mouse_input(a, device(), pressed, left).unwrap_err(),
        app.mouse_wheel(a, device(), delta, TouchPhase::Moved)
            .unwrap_err(),
        app.window_focus_changed(a, false).unwrap_err(),
    ];
    for error in errors {
        assert_eq!(error.to_string(), format!("widget {a} is not a Window"));
    }
}

#[test]
fn state_of_removed_window_is_forgotten() {
    let mut fixture = Fixture::new(Scene::default().consuming("c", "input"));
    fixture.move_to(10, 60);
    fixture.press();
    let window = fixture.window;
    assert!(fixture.app.ui().mouse.windows.contains_key(&window));
    let (ui, system) = fixture.app.ui_and_system_mut();
    ui.remove_subtree(system, window).unwrap();
    assert!(ui.mouse.windows.is_empty());
    assert_eq!(ui.mouse_grabber(window), None);
}

// Drags over popup windows.

/// A scene with the main window at 100,100 on the desktop and the nested window,
/// which accepts mouse drags if `is_mouse_popup`, at 300,100. `c` grabs the mouse
/// when it's pressed.
fn popup_fixture(is_mouse_popup: bool) -> Fixture {
    let scene = Scene {
        nested_is_mouse_popup: is_mouse_popup,
        ..Scene::default().consuming("c", "input")
    };
    let mut fixture = Fixture::new(scene);
    let (main, nested) = (fixture.window, fixture.id(".#0.w"));
    let main_pos = Some(Point::new(100.ppx(), 100.ppx()));
    fixture.app.window_moved(main, main_pos).unwrap();
    let nested_pos = Some(Point::new(300.ppx(), 100.ppx()));
    fixture.app.window_moved(nested, nested_pos).unwrap();
    fixture.log.take();
    fixture
}

#[test]
fn drag_over_mouse_popup_is_dispatched_to_it() {
    let mut fixture = popup_fixture(true);
    let nested = fixture.id(".#0.w");
    fixture.move_to(10, 60);
    fixture.press();
    let grabber = fixture.grabber();
    assert_eq!(grabber, Some(fixture.id(".#0.c")));
    // 310,110 on the desktop is 10,10 in the nested window.
    assert_eq!(
        fixture.move_to(210, 10),
        ["n enter 10,10", "n move 10,10 inside"]
    );
    // The main window knows that the pointer is outside it.
    assert_eq!(fixture.hovered(), [".#0.c", ".#0.w", ".#0.w.n"]);
    assert_eq!(fixture.move_to(215, 12), ["n move 15,12 inside"]);
    // The grab of the main window goes on.
    assert_eq!(fixture.grabber(), grabber);
    assert_eq!(fixture.app.ui().mouse_grabber(nested), None);

    // The pointer leaves the popup. It's outside the main window.
    assert_eq!(
        fixture.move_to(150, 10),
        ["n leave", "c move 150,-40 outside"]
    );
    assert_eq!(fixture.hovered(), [".#0.c"]);
    assert_eq!(
        fixture.move_to(259, 39),
        ["n enter 59,39", "n move 59,39 inside"]
    );
    assert_eq!(
        fixture.move_to(260, 40),
        ["n leave", "c move 260,-10 outside"]
    );
}

#[test]
fn release_over_mouse_popup_is_dispatched_to_it_and_ends_grab() {
    let mut fixture = popup_fixture(true);
    fixture.move_to(10, 60);
    fixture.press();
    fixture.move_to(210, 10);
    // The popup has not seen the press. The main window knows where the pointer is
    // while it's over the popup, so `c` is left when the grab ends: the OS may not
    // report another movement.
    assert_eq!(
        fixture.release(),
        [
            "c grab lost",
            "c leave",
            "n input Released Left 10,10 inside clicks=0"
        ]
    );
    assert_eq!(fixture.grabber(), None);
    assert!(fixture.app.ui().mouse.cross_window_drag.is_none());
    assert_eq!(fixture.hovered(), [".#0.w", ".#0.w.n"]);
    // The main window doesn't have pressed buttons: the next movement is its own.
    assert_eq!(fixture.move_to(212, 10), Vec::<String>::new());
    assert_eq!(fixture.hovered(), [".#0", ".#0.w", ".#0.w.n"]);
}

#[test]
fn release_of_one_of_two_buttons_over_mouse_popup_keeps_grab() {
    let mut fixture = popup_fixture(true);
    fixture.move_to(10, 60);
    fixture.press();
    fixture.input(ElementState::Pressed, MouseButton::Right);
    fixture.move_to(210, 10);
    assert_eq!(
        fixture.input(ElementState::Released, MouseButton::Right),
        ["n input Released Right 10,10 inside clicks=0"]
    );
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.c")));
    assert!(fixture.app.ui().mouse.cross_window_drag.is_some());
    assert_eq!(
        fixture.release(),
        [
            "c grab lost",
            "c leave",
            "n input Released Left 10,10 inside clicks=0"
        ]
    );
    assert!(fixture.app.ui().mouse.cross_window_drag.is_none());
}

#[test]
fn small_movement_is_not_dispatched_to_mouse_popup() {
    let mut fixture = popup_fixture(true);
    // The popup is over the main window: 12,58 in it.
    let nested = fixture.id(".#0.w");
    let nested_pos = Some(Point::new(112.ppx(), 158.ppx()));
    fixture.app.window_moved(nested, nested_pos).unwrap();
    fixture.move_to(10, 60);
    fixture.press();
    assert_eq!(fixture.move_to(14, 56), ["c move 14,6 inside"]);
    assert_eq!(fixture.move_to(13, 62), ["c move 13,12 inside"]);
    // Once the pointer has moved far enough, it can return.
    assert_eq!(
        fixture.move_to(15, 60),
        ["n enter 3,2", "n move 3,2 inside"]
    );
    assert_eq!(fixture.move_to(13, 62), ["n move 1,4 inside"]);
}

#[test]
fn movement_without_pressed_buttons_is_not_dispatched_to_mouse_popup() {
    let mut fixture = popup_fixture(true);
    fixture.move_to(10, 60);
    assert_eq!(fixture.move_to(210, 10), ["c leave"]);
    assert_eq!(fixture.hovered(), [".#0"]);
}

#[test]
fn drag_is_not_dispatched_to_window_that_is_not_mouse_popup() {
    let mut fixture = popup_fixture(false);
    fixture.move_to(10, 60);
    fixture.press();
    assert_eq!(fixture.move_to(210, 10), ["c move 210,-40 outside"]);
    assert_eq!(
        fixture.release(),
        [
            "c input Released Left 210,-40 outside clicks=1",
            "c grab lost",
            "c leave"
        ]
    );
}

#[test]
fn drag_is_not_dispatched_to_mouse_popup_without_known_positions() {
    // The position of the popup is not known.
    let mut fixture = popup_fixture(true);
    let nested = fixture.id(".#0.w");
    fixture.app.window_moved(nested, None).unwrap();
    fixture.move_to(10, 60);
    fixture.press();
    assert_eq!(fixture.move_to(210, 10), ["c move 210,-40 outside"]);
    fixture.release();

    // The position of the pressed window is not known.
    let mut fixture = popup_fixture(true);
    let main = fixture.window;
    fixture.app.window_moved(main, None).unwrap();
    fixture.move_to(10, 60);
    fixture.press();
    assert!(fixture.app.ui().mouse.cross_window_drag.is_none());
    assert_eq!(fixture.move_to(210, 10), ["c move 210,-40 outside"]);
}

#[test]
fn drag_is_forgotten_with_its_window() {
    let mut fixture = popup_fixture(true);
    fixture.move_to(10, 60);
    fixture.press();
    assert!(fixture.app.ui().mouse.cross_window_drag.is_some());
    let window = fixture.window;
    let (ui, system) = fixture.app.ui_and_system_mut();
    ui.remove_subtree(system, window).unwrap();
    assert!(ui.mouse.cross_window_drag.is_none());
}

// Before and after handlers.

#[test]
fn before_handlers_are_called_before_the_widget() {
    let mut fixture = Fixture::new(Scene::default().with_before_a(false));
    assert_eq!(
        fixture.move_to(70, 45),
        [
            "before a enter 70,45",
            "a enter 70,45",
            "after a enter 70,45",
            "before a move 70,45",
            "a move 70,45 inside",
            "after a move 70,45",
        ]
    );
    assert_eq!(
        fixture.press(),
        [
            "before a input Pressed 70,45",
            "a input Pressed Left 70,45 inside clicks=1",
            "after a input Pressed 70,45",
        ]
    );
    // Nothing has consumed the press.
    assert_eq!(fixture.grabber(), None);
    fixture.release();
    let reports = fixture.scroll();
    assert_eq!(reports.len(), 3);
    assert_eq!(reports[0], "before a scroll 70,45");
    assert_eq!(reports[2], "after a scroll 70,45");
    assert_eq!(
        fixture.move_to(10, 60)[..3],
        ["before a leave", "a leave", "after a leave"]
    );
}

#[test]
fn event_consumed_by_before_handler_is_not_delivered_to_the_widget() {
    let mut fixture = Fixture::new(Scene::default().with_before_a(true));
    let a = fixture.id(".#0.a");
    // Neither `a`, nor the after handlers, nor the window receive the events.
    assert_eq!(
        fixture.move_to(70, 45),
        ["before a enter 70,45", "before a move 70,45"]
    );
    // The widget is still entered.
    assert_eq!(fixture.hovered(), [".#0.a"]);
    assert_eq!(fixture.scroll(), ["before a scroll 70,45"]);

    // The widget whose press is consumed becomes the mouse grabber.
    assert_eq!(fixture.press(), ["before a input Pressed 70,45"]);
    assert_eq!(fixture.grabber(), Some(a));
    assert_eq!(fixture.move_to(10, 60), ["before a move 10,60"]);
    assert_eq!(
        fixture.release(),
        [
            "before a input Released 10,60",
            "before a grab lost",
            "before a leave"
        ]
    );
    assert_eq!(fixture.grabber(), None);
    assert_eq!(fixture.hovered(), [""; 0]);
}

#[test]
fn event_consumed_by_the_widget_is_not_passed_to_after_handlers() {
    let scene = Scene::default()
        .with_before_a(false)
        .consuming("a", "input")
        .consuming("a", "scroll")
        .consuming("a", "move");
    let mut fixture = Fixture::new(scene);
    assert_eq!(
        fixture.move_to(70, 45),
        [
            "before a enter 70,45",
            "a enter 70,45",
            "after a enter 70,45",
            "before a move 70,45",
            "a move 70,45 inside",
        ]
    );
    assert_eq!(
        fixture.press(),
        [
            "before a input Pressed 70,45",
            "a input Pressed Left 70,45 inside clicks=1",
        ]
    );
    let reports = fixture.scroll();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0], "before a scroll 70,45");
}

#[traced_test]
#[test]
fn failed_before_handler_does_not_consume() {
    let mut scene = Scene::default().with_before_a(true);
    scene.before_a_fails = true;
    let mut fixture = Fixture::new(scene);
    let root = fixture.id("root");
    fixture.move_to(70, 45);
    assert_eq!(
        fixture.press(),
        [
            "before a input Pressed 70,45",
            "a input Pressed Left 70,45 inside clicks=1",
            "after a input Pressed 70,45",
        ]
    );
    assert!(logs_contain(&format!(
        "`before_mouse_input` handler failed: before a failed id={root}"
    )));
}

// Focus.

#[test]
fn press_focuses_topmost_widget_under_pointer() {
    let mut fixture = Fixture::new(Scene::default().focusable(&["a", "b", "c"]));
    assert_eq!(fixture.log.take(), ["a focus In(Auto)"]);
    fixture.move_to(10, 60);
    assert_eq!(
        fixture.press(),
        [
            "c input Pressed Left 10,10 inside clicks=1",
            "a focus Out",
            "c focus In(Mouse)",
        ]
    );
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));
    // A release doesn't change the focus, and neither does a press
    // on the focused widget.
    assert_eq!(
        fixture.release(),
        ["c input Released Left 10,10 inside clicks=1"]
    );
    fixture.press();
    fixture.release();
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));

    // `b` is over `a` and `x`.
    fixture.move_to(30, 15);
    let reports = fixture.press();
    assert_eq!(reports[4..6], ["c focus Out", "b focus In(Mouse)"]);
    assert_eq!(fixture.focused().as_deref(), Some(".#0.b"));
}

#[test]
fn press_focuses_widget_that_consumes_it() {
    let scene = Scene::default()
        .focusable(&["a", "b", "c"])
        .consuming("a", "input");
    let mut fixture = Fixture::new(scene);
    fixture.move_to(10, 60);
    fixture.press();
    fixture.release();
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));

    // `b` is the topmost widget, but it doesn't consume the press.
    fixture.move_to(30, 15);
    assert_eq!(
        fixture.press(),
        [
            "b input Pressed Left 10,5 inside clicks=2",
            "x input Pressed Left 30,15 inside clicks=2",
            "a input Pressed Left 30,15 inside clicks=2",
            "c focus Out",
            "a focus In(Mouse)"
        ]
    );
    assert_eq!(fixture.focused().as_deref(), Some(".#0.a"));
}

#[test]
fn press_focuses_closest_focusable_ancestor() {
    let mut fixture = Fixture::new(Scene::default().focusable(&["a", "c"]));
    fixture.move_to(10, 60);
    fixture.press();
    fixture.release();
    fixture.log.take();

    // Only `x` and `a` are here.
    fixture.move_to(5, 5);
    let reports = fixture.press();
    assert_eq!(reports[3..5], ["c focus Out", "a focus In(Mouse)"]);
    assert_eq!(fixture.focused().as_deref(), Some(".#0.a"));
    fixture.release();

    // The same if the widget that cannot receive the focus consumes the press.
    let scene = Scene::default()
        .focusable(&["a", "c"])
        .consuming("x", "input");
    let mut fixture = Fixture::new(scene);
    fixture.move_to(10, 60);
    fixture.press();
    fixture.release();
    fixture.move_to(5, 5);
    assert_eq!(
        fixture.press(),
        [
            "x input Pressed Left 5,5 inside clicks=2",
            "c focus Out",
            "a focus In(Mouse)",
        ]
    );
}

#[test]
fn press_elsewhere_keeps_focus() {
    let mut fixture = Fixture::new(Scene::default().focusable(&["c", "y"]));
    assert_eq!(fixture.log.take(), ["c focus In(Auto)"]);
    // Neither `x` nor `a` can receive the focus.
    fixture.move_to(5, 5);
    let reports = fixture.press();
    assert!(reports.iter().all(|report| !report.contains("focus")));
    fixture.release();
    // `b` is over `a`, and it has no ancestors that can receive the focus.
    fixture.move_to(30, 35);
    fixture.press();
    fixture.release();
    // `d` and `y` are disabled.
    fixture.move_to(10, 85);
    assert_eq!(fixture.press(), [""; 0]);
    assert_eq!(fixture.release(), [""; 0]);
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));
}

#[test]
fn press_during_grab_keeps_focus() {
    let scene = Scene::default()
        .focusable(&["a", "c"])
        .consuming("c", "input");
    let mut fixture = Fixture::new(scene);
    fixture.move_to(10, 60);
    fixture.press();
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));
    assert_eq!(fixture.grabber(), Some(fixture.id(".#0.c")));

    // The grabber receives the press of another button over `a`.
    fixture.move_to(5, 30);
    fixture.log.take();
    assert_eq!(
        fixture.input(ElementState::Pressed, MouseButton::Right),
        ["c input Pressed Right 5,-20 outside clicks=1"]
    );
    assert_eq!(fixture.focused().as_deref(), Some(".#0.c"));
}

#[test]
fn input_has_modifiers_of_window() {
    let mut fixture = Fixture::new(Scene::default());
    fixture.move_to(10, 60);
    let window = fixture.window;
    fixture
        .app
        .modifiers_changed(window, ModifiersState::SHIFT)
        .unwrap();
    assert_eq!(
        fixture.press(),
        ["c input Pressed Left 10,10 inside clicks=1 modifiers=ModifiersState(SHIFT)"]
    );
    fixture
        .app
        .modifiers_changed(window, ModifiersState::empty())
        .unwrap();
    assert_eq!(
        fixture.release(),
        ["c input Released Left 10,10 inside clicks=1"]
    );
}

// Shape of the mouse pointer.

#[test]
fn cursor_icon_is_default_without_widgets_that_ask_for_one() {
    let mut fixture = Fixture::new(Scene::default());
    let cursor_icon = |fixture: &Fixture| fixture.app.ui().cursor_icon(fixture.window);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Default);
    fixture.move_to(5, 5);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Default);
}

#[test]
fn cursor_icon_is_taken_from_first_widget_that_is_offered_the_move() {
    let scene = Scene::default()
        .with_cursor_icon("a", CursorIcon::Pointer)
        .with_cursor_icon("x", CursorIcon::Text);
    let mut fixture = Fixture::new(scene);
    let cursor_icon = |fixture: &Fixture| fixture.app.ui().cursor_icon(fixture.window);
    // `x` is in `a` and it's offered the event first.
    fixture.move_to(5, 5);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Text);
    // Only `a` is here.
    fixture.move_to(60, 5);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Pointer);
    // `b` is over `a` and `x`. It doesn't ask for a shape, so `x` under it does.
    fixture.move_to(25, 15);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Text);
    // `c` doesn't ask for a shape.
    fixture.move_to(5, 60);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Default);

    fixture.move_to(5, 5);
    fixture.leave_window();
    assert_eq!(cursor_icon(&fixture), CursorIcon::Default);
}

#[test]
fn widget_that_consumes_move_hides_cursor_icons_under_it() {
    let scene = Scene::default()
        .with_cursor_icon("a", CursorIcon::Pointer)
        .consuming("b", "move");
    let mut fixture = Fixture::new(scene);
    fixture.move_to(60, 5);
    assert_eq!(
        fixture.app.ui().cursor_icon(fixture.window),
        CursorIcon::Pointer
    );
    fixture.move_to(25, 15);
    assert_eq!(
        fixture.app.ui().cursor_icon(fixture.window),
        CursorIcon::Default
    );
}

#[test]
fn grabber_keeps_cursor_icon_while_pointer_is_outside() {
    let scene = Scene::default()
        .with_cursor_icon("a", CursorIcon::Pointer)
        .with_cursor_icon("c", CursorIcon::Text)
        .consuming("a", "input");
    let mut fixture = Fixture::new(scene);
    let cursor_icon = |fixture: &Fixture| fixture.app.ui().cursor_icon(fixture.window);
    fixture.move_to(60, 5);
    fixture.press();
    fixture.move_to(5, 60);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Pointer);
    // The shape is brought up to date by the next movement after the grab ends.
    fixture.input(ElementState::Released, MouseButton::Left);
    fixture.move_to(6, 60);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Text);
}

#[test]
fn cursor_icon_follows_widget_and_is_default_when_it_is_removed() {
    let scene = Scene::default().with_cursor_icon("c", CursorIcon::Text);
    let mut fixture = Fixture::new(scene.clone());
    let cursor_icon = |fixture: &Fixture| fixture.app.ui().cursor_icon(fixture.window);
    fixture.move_to(5, 60);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Text);

    // The widget asks for another shape: no movement is needed.
    let set_scene = |fixture: &mut Fixture, scene: Scene| {
        let (tree, system) = fixture.app.ui_and_system_mut();
        let root = tree.root();
        *tree
            .widget_mut(root)
            .unwrap()
            .downcast_mut::<Scene>()
            .unwrap() = scene;
        tree.expand(system, root).unwrap();
        fixture.app.process_events().unwrap();
    };
    let mut changed = scene.clone();
    changed.cursor_icons = vec![("c", CursorIcon::Wait)];
    set_scene(&mut fixture, changed);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Wait);

    let mut without_c = scene;
    without_c.without_c = true;
    set_scene(&mut fixture, without_c);
    assert_eq!(cursor_icon(&fixture), CursorIcon::Default);
}
