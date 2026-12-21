use {
    super::*,
    crate::{
        declarative::{
            app::App,
            event::event_queue,
            key::{Key, KeyPath},
            style::{
                PseudoClasses, WidgetWithStyle,
                declaration::{Property as CssProperty, Value},
            },
            test_widgets::{
                click_at, log_events, log_renders, mouse_button, move_mouse_to, render_standalone,
                rendered_children, test_app, test_pixmap, window_of,
            },
            tree::WidgetId,
            widget::{TypeMismatch, UpdateFlags, WidgetBox, WidgetCommon, update_field},
            widgets::Window,
        },
        types::{Point, PpxSuffix},
    },
    std::sync::LazyLock,
    winit::event::DeviceId,
};

/// Path of the button rendered by `Host`.
const BUTTON: &str = ".0.button";
/// Path of the layout of the button rendered by `Host`.
const LAYOUT: &str = ".0.button.0";

/// An icon. All calls return clones of the same pixmap.
fn ok_icon() -> Pixmap {
    static ICON: LazyLock<Pixmap> = LazyLock::new(test_pixmap);
    ICON.clone()
}

/// Renders a window with a button (wrapped in a `Wrapper` if `wrapped` is set)
/// and counts how many times it was triggered.
#[derive(Debug, Clone, Default)]
struct Host {
    wrapped: bool,
    ignore_button: bool,
    trigger_on_press: bool,
    mouse_leave_insensitive: bool,
    disabled: bool,
    triggered_count: u32,
    common: WidgetCommon,
}

impl Host {
    fn button_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.triggered_count += 1;
        Ok(())
    }
}

impl Render for Host {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let window = Window::new("test");
        if self.wrapped {
            let wrapper = Wrapper::default().on_triggered(ctx, Self::button_triggered);
            return Ok(window.with_child("button", wrapper.arc())?.arc().into());
        }
        let mut button = Button::new("OK")
            .with_icon(ok_icon())
            .with_enabled(!self.disabled);
        if self.trigger_on_press {
            button = button.with_trigger_on_press(true);
        }
        if self.mouse_leave_insensitive {
            button = button.with_mouse_leave_sensitive(false);
        }
        if !self.ignore_button {
            button = button.on_triggered(ctx, Self::button_triggered);
        }
        Ok(window.with_child("button", button.arc())?.arc().into())
    }
}

impl Widget for Host {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            wrapped,
            ignore_button,
            trigger_on_press,
            mouse_leave_insensitive,
            disabled,
            triggered_count: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.wrapped, wrapped);
        flags |= update_field(&mut self.ignore_button, ignore_button);
        flags |= update_field(&mut self.trigger_on_press, trigger_on_press);
        flags |= update_field(&mut self.mouse_leave_insensitive, mouse_leave_insensitive);
        flags |= update_field(&mut self.disabled, disabled);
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

/// Renders a button and passes its `triggered` event on as its own.
#[derive(Debug, Clone, Default, Widget)]
struct Wrapper {
    triggered: EventEmitter<()>,
    common: WidgetCommon,
}

impl Render for Wrapper {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Button::new("wrapped")
            .on_triggered(ctx, Self::forward_triggered())
            .arc()
            .into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.tree().find(&path(at)).unwrap()
}

fn triggered_count(app: &App) -> u32 {
    app.tree()
        .widget_at::<Host>(&path("root"))
        .unwrap()
        .triggered_count
}

/// Moves the mouse pointer to the centre of the button.
fn move_to_button(app: &mut App) {
    move_mouse_to(app, &path(BUTTON));
}

/// Moves the mouse pointer to a position that is not over any widget.
fn move_out(app: &mut App) {
    let window = window_of(app, &path(BUTTON));
    let pos = Point::new((-10).ppx(), (-10).ppx());
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn mouse(app: &mut App, state: ElementState, button: MouseButton) {
    mouse_button(app, &path(BUTTON), state, button);
}

fn press(app: &mut App) {
    mouse(app, ElementState::Pressed, MouseButton::Left);
}

fn release(app: &mut App) {
    mouse(app, ElementState::Released, MouseButton::Left);
}

fn is_hovered(app: &App, at: &str) -> bool {
    app.tree().is_hovered(id(app, at)).unwrap()
}

fn grabber(app: &App) -> Option<WidgetId> {
    app.tree().mouse_grabber(window_of(app, &path(BUTTON)))
}

fn key(key: KeyCode, action: Action) -> KeyboardInput {
    KeyboardInput::new(key, action)
}

// Properties.

#[test]
fn new_uses_defaults() {
    let button = Button::new("OK");
    assert_eq!(button.text(), "OK");
    assert_eq!(button.icon(), None);
    assert!(!button.auto_repeat());
    assert!(!button.trigger_on_press());
    assert!(button.mouse_leave_sensitive());
}

#[test]
fn builders() {
    let button = Button::new("OK")
        .with_icon(ok_icon())
        .with_auto_repeat(true)
        .with_trigger_on_press(true)
        .with_mouse_leave_sensitive(false);
    assert_eq!(button.icon(), Some(&ok_icon()));
    assert!(button.auto_repeat());
    assert!(button.trigger_on_press());
    assert!(!button.mouse_leave_sensitive());
}

#[test]
fn update_overwrites_text() {
    let mut button = Button::new("old");
    assert!(
        button
            .update(&Button::new("new"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(button.text(), "new");
}

#[test]
fn update_takes_specified_properties_and_resets_them_later() {
    let mut button = Button::new("OK");
    let new = Button::new("OK")
        .with_icon(ok_icon())
        .with_auto_repeat(true);
    assert!(
        button
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(button.icon(), Some(&ok_icon()));
    assert!(button.auto_repeat());
    assert!(
        !button
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );

    assert!(
        button
            .update(&Button::new("OK"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(button.icon(), None);
    assert!(!button.auto_repeat());
}

#[test]
fn update_reports_each_property() {
    let mut button = Button::new("OK");
    let b = test_pixmap();
    assert!(
        !button
            .update(&Button::new("OK"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon(test_pixmap()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon(b.clone()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(
                &Button::new("OK")
                    .with_icon(b.clone())
                    .with_auto_repeat(true)
            )
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn update_rejects_other_type() {
    let mut button = Button::new("OK");
    assert_eq!(button.update(&Text::new("OK")), Err(TypeMismatch));
    assert_eq!(button.text(), "OK");
}

#[test]
fn update_replaces_handlers_without_modification() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut button = Button::new("OK");
    let new = Button::new("OK").on_triggered(&ctx, Host::button_triggered);
    assert!(
        !button
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    button.triggered.emit(());
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    assert!(
        !button
            .update(&Button::new("OK"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    button.triggered.emit(());
    assert!(queue.is_empty());
}

#[test]
fn clone_box() {
    let copy = Button::new("OK").with_icon(ok_icon()).clone_box();
    let copy = copy.downcast_ref::<Button>().unwrap();
    assert_eq!(copy.text(), "OK");
    assert_eq!(copy.icon(), Some(&ok_icon()));
}

// Rendered widgets.

#[test]
fn renders_layout_with_text() {
    let rendered = render_standalone(&Button::new("OK")).unwrap();
    let layout = rendered.downcast_ref::<Layout>().unwrap();
    let declarations = layout.style().declarations();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].property, CssProperty::GridAutoFlow);
    assert_eq!(
        declarations[0].value,
        Value::GridAutoFlow(GridAutoFlow::Column)
    );
    let children = rendered_children(layout);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("text")]);
    let text = children.get(&Key::from("text")).unwrap();
    assert_eq!(text.downcast_ref::<Text>().unwrap().text(), "OK");
    assert_eq!(
        layout
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
    assert_eq!(
        layout
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        1
    );
}

#[test]
fn renders_icon_before_text() {
    let rendered = render_standalone(&Button::new("OK").with_icon(ok_icon())).unwrap();
    let children = rendered_children(&*rendered);
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("icon"), &Key::from("text")]
    );
    let icon = children.get(&Key::from("icon")).unwrap();
    assert_eq!(icon.downcast_ref::<Image>().unwrap().pixmap(), &ok_icon());
}

#[test]
fn tree_shape() {
    let app = test_app(Host::default()).unwrap();
    let dump = app.tree().dump();
    let button_lines: Vec<&str> = dump
        .lines()
        .filter(|line| line.starts_with(BUTTON))
        .collect();
    assert_eq!(
        button_lines,
        [
            concat!(
                ".0.button Button { text: \"OK\", icon: Specified(Some(Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }))), ",
                "auto_repeat: Unspecified(false), trigger_on_press: Unspecified(false), ",
                "mouse_leave_sensitive: Unspecified(true), ",
                "triggered: EventEmitter { receivers: 1 }, mouse_events: [], style: Style, is_active: false, ",
                "is_pressed_by_mouse: false, was_pressed_but_moved_out: false, common: WidgetCommon }",
            ),
            concat!(
                ".0.button.0 Layout { children: {",
                "\"icon\": Image { pixmap: Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }), mouse_events: [], style: Style, common: WidgetCommon }, ",
                "\"text\": Text { text: \"OK\", mouse_events: [], style: Style, common: WidgetCommon }}, ",
                "mouse_events: [], key_events: [keyboard_input], style: Style, common: WidgetCommon }",
            ),
            ".0.button.0.icon Image { pixmap: Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }), mouse_events: [], style: Style, common: WidgetCommon }",
            ".0.button.0.text Text { text: \"OK\", mouse_events: [], style: Style, common: WidgetCommon }",
        ]
    );
}

// Triggering.

#[test]
fn left_mouse_button_release_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    let (host, button) = (id(&app, "root"), id(&app, BUTTON));
    let events = log_events(app.tree_mut());
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(triggered_count(&app), 0);
    assert_eq!(grabber(&app), Some(button));
    release(&mut app);
    // Only the handler of `triggered` is called through the event queue.
    assert_eq!(events.take(), [host]);
    assert_eq!(triggered_count(&app), 1);
    assert_eq!(grabber(&app), None);

    click_at(&mut app, &path(BUTTON));
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn trigger_on_press_triggers_when_pressed() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(triggered_count(&app), 1);
    release(&mut app);
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn release_outside_does_not_trigger() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    assert!(is_button_active(&app));
    // The button grabs the mouse, so it knows that the pointer has left it.
    move_out(&mut app);
    assert!(!is_button_active(&app));
    assert!(is_hovered(&app, BUTTON));
    release(&mut app);
    assert_eq!(triggered_count(&app), 0);
    assert!(!is_button_active(&app));
    // The grab has ended.
    assert!(!is_hovered(&app, BUTTON));
}

#[test]
fn returning_while_pressed_presses_again() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(triggered_count(&app), 1);
    move_out(&mut app);
    assert!(!is_button_active(&app));
    move_to_button(&mut app);
    assert!(is_button_active(&app));
    // Pressing the button again this way doesn't trigger it.
    assert_eq!(triggered_count(&app), 1);
    move_out(&mut app);
    assert!(!is_button_active(&app));
    move_to_button(&mut app);
    release(&mut app);
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn returning_and_releasing_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    move_out(&mut app);
    move_to_button(&mut app);
    release(&mut app);
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn mouse_leave_insensitive_button_stays_pressed_outside() {
    let host = Host {
        mouse_leave_insensitive: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    move_out(&mut app);
    assert!(is_button_active(&app));
    release(&mut app);
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn space_key_press_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    app.keyboard_input(&path(LAYOUT), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn other_mouse_buttons_do_not_trigger() {
    let mut app = test_app(Host::default()).unwrap();
    let button = id(&app, BUTTON);
    move_to_button(&mut app);
    for other in [MouseButton::Right, MouseButton::Middle] {
        mouse(&mut app, ElementState::Pressed, other);
        // The button consumes the input and ignores it.
        assert_eq!(grabber(&app), Some(button));
        assert!(!is_button_active(&app));
        mouse(&mut app, ElementState::Released, other);
        assert_eq!(grabber(&app), None);
    }
    // A release without a press.
    release(&mut app);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn other_keyboard_input_does_not_trigger() {
    let mut app = test_app(Host::default()).unwrap();
    for input in [
        key(KeyCode::Space, Action::Up),
        key(KeyCode::Enter, Action::Down),
        key(KeyCode::Char(' '), Action::Down),
        key(KeyCode::Char('a'), Action::Down),
        key(KeyCode::Backspace, Action::Down),
    ] {
        app.keyboard_input(&path(LAYOUT), input).unwrap();
    }
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn input_over_children_reaches_button() {
    // The children of the button don't consume the events.
    let mut app = test_app(Host::default()).unwrap();
    click_at(&mut app, &path(".0.button.0.icon"));
    assert_eq!(triggered_count(&app), 1);
    click_at(&mut app, &path(LAYOUT));
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn disabled_button_ignores_mouse() {
    let host = Host {
        disabled: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    move_to_button(&mut app);
    assert!(!is_hovered(&app, BUTTON));
    press(&mut app);
    assert!(!is_button_active(&app));
    assert_eq!(grabber(&app), None);
    release(&mut app);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn triggering_without_handler_does_nothing() {
    let host = Host {
        ignore_button: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    let events = log_events(app.tree_mut());
    click_at(&mut app, &path(BUTTON));
    assert_eq!(events.take(), []);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn triggering_keeps_widgets() {
    let mut app = test_app(Host::default()).unwrap();
    let (host, layout) = (id(&app, "root"), id(&app, LAYOUT));
    let len = app.tree().len();
    move_to_button(&mut app);
    press(&mut app);
    let renders = log_renders(app.tree_mut());
    release(&mut app);
    // The host handles `triggered`. Neither render changes anything
    // below the layout of the button.
    assert!(renders.take().contains(&host));
    assert_eq!(id(&app, LAYOUT), layout);
    assert_eq!(app.tree().len(), len);
}

#[test]
fn wrapper_forwards_triggered() {
    let host = Host {
        wrapped: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    let (host, wrapper, button) = (id(&app, "root"), id(&app, BUTTON), id(&app, ".0.button.0"));
    assert_eq!(
        app.tree()
            .widget_at::<Button>(&path(".0.button.0"))
            .unwrap()
            .text(),
        "wrapped"
    );
    let events = log_events(app.tree_mut());

    click_at(&mut app, &path(".0.button.0"));
    assert_eq!(events.take(), [wrapper, host]);
    assert_eq!(triggered_count(&app), 1);

    app.keyboard_input(&path(".0.button.0.0"), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert_eq!(events.take(), [button, wrapper, host]);
    assert_eq!(triggered_count(&app), 2);
}

// Style.

fn is_button_active(app: &App) -> bool {
    app.tree()
        .widget_at::<Button>(&path(BUTTON))
        .unwrap()
        .pseudoclasses()
        .contains(PseudoClasses::ACTIVE)
}

#[test]
fn style_builders() {
    let button = Button::new("OK")
        .with_class("primary")
        .with_style("color: #ff0000");
    let properties = button.as_widget_with_style().unwrap().style();
    assert!(properties.has_class("primary"));
    assert_eq!(properties.inline(), "color: #ff0000");
    assert_eq!(button.tag(), "Button");
}

#[test]
fn is_hovered_while_pointer_is_over_it() {
    let mut app = test_app(Host::default()).unwrap();
    assert!(!is_hovered(&app, BUTTON));
    move_to_button(&mut app);
    assert!(is_hovered(&app, BUTTON));
    // The button consumes the movement, so the pointer doesn't enter the window.
    assert!(!is_hovered(&app, ".0"));
    // The children of the button are entered first.
    assert!(is_hovered(&app, LAYOUT));
    move_out(&mut app);
    assert!(!is_hovered(&app, BUTTON));
    assert!(!is_hovered(&app, LAYOUT));

    move_to_button(&mut app);
    let window = window_of(&app, &path(BUTTON));
    app.cursor_left(window).unwrap();
    assert!(!is_hovered(&app, BUTTON));
}

#[test]
fn is_active_while_left_mouse_button_is_held() {
    let mut app = test_app(Host::default()).unwrap();
    assert!(!is_button_active(&app));
    move_to_button(&mut app);
    press(&mut app);
    assert!(is_button_active(&app));
    release(&mut app);
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn is_active_while_space_key_is_held() {
    let mut app = test_app(Host::default()).unwrap();
    app.keyboard_input(&path(LAYOUT), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert!(is_button_active(&app));
    app.keyboard_input(&path(LAYOUT), key(KeyCode::Space, Action::Up))
        .unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn other_input_does_not_change_active_state() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Right);
    app.keyboard_input(&path(LAYOUT), key(KeyCode::Enter, Action::Down))
        .unwrap();
    assert!(!is_button_active(&app));

    press(&mut app);
    mouse(&mut app, ElementState::Released, MouseButton::Right);
    app.keyboard_input(&path(LAYOUT), key(KeyCode::Enter, Action::Up))
        .unwrap();
    assert!(is_button_active(&app));
}

#[test]
fn active_state_survives_rendering_of_parent() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    // Triggering the button makes the host handle the event and render the button again.
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(triggered_count(&app), 1);
    assert!(is_button_active(&app));
}
