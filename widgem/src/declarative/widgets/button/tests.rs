use {
    super::*,
    crate::declarative::{
        app::App,
        event::event_queue,
        key::{Key, KeyPath},
        style::PseudoClasses,
        test_widgets::{log_events, log_renders, render_standalone},
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetBox, WidgetCommon, WidgetFlags, update_field},
    },
};

/// Renders a button (wrapped in a `Wrapper` if `wrapped` is set)
/// and counts how many times it was triggered.
#[derive(Debug, Clone, Default)]
struct Host {
    wrapped: bool,
    ignore_button: bool,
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
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        if self.wrapped {
            return Ok(Wrapper::default()
                .on_triggered(ctx, Self::button_triggered)
                .arc());
        }
        let mut button = Button::new("OK").with_icon("ok.png");
        if !self.ignore_button {
            button = button.on_triggered(ctx, Self::button_triggered);
        }
        Ok(button.arc())
    }
}

impl Widget for Host {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            wrapped,
            ignore_button,
            triggered_count: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.wrapped, wrapped);
        flags |= update_field(&mut self.ignore_button, ignore_button);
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
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Button::new("wrapped")
            .on_triggered(ctx, Self::forward_triggered())
            .arc())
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
        .widget_at::<Host>(&path("/"))
        .unwrap()
        .triggered_count
}

fn mouse(button: MouseButton, action: Action) -> MouseInput {
    MouseInput::new(button, action)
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
    assert!(button.visible());
}

#[test]
fn builders() {
    let button = Button::new("OK")
        .with_icon("ok.png")
        .with_auto_repeat(true)
        .with_visible(false);
    assert_eq!(button.icon(), Some("ok.png"));
    assert!(button.auto_repeat());
    assert!(!button.visible());
}

#[test]
fn is_not_atomic() {
    assert!(!Button::new("OK").flags().contains(WidgetFlags::atomic));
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
        .with_icon("ok.png")
        .with_auto_repeat(true)
        .with_visible(false);
    assert!(
        button
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(button.icon(), Some("ok.png"));
    assert!(button.auto_repeat());
    assert!(!button.visible());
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
    assert!(button.visible());
}

#[test]
fn update_reports_each_property() {
    let mut button = Button::new("OK");
    assert!(
        !button
            .update(&Button::new("OK"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon("b").with_auto_repeat(true))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update(&Button::new("OK").with_icon("b").with_visible(false))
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
    let copy = Button::new("OK").with_icon("ok.png").clone_box();
    let copy = copy.downcast_ref::<Button>().unwrap();
    assert_eq!(copy.text(), "OK");
    assert_eq!(copy.icon(), Some("ok.png"));
}

// Rendered widgets.

#[test]
fn renders_layout_with_text() {
    let rendered = render_standalone(&Button::new("OK")).unwrap();
    let layout = rendered.downcast_ref::<Layout>().unwrap();
    assert_eq!(layout.direction(), Direction::Row);
    let children = layout.children().unwrap();
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("text")]);
    let text = children.get(&Key::from("text")).unwrap();
    assert_eq!(text.downcast_ref::<Text>().unwrap().text(), "OK");
    assert_eq!(
        layout.mouse_events().unwrap().mouse_input.receiver_count(),
        1
    );
    assert_eq!(
        layout.key_events().unwrap().keyboard_input.receiver_count(),
        1
    );
}

#[test]
fn renders_icon_before_text() {
    let rendered = render_standalone(&Button::new("OK").with_icon("ok.png")).unwrap();
    let children = rendered.children().unwrap();
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("icon"), &Key::from("text")]
    );
    let icon = children.get(&Key::from("icon")).unwrap();
    assert_eq!(icon.downcast_ref::<Image>().unwrap().source(), "ok.png");
}

#[test]
fn invisible_button_renders_empty_layout_without_handlers() {
    let button = Button::new("OK").with_icon("ok.png").with_visible(false);
    let rendered = render_standalone(&button).unwrap();
    let layout = rendered.downcast_ref::<Layout>().unwrap();
    assert!(layout.children().unwrap().is_empty());
    assert_eq!(
        layout.mouse_events().unwrap().mouse_input.receiver_count(),
        0
    );
    assert_eq!(
        layout.key_events().unwrap().keyboard_input.receiver_count(),
        0
    );
}

#[test]
fn tree_shape() {
    let app = App::new(Host::default()).unwrap();
    assert_eq!(
        app.tree().dump(),
        concat!(
            "/ Host { wrapped: false, ignore_button: false, triggered_count: 0, common: WidgetCommon }\n",
            "/@ Button { text: \"OK\", icon: Specified(Some(\"ok.png\")), ",
            "auto_repeat: Unspecified(false), visible: Unspecified(true), ",
            "triggered: EventEmitter { receivers: 1 }, style: StyleProperties, is_active: false, common: WidgetCommon }\n",
            "/@@ Layout { direction: Specified(Row), padding: Unspecified(0), children: {",
            "\"icon\": Image { source: \"ok.png\", mouse_events: [], style: StyleProperties, common: WidgetCommon }, ",
            "\"text\": Text { text: \"OK\", mouse_events: [], style: StyleProperties, common: WidgetCommon }}, ",
            "mouse_events: [mouse_input], key_events: [keyboard_input], style: StyleProperties, common: WidgetCommon }\n",
            "/@@.icon Image { source: \"ok.png\", mouse_events: [], style: StyleProperties, common: WidgetCommon }\n",
            "/@@.text Text { text: \"OK\", mouse_events: [], style: StyleProperties, common: WidgetCommon }\n",
        )
    );
}

// Triggering.

#[test]
fn left_mouse_button_press_triggers() {
    let mut app = App::new(Host::default()).unwrap();
    let (host, button) = (id(&app, "/"), id(&app, "/@"));
    let events = log_events(app.tree_mut());
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(events.take(), [button, host]);
    assert_eq!(triggered_count(&app), 1);

    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn space_key_press_triggers() {
    let mut app = App::new(Host::default()).unwrap();
    app.keyboard_input(&path("/@@"), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn other_mouse_input_does_not_trigger() {
    let mut app = App::new(Host::default()).unwrap();
    let button = id(&app, "/@");
    let events = log_events(app.tree_mut());
    for input in [
        mouse(MouseButton::Left, Action::Up),
        mouse(MouseButton::Right, Action::Down),
        mouse(MouseButton::Right, Action::Up),
        mouse(MouseButton::Middle, Action::Down),
    ] {
        app.mouse_input(&path("/@@"), input).unwrap();
        // The button receives the input and ignores it.
        assert_eq!(events.take(), [button]);
    }
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn other_keyboard_input_does_not_trigger() {
    let mut app = App::new(Host::default()).unwrap();
    for input in [
        key(KeyCode::Space, Action::Up),
        key(KeyCode::Enter, Action::Down),
        key(KeyCode::Char(' '), Action::Down),
        key(KeyCode::Char('a'), Action::Down),
        key(KeyCode::Backspace, Action::Down),
    ] {
        app.keyboard_input(&path("/@@"), input).unwrap();
    }
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn children_do_not_take_button_input() {
    // There is no event bubbling: input must be sent to the layout of the button.
    let mut app = App::new(Host::default()).unwrap();
    let events = log_events(app.tree_mut());
    app.mouse_input(&path("/@@.text"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    app.mouse_input(&path("/@@.icon"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(events.take(), []);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn triggering_without_handler_does_nothing() {
    let host = Host {
        ignore_button: true,
        ..Host::default()
    };
    let mut app = App::new(host).unwrap();
    let button = id(&app, "/@");
    let events = log_events(app.tree_mut());
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(events.take(), [button]);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn triggering_renders_button_and_handler_widget_only() {
    let mut app = App::new(Host::default()).unwrap();
    let (host, button) = (id(&app, "/"), id(&app, "/@"));
    let layout = id(&app, "/@@");
    let renders = log_renders(app.tree_mut());
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    // Neither render changes anything, so the layout is kept as is.
    assert_eq!(renders.take(), [host, button]);
    assert_eq!(id(&app, "/@@"), layout);
    assert_eq!(app.tree().len(), 5);
}

#[test]
fn wrapper_forwards_triggered() {
    let host = Host {
        wrapped: true,
        ..Host::default()
    };
    let mut app = App::new(host).unwrap();
    let (host, wrapper, button) = (id(&app, "/"), id(&app, "/@"), id(&app, "/@@"));
    assert_eq!(
        app.tree().widget_at::<Button>(&path("/@@")).unwrap().text(),
        "wrapped"
    );
    let events = log_events(app.tree_mut());

    app.mouse_input(&path("/@@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(events.take(), [button, wrapper, host]);
    assert_eq!(triggered_count(&app), 1);

    app.keyboard_input(&path("/@@@"), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert_eq!(events.take(), [button, wrapper, host]);
    assert_eq!(triggered_count(&app), 2);
}

// Style.

fn is_button_active(app: &App) -> bool {
    app.tree()
        .widget_at::<Button>(&path("/@"))
        .unwrap()
        .pseudoclasses()
        .contains(PseudoClasses::ACTIVE)
}

#[test]
fn style_builders() {
    let button = Button::new("OK")
        .with_class("primary")
        .with_style("color: #ff0000");
    let properties = button.style_properties().unwrap();
    assert!(properties.has_class("primary"));
    assert_eq!(properties.inline(), "color: #ff0000");
    assert_eq!(button.tag(), "Button");
}

#[test]
fn is_active_while_left_mouse_button_is_held() {
    let mut app = App::new(Host::default()).unwrap();
    assert!(!is_button_active(&app));
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert!(is_button_active(&app));
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Up))
        .unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn is_active_while_space_key_is_held() {
    let mut app = App::new(Host::default()).unwrap();
    app.keyboard_input(&path("/@@"), key(KeyCode::Space, Action::Down))
        .unwrap();
    assert!(is_button_active(&app));
    app.keyboard_input(&path("/@@"), key(KeyCode::Space, Action::Up))
        .unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn other_input_does_not_change_active_state() {
    let mut app = App::new(Host::default()).unwrap();
    app.mouse_input(&path("/@@"), mouse(MouseButton::Right, Action::Down))
        .unwrap();
    app.keyboard_input(&path("/@@"), key(KeyCode::Enter, Action::Down))
        .unwrap();
    assert!(!is_button_active(&app));

    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    app.mouse_input(&path("/@@"), mouse(MouseButton::Right, Action::Up))
        .unwrap();
    app.keyboard_input(&path("/@@"), key(KeyCode::Enter, Action::Up))
        .unwrap();
    assert!(is_button_active(&app));
}

#[test]
fn active_state_survives_rendering_of_parent() {
    let mut app = App::new(Host::default()).unwrap();
    // Triggering the button makes the host handle the event and render the button again.
    app.mouse_input(&path("/@@"), mouse(MouseButton::Left, Action::Down))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
    assert!(is_button_active(&app));
}
