use {
    super::*,
    crate::{
        app::App,
        event::event_queue,
        input::FocusReason,
        key::{Key, KeyPath},
        style::{PseudoClasses, ResourceOrigin, StyleSheet, Theme, WidgetWithStyle},
        system::{DEFAULT_AUTO_REPEAT_DELAY, DEFAULT_AUTO_REPEAT_INTERVAL},
        test_widgets::{
            KeyCode, UpdateForTests, accessibility_changes, accessibility_tree, advance_time,
            built_children, click_at, key_input, log_builds, log_events, mouse_button,
            move_mouse_to, test_app, test_app_builder, test_pixmap, window_of,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix},
        widget::{TypeMismatch, UpdateFlags, WidgetBox, WidgetCommon, update_field},
        widgets::Window,
    },
    derive_more::Debug,
    std::{
        sync::{Arc, LazyLock},
        time::Duration,
    },
    tracing_test::traced_test,
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard,
    },
};

/// Path of the button built by `Host`.
const BUTTON: &str = ".#0.button";
/// Path of the icon of the button built by `Host`.
const ICON: &str = ".#0.button.icon";
/// Path of the text of the button built by `Host`.
const TEXT: &str = ".#0.button.text";

/// An icon. All calls return clones of the same pixmap.
fn ok_icon() -> Pixmap {
    static PIXMAP: LazyLock<Pixmap> = LazyLock::new(test_pixmap);
    PIXMAP.clone()
}

/// Builds a window with a button (wrapped in a `Wrapper` if `wrapped` is set)
/// and counts how many times it was triggered.
#[derive(Debug, Clone, Default)]
struct Host {
    wrapped: bool,
    ignore_button: bool,
    trigger_on_press: bool,
    mouse_leave_insensitive: bool,
    auto_repeat: bool,
    disabled: bool,
    triggered_count: u32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn button_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.triggered_count += 1;
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let window = Window::new("test");
        if self.wrapped {
            let wrapper = Wrapper::default().on_triggered(ctx, Self::button_triggered);
            return Ok(window
                .with_child(wrapper.with_key("button").arc())?
                .arc()
                .into());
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
        if self.auto_repeat {
            button = button.with_auto_repeat(true);
        }
        if !self.ignore_button {
            button = button.on_triggered(ctx, Self::button_triggered);
        }
        Ok(window
            .with_child(button.with_key("button").arc())?
            .arc()
            .into())
    }
}

impl Widget for Host {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            wrapped,
            ignore_button,
            trigger_on_press,
            mouse_leave_insensitive,
            auto_repeat,
            disabled,
            triggered_count: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.wrapped, wrapped);
        flags |= update_field(&mut self.ignore_button, ignore_button);
        flags |= update_field(&mut self.trigger_on_press, trigger_on_press);
        flags |= update_field(&mut self.mouse_leave_insensitive, mouse_leave_insensitive);
        flags |= update_field(&mut self.auto_repeat, auto_repeat);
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

/// Builds a button and passes its `triggered` event on as its own.
#[derive(Debug, Clone, Default, Widget)]
struct Wrapper {
    #[debug(skip)]
    triggered: EventEmitter<()>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Wrapper {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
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
    app.ui().find(&path(at)).unwrap()
}

fn triggered_count(app: &App) -> u32 {
    app.ui()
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
    app.ui().is_hovered(id(app, at)).unwrap()
}

fn grabber(app: &App) -> Option<WidgetId> {
    app.ui().mouse_grabber(window_of(app, &path(BUTTON)))
}

fn key(key: KeyCode, action: ElementState) -> KeyboardInput {
    key_input(key, action)
}

// Properties.

#[test]
fn new_uses_defaults() {
    let button = Button::new("OK");
    assert_eq!(button.text(), "OK");
    assert!(button.is_text_visible());
    assert_eq!(button.icon(), None);
    assert!(!button.auto_repeat());
    assert!(!button.trigger_on_press());
    assert!(button.is_mouse_leave_sensitive());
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
    assert!(!button.is_mouse_leave_sensitive());
}

#[test]
fn update_overwrites_text() {
    let mut button = Button::new("old");
    assert!(
        button
            .update_for_tests(&Button::new("new"))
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
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(button.icon(), Some(&ok_icon()));
    assert!(button.auto_repeat());
    assert!(
        !button
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );

    assert!(
        button
            .update_for_tests(&Button::new("OK"))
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
            .update_for_tests(&Button::new("OK"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update_for_tests(&Button::new("OK").with_icon(test_pixmap()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update_for_tests(&Button::new("OK").with_icon(b.clone()))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        button
            .update_for_tests(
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
    assert_eq!(
        button.update_for_tests(&Text::new().with_text("OK")),
        Err(TypeMismatch)
    );
    assert_eq!(button.text(), "OK");
}

#[test]
fn update_replaces_handlers_without_modification() {
    let (sender, queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut button = Button::new("OK");
    let new = Button::new("OK").on_triggered(&ctx, Host::button_triggered);
    assert!(
        !button
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    button.triggered.emit(());
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    assert!(
        !button
            .update_for_tests(&Button::new("OK"))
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

// Built widgets.

#[test]
fn builds_text_and_icon_without_pixmap() {
    let children = built_children(&Button::new("OK"));
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("icon"), &Key::from("text")]
    );
    // The icon can be specified by the stylesheet.
    let icon = children.get(&Key::from("icon")).unwrap();
    assert_eq!(icon.downcast_ref::<Image>().unwrap().pixmap(), None);
    let text = children.get(&Key::from("text")).unwrap();
    assert_eq!(text.downcast_ref::<Text>().unwrap().text(), "OK");
    // The appearance comes from the theme.
    let style = text.as_widget_with_style().unwrap().as_ref();
    assert!(style.declarations().is_empty());
}

#[test]
fn builds_icon_before_text() {
    let children = built_children(&Button::new("OK").with_icon(ok_icon()));
    assert_eq!(
        children.keys().collect::<Vec<_>>(),
        [&Key::from("icon"), &Key::from("text")]
    );
    let icon = children.get(&Key::from("icon")).unwrap();
    assert_eq!(
        icon.downcast_ref::<Image>().unwrap().pixmap(),
        Some(&ok_icon())
    );
    for (_key, child) in children.iter() {
        let style = child.as_widget_with_style().unwrap().as_ref();
        assert!(style.declarations().is_empty());
    }
}

#[test]
fn hidden_text_is_not_built() {
    let button = Button::new("OK").with_text_visible(false);
    assert_eq!(button.text(), "OK");
    let children = built_children(&button);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("icon")]);
}

/// Returns the size of a button without a text and without a pixmap.
fn size_without_text(css: &str) -> (i32, i32) {
    let button = Button::new("OK").with_text_visible(false).with_class("a");
    let icon = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="6"/>"#;
    let origin = ResourceOrigin::bundle([("icon.svg", &icon[..])]);
    let window = Window::new("window").with_child(button.with_key("button").arc());
    let app = test_app_builder(window.unwrap())
        .with_theme(Theme::empty())
        .with_style_sheet(Arc::new(
            StyleSheet::parse(css).unwrap().with_origin(origin),
        ))
        .build()
        .unwrap();
    let size = app
        .ui()
        .geometry(id(&app, ".button"))
        .unwrap()
        .unwrap()
        .size;
    (size.x().to_i32(), size.y().to_i32())
}

#[test]
fn icon_is_specified_by_stylesheet() {
    assert_eq!(size_without_text("Button { padding: 1px }"), (2, 2));
    assert_eq!(
        size_without_text("Button { padding: 1px } .a Image { content: url('icon.svg') }"),
        (6, 8)
    );
}

#[test]
fn tree_shape() {
    let app = test_app(Host::default()).unwrap();
    let dump = app.ui().dump();
    let button_lines: Vec<&str> = dump
        .lines()
        .filter(|line| line.starts_with(BUTTON))
        .collect();
    assert_eq!(
        button_lines,
        [
            concat!(
                ".#0.button Button { text: Specified(\"OK\"), is_text_visible: Unspecified(true), ",
                "icon: Specified(Some(Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }))), ",
                "auto_repeat: Unspecified(false), trigger_on_press: Unspecified(false), ",
                "is_mouse_leave_sensitive: Unspecified(true), ",
                "is_active: false, press: PressState { is_pressed: false, is_pressed_by_key: false, ",
                "was_pressed_but_moved_out: false }, ",
                "repeat_timer: None, .. }",
            ),
            ".#0.button.icon Image { pixmap: Specified(Some(Pixmap(Pixmap { data: \"...\", width: 1, height: 1 }))), is_prescaled: Unspecified(false), .. }",
            ".#0.button.text Text { text: Specified(\"OK\"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }",
        ]
    );
}

// Triggering.

#[test]
fn left_mouse_button_release_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    let (host, button) = (id(&app, "root"), id(&app, BUTTON));
    let events = log_events(app.ui_mut());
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
fn space_key_release_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    assert_eq!(triggered_count(&app), 0);
    // The events repeated by the OS while the key is held down are ignored.
    let repeat = key(KeyCode::Space, ElementState::Pressed).with_repeat(true);
    assert!(app.keyboard_input(&path(BUTTON), repeat).unwrap());
    assert_eq!(triggered_count(&app), 0);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn space_key_is_recognized_by_physical_key() {
    let mut app = test_app(Host::default()).unwrap();
    for state in [ElementState::Pressed, ElementState::Released] {
        let input = key(KeyCode::Char('x'), state).with_physical_key(keyboard::KeyCode::Space);
        assert!(app.keyboard_input(&path(BUTTON), input).unwrap());
    }
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn trigger_on_press_triggers_when_space_key_is_pressed() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn enter_key_press_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    let press = key(KeyCode::Enter, ElementState::Pressed);
    assert!(app.keyboard_input(&path(BUTTON), press.clone()).unwrap());
    assert_eq!(triggered_count(&app), 1);
    assert!(!is_button_active(&app));
    // Neither the repeated events nor the release trigger, but the button consumes them.
    assert!(
        app.keyboard_input(&path(BUTTON), press.with_repeat(true))
            .unwrap()
    );
    assert!(
        app.keyboard_input(&path(BUTTON), key(KeyCode::Enter, ElementState::Released))
            .unwrap()
    );
    assert_eq!(triggered_count(&app), 1);

    let numpad = KeyboardInput::named(NamedKey::Enter, ElementState::Pressed)
        .with_physical_key(keyboard::KeyCode::NumpadEnter);
    app.keyboard_input(&path(BUTTON), numpad).unwrap();
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn space_key_and_mouse_do_not_trigger_twice() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    // The key is ignored while the mouse holds the button.
    press(&mut app);
    for state in [ElementState::Pressed, ElementState::Released] {
        app.keyboard_input(&path(BUTTON), key(KeyCode::Space, state))
            .unwrap();
    }
    assert!(is_button_active(&app));
    assert_eq!(triggered_count(&app), 0);
    release(&mut app);
    assert_eq!(triggered_count(&app), 1);

    // The mouse takes over the button that the key holds.
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    press(&mut app);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert!(is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
    release(&mut app);
    assert_eq!(triggered_count(&app), 2);

    // A release of the mouse button that the button hasn't seen pressed
    // doesn't release the key.
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    mouse(&mut app, ElementState::Pressed, MouseButton::Right);
    release(&mut app);
    mouse(&mut app, ElementState::Released, MouseButton::Right);
    assert!(is_button_active(&app));
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn losing_focus_releases_button_held_with_space_key() {
    let mut app = auto_repeat_app(Host::default());
    let (button, window) = (id(&app, BUTTON), window_of(&app, &path(BUTTON)));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(button, FocusReason::Keyboard).unwrap();
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    assert!(is_button_active(&app));
    app.window_focus_changed(window, false).unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(app.next_timer_deadline(), None);
    // The release doesn't trigger any more.
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert_eq!(triggered_count(&app), 0);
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
        key(KeyCode::Space, ElementState::Released),
        key(KeyCode::Char(' '), ElementState::Pressed),
        key(KeyCode::Char('a'), ElementState::Pressed),
        key(KeyCode::Backspace, ElementState::Pressed),
    ] {
        app.keyboard_input(&path(BUTTON), input).unwrap();
    }
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn input_over_children_reaches_button() {
    // The children of the button don't consume the events.
    let mut app = test_app(Host::default()).unwrap();
    click_at(&mut app, &path(ICON));
    assert_eq!(triggered_count(&app), 1);
    click_at(&mut app, &path(BUTTON));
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
    let events = log_events(app.ui_mut());
    click_at(&mut app, &path(BUTTON));
    assert_eq!(events.take(), []);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn triggering_keeps_widgets() {
    let mut app = test_app(Host::default()).unwrap();
    let (host, text) = (id(&app, "root"), id(&app, TEXT));
    let len = app.ui().len();
    move_to_button(&mut app);
    press(&mut app);
    let builds = log_builds(app.ui_mut());
    release(&mut app);
    // The host handles `triggered`. Neither build replaces the widgets in the button.
    assert!(builds.take().contains(&host));
    assert_eq!(id(&app, TEXT), text);
    assert_eq!(app.ui().len(), len);
}

#[test]
fn wrapper_forwards_triggered() {
    let host = Host {
        wrapped: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    let (host, wrapper) = (id(&app, "root"), id(&app, BUTTON));
    assert_eq!(
        app.ui()
            .widget_at::<Button>(&path(".#0.button.#0"))
            .unwrap()
            .text(),
        "wrapped"
    );
    let events = log_events(app.ui_mut());

    click_at(&mut app, &path(".#0.button.#0"));
    assert_eq!(events.take(), [wrapper, host]);
    assert_eq!(triggered_count(&app), 1);

    app.keyboard_input(
        &path(".#0.button.#0"),
        key(KeyCode::Enter, ElementState::Pressed),
    )
    .unwrap();
    assert_eq!(events.take(), [wrapper, host]);
    assert_eq!(triggered_count(&app), 2);
}

// Auto repeat.

fn auto_repeat_app(host: Host) -> App {
    let host = Host {
        auto_repeat: true,
        ..host
    };
    let mut app = test_app(host).unwrap();
    move_to_button(&mut app);
    app
}

#[test]
fn auto_repeat_triggers_repeatedly_while_held() {
    let mut app = auto_repeat_app(Host::default());
    press(&mut app);
    advance_time(
        &mut app,
        DEFAULT_AUTO_REPEAT_DELAY - Duration::from_millis(1),
    );
    assert_eq!(triggered_count(&app), 0);
    advance_time(&mut app, Duration::from_millis(1));
    assert_eq!(triggered_count(&app), 1);
    for expected in 2..=6 {
        advance_time(
            &mut app,
            DEFAULT_AUTO_REPEAT_INTERVAL - Duration::from_millis(1),
        );
        assert_eq!(triggered_count(&app), expected - 1);
        advance_time(&mut app, Duration::from_millis(1));
        assert_eq!(triggered_count(&app), expected);
    }
    assert!(is_button_active(&app));

    // The release triggers as usual and stops the repeating.
    release(&mut app);
    assert_eq!(triggered_count(&app), 7);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 4);
    assert_eq!(triggered_count(&app), 7);
    assert_eq!(app.next_timer_deadline(), None);
}

#[test]
fn auto_repeat_triggers_repeatedly_while_space_key_is_held() {
    let mut app = test_app(Host {
        auto_repeat: true,
        ..Host::default()
    })
    .unwrap();
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(triggered_count(&app), 1);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(triggered_count(&app), 2);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert_eq!(triggered_count(&app), 3);
    assert_eq!(app.next_timer_deadline(), None);
}

#[test]
fn auto_repeat_starts_with_delay_on_each_press() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = auto_repeat_app(host);
    for presses in 0..3 {
        let count = presses * 3;
        press(&mut app);
        assert_eq!(triggered_count(&app), count + 1);
        advance_time(
            &mut app,
            DEFAULT_AUTO_REPEAT_DELAY - Duration::from_millis(1),
        );
        assert_eq!(triggered_count(&app), count + 1);
        advance_time(&mut app, Duration::from_millis(1));
        assert_eq!(triggered_count(&app), count + 2);
        advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
        assert_eq!(triggered_count(&app), count + 3);
        release(&mut app);
        advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
        assert_eq!(triggered_count(&app), count + 3);
    }
}

#[test]
fn auto_repeat_stops_while_pointer_is_outside() {
    let mut app = auto_repeat_app(Host::default());
    press(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(triggered_count(&app), 2);

    move_out(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 4);
    assert_eq!(triggered_count(&app), 2);

    // The button is pressed again when the pointer returns, and the delay starts anew.
    move_to_button(&mut app);
    advance_time(
        &mut app,
        DEFAULT_AUTO_REPEAT_DELAY - Duration::from_millis(1),
    );
    assert_eq!(triggered_count(&app), 2);
    advance_time(&mut app, Duration::from_millis(1));
    assert_eq!(triggered_count(&app), 3);

    move_out(&mut app);
    release(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 4);
    assert_eq!(triggered_count(&app), 3);
}

#[test]
fn auto_repeat_continues_outside_of_mouse_leave_insensitive_button() {
    let host = Host {
        mouse_leave_insensitive: true,
        ..Host::default()
    };
    let mut app = auto_repeat_app(host);
    press(&mut app);
    move_out(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn button_does_not_repeat_without_auto_repeat() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(app.next_timer_deadline(), None);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 4);
    assert_eq!(triggered_count(&app), 0);
    release(&mut app);
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn auto_repeat_stops_when_it_is_turned_off() {
    let mut app = auto_repeat_app(Host::default());
    press(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(triggered_count(&app), 1);

    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap().auto_repeat = false;
    tree.expand_many(system, vec![root]).unwrap();
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(triggered_count(&app), 1);
    assert_eq!(app.next_timer_deadline(), None);
    assert!(is_button_active(&app));
}

/// Changes whether the button is disabled.
fn set_disabled(app: &mut App, disabled: bool) {
    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap().disabled = disabled;
    tree.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

#[test]
fn auto_repeat_stops_when_button_is_disabled() {
    let mut app = auto_repeat_app(Host::default());
    press(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(triggered_count(&app), 1);

    set_disabled(&mut app, true);
    assert!(!is_button_active(&app));
    assert_eq!(grabber(&app), None);
    assert_eq!(app.next_timer_deadline(), None);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 4);
    assert_eq!(triggered_count(&app), 1);

    // The button isn't pressed when it's enabled again.
    set_disabled(&mut app, false);
    release(&mut app);
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
    // It can be pressed as usual.
    press(&mut app);
    release(&mut app);
    assert_eq!(triggered_count(&app), 2);
}

#[test]
fn losing_window_focus_releases_button() {
    let mut app = auto_repeat_app(Host::default());
    let window = window_of(&app, &path(BUTTON));
    press(&mut app);
    app.window_focus_changed(window, false).unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(app.next_timer_deadline(), None);
    release(&mut app);
    assert_eq!(triggered_count(&app), 0);

    // The button isn't pressed again if the pointer was outside and returns.
    press(&mut app);
    move_out(&mut app);
    app.window_focus_changed(window, false).unwrap();
    move_to_button(&mut app);
    assert!(!is_button_active(&app));
    release(&mut app);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn auto_repeat_stops_when_button_is_removed() {
    let mut app = auto_repeat_app(Host::default());
    press(&mut app);
    assert!(app.next_timer_deadline().is_some());

    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap().wrapped = true;
    tree.expand_many(system, vec![root]).unwrap();
    assert_eq!(app.next_timer_deadline(), None);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(triggered_count(&app), 0);
}

// Style.

fn is_button_active(app: &App) -> bool {
    app.ui()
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
    let properties = button.as_widget_with_style().unwrap().as_ref();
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
    assert!(!is_hovered(&app, ".#0"));
    move_out(&mut app);
    assert!(!is_hovered(&app, BUTTON));

    // The children of the button are entered as well.
    move_mouse_to(&mut app, &path(ICON));
    assert!(is_hovered(&app, ICON));
    assert!(is_hovered(&app, BUTTON));
    move_out(&mut app);
    assert!(!is_hovered(&app, ICON));
    assert!(!is_hovered(&app, BUTTON));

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
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Pressed))
        .unwrap();
    assert!(is_button_active(&app));
    app.keyboard_input(&path(BUTTON), key(KeyCode::Space, ElementState::Released))
        .unwrap();
    assert!(!is_button_active(&app));
    assert_eq!(triggered_count(&app), 1);
}

#[test]
fn other_input_does_not_change_active_state() {
    let mut app = test_app(Host::default()).unwrap();
    move_to_button(&mut app);
    mouse(&mut app, ElementState::Pressed, MouseButton::Right);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Enter, ElementState::Pressed))
        .unwrap();
    assert!(!is_button_active(&app));

    press(&mut app);
    mouse(&mut app, ElementState::Released, MouseButton::Right);
    app.keyboard_input(&path(BUTTON), key(KeyCode::Enter, ElementState::Released))
        .unwrap();
    assert!(is_button_active(&app));
}

#[test]
fn active_state_survives_building_of_parent() {
    let host = Host {
        trigger_on_press: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    // Triggering the button makes the host handle the event and build the button again.
    move_to_button(&mut app);
    press(&mut app);
    assert_eq!(triggered_count(&app), 1);
    assert!(is_button_active(&app));
}

// Accessibility.

/// Requests an accessibility action for the node of the button.
fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, BUTTON).as_u64()),
        data,
    };
    let window = window_of(app, &path(BUTTON));
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn button_is_one_accessibility_node() {
    let mut app = test_app(Host::default()).unwrap();
    let tree = accessibility_tree(&mut app, &path(".#0"));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, button, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(
        window.starts_with(".#0: Window label=\"test\"")
            && window.ends_with("children=[.#0.button]"),
        "{window}"
    );
    // The text and the icon have no nodes.
    assert!(
        button.starts_with(".#0.button: Button label=\"OK\" bounds=")
            && button.ends_with(" actions=[Focus, Click]"),
        "{button}"
    );
    assert_eq!(*focus, "focus=.#0.button");
}

#[test]
fn accessibility_node_follows_text_and_enabled_state() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap().disabled = true;
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
    let changes = accessibility_changes(&mut app, &path(".#0"));
    assert!(
        changes.contains(".#0.button: Button label=\"OK\"") && changes.contains(" disabled "),
        "{changes}"
    );
}

#[test]
fn accessibility_click_triggers() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert_eq!(triggered_count(&app), 1);
}

#[traced_test]
#[test]
fn accessibility_action_that_is_not_a_click_is_rejected() {
    let mut app = test_app(Host::default()).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Expand, None);
    assert!(logs_contain("unsupported action of a button: Expand"));
    let data = accesskit::ActionData::Value("text".into());
    accessibility_action(&mut app, accesskit::Action::Click, Some(data));
    assert!(logs_contain("unexpected data of Click"));
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn accessibility_click_does_not_trigger_disabled_button() {
    let host = Host {
        disabled: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    accessibility_tree(&mut app, &path(".#0"));
    accessibility_action(&mut app, accesskit::Action::Click, None);
    assert_eq!(triggered_count(&app), 0);
}

#[test]
fn auto_repeat_uses_timing_of_application() {
    let host = Host {
        auto_repeat: true,
        ..Host::default()
    };
    let mut app = test_app_builder(host)
        .with_auto_repeat_delay(Duration::from_secs(2))
        .with_auto_repeat_interval(Duration::from_secs(1))
        .build()
        .unwrap();
    move_to_button(&mut app);
    press(&mut app);
    advance_time(&mut app, Duration::from_millis(1999));
    assert_eq!(triggered_count(&app), 0);
    advance_time(&mut app, Duration::from_millis(1));
    assert_eq!(triggered_count(&app), 1);
    advance_time(&mut app, Duration::from_millis(999));
    assert_eq!(triggered_count(&app), 1);
    advance_time(&mut app, Duration::from_millis(1));
    assert_eq!(triggered_count(&app), 2);
}
