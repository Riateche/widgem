use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        key::KeyPath,
        style::Theme,
        system::{DEFAULT_AUTO_REPEAT_DELAY, DEFAULT_AUTO_REPEAT_INTERVAL},
        test_widgets::{
            UpdateForTests, accessibility_tree, advance_time, built_children, log_layouts,
            mouse_button, test_app, test_app_builder, window_of,
        },
        tree::WidgetId,
        types::PpxSuffix,
        widgets::{Block, Window},
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, MouseScrollDelta, TouchPhase},
    },
};

/// Path of the scroll bar built by `Host`.
const BAR: &str = ".#0.bar";

/// Builds a window with a scroll bar and a widget next to it.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    is_vertical: bool,
    /// `0..=100` if it's `None`.
    range: Option<RangeInclusive<i32>>,
    /// The specified value.
    value: Option<i32>,
    /// Whether the requested values are not used for `value`.
    ignores_requests: bool,
    disabled: bool,
    css: &'static str,
    /// The values received with `value_changed`.
    changes: Vec<i32>,
    /// The values received with `value_change_requested`.
    requests: Vec<i32>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn value_changed(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.changes.push(event.into_data());
        Ok(())
    }

    fn value_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.requests.push(value);
        if !self.ignores_requests {
            self.value = Some(value);
        }
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let axis = if self.is_vertical { Axis::Y } else { Axis::X };
        let range = self.range.clone().unwrap_or(0..=100);
        let mut bar = ScrollBar::new(axis, range)?
            .with_enabled(!self.disabled)
            .with_style(self.css)
            .on_value_changed(ctx, Self::value_changed)
            .on_value_change_requested(ctx, Self::value_change_requested);
        if let Some(value) = self.value {
            bar = bar.with_value(value)?;
        }
        Ok(Window::new("test")
            .with_child(bar.with_key("bar").arc())?
            .arc()
            .into())
    }
}

/// Creates a horizontal scroll bar with the range `0..=100`.
fn horizontal_bar() -> ScrollBar {
    ScrollBar::new(Axis::X, 0..=100).unwrap()
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn part_path(part: &str) -> KeyPath {
    path(BAR).child(part)
}

/// Creates an application with a window that has the specified length
/// along the axis of the scroll bar.
fn app_with_length(host: Host, length: i32) -> App {
    let is_vertical = host.is_vertical;
    let mut app = test_app(host).unwrap();
    resize(&mut app, is_vertical, length);
    app
}

/// Creates an application where the arrows occupy 0..14 and 86..100 and the pager occupies
/// 13..87. With the default range the length of the grip is 37, so it can move by 37 pixels.
fn app(host: Host) -> App {
    app_with_length(host, 100)
}

fn resize(app: &mut App, is_vertical: bool, length: i32) {
    let size = if is_vertical {
        Size::new(14.ppx(), length.ppx())
    } else {
        Size::new(length.ppx(), 14.ppx())
    };
    let window = window_of(app, &path(BAR));
    app.resized(window, Some(size)).unwrap();
}

/// Changes the root widget and processes all events.
fn change_host(app: &mut App, change: impl FnOnce(&mut Host)) {
    let root = app.ui().root();
    let (ui, system) = app.ui_and_system_mut();
    change(ui.widget_mut(root).unwrap().downcast_mut().unwrap());
    ui.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

/// The values received by the parent since the previous call.
fn take_changes(app: &mut App) -> Vec<i32> {
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    std::mem::take(&mut host.downcast_mut::<Host>().unwrap().changes)
}

/// The values that the owner of the scroll bar was asked to specify since the previous call.
fn take_requests(app: &mut App) -> Vec<i32> {
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    std::mem::take(&mut host.downcast_mut::<Host>().unwrap().requests)
}

fn value(app: &App) -> i32 {
    let bar = app.ui().widget_at::<ScrollBar>(&path(BAR));
    bar.unwrap().value()
}

fn rect(app: &App, part: &str) -> Rect {
    let id = app.ui().find(&part_path(part)).unwrap();
    app.ui().geometry(id).unwrap().unwrap().rect()
}

/// Returns the start and the end of a part along the axis of the scroll bar.
/// Checks that the part occupies the whole width of the scroll bar.
fn extent(app: &App, part: &str) -> (i32, i32) {
    let axis = app.ui().widget_at::<ScrollBar>(&path(BAR)).unwrap().axis();
    let rect = rect(app, part);
    assert_eq!(across(axis, rect.top_left()).to_i32(), 0, "{part}");
    assert_eq!(across(axis, rect.bottom_right()).to_i32(), 14, "{part}");
    (
        along(axis, rect.top_left()).to_i32(),
        along(axis, rect.bottom_right()).to_i32(),
    )
}

fn is_enabled(app: &App, part: &str) -> bool {
    let id = app.ui().find(&part_path(part)).unwrap();
    app.ui().is_enabled(id).unwrap()
}

fn window(app: &App) -> WidgetId {
    window_of(app, &path(BAR))
}

fn move_to(app: &mut App, x: i32, y: i32) {
    let pos = Point::new(x.ppx(), y.ppx());
    let window = window(app);
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn press(app: &mut App) {
    mouse_button(app, &path(BAR), ElementState::Pressed, MouseButton::Left);
}

fn release(app: &mut App) {
    mouse_button(app, &path(BAR), ElementState::Released, MouseButton::Left);
}

fn scroll(app: &mut App, delta: MouseScrollDelta) {
    let window = window(app);
    app.mouse_wheel(window, DeviceId::dummy(), delta, TouchPhase::Moved)
        .unwrap();
}

fn press_key(app: &mut App, key: NamedKey) -> bool {
    let input = KeyboardInput::named(key, ElementState::Pressed);
    app.keyboard_input(&path(BAR), input).unwrap()
}

// Building.

#[test]
fn defaults() {
    let bar = ScrollBar::new(Axis::X, 10..=100).unwrap();
    assert_eq!(bar.axis(), Axis::X);
    assert_eq!(bar.value_range(), &(10..=100));
    assert_eq!(bar.value(), 10);
    assert!(!bar.value.is_specified());
    assert_eq!(bar.step(), 5);
    assert!(bar.is_focusable());
}

#[test]
fn parts_are_buttons() {
    for (axis, expected) in [
        (
            Axis::X,
            [
                ("scroll left", vec!["scroll_left"]),
                ("scroll pager", vec!["scroll_pager", "scroll_pager_x"]),
                ("scroll right", vec!["scroll_right"]),
                ("scroll grip", vec!["scroll_grip_x"]),
            ],
        ),
        (
            Axis::Y,
            [
                ("scroll up", vec!["scroll_up"]),
                ("scroll pager", vec!["scroll_pager", "scroll_pager_y"]),
                ("scroll down", vec!["scroll_down"]),
                ("scroll grip", vec!["scroll_grip_y"]),
            ],
        ),
    ] {
        let children = built_children(&ScrollBar::new(axis, 0..=100).unwrap());
        assert_eq!(children.len(), expected.len());
        for ((_, child), (text, classes)) in children.iter().zip(expected) {
            let button = child.downcast_ref::<Button>().unwrap();
            assert_eq!(button.text(), text);
            assert!(!button.is_text_visible());
            assert!(!button.is_focusable());
            let style: &Style = button.as_ref();
            for class in classes {
                assert!(style.has_class(class), "{text}: {class}");
            }
        }
    }
}

// Geometry.

#[test]
fn parts_are_placed_along_the_axis() {
    for is_vertical in [false, true] {
        let app = app(Host {
            is_vertical,
            ..Host::default()
        });
        assert_eq!(extent(&app, DECREASE), (0, 14));
        assert_eq!(extent(&app, PAGER), (13, 87));
        assert_eq!(extent(&app, GRIP), (13, 50));
        assert_eq!(extent(&app, INCREASE), (86, 100));
    }
}

#[test]
fn grip_shows_value() {
    let mut app = app(Host {
        value: Some(50),
        ..Host::default()
    });
    assert_eq!(extent(&app, GRIP), (32, 69));
    change_host(&mut app, |host| host.value = Some(100));
    assert_eq!(extent(&app, GRIP), (50, 87));
}

#[test]
fn length_of_grip_depends_on_range() {
    let mut app = app(Host {
        range: Some(0..=1),
        ..Host::default()
    });
    assert_eq!(extent(&app, GRIP), (13, 86));
    change_host(&mut app, |host| host.range = Some(-50..=50));
    assert_eq!(value(&app), 0);
    assert_eq!(extent(&app, GRIP), (32, 69));
    // The grip has the minimal length specified by the theme.
    change_host(&mut app, |host| host.range = Some(0..=10000));
    assert_eq!(extent(&app, GRIP), (13, 26));
    // The size of the range is larger than `i32::MAX`.
    change_host(&mut app, |host| host.range = Some(i32::MIN..=i32::MAX));
    assert_eq!(extent(&app, GRIP), (44, 57));
}

#[test]
fn parts_follow_size_of_scroll_bar() {
    for is_vertical in [false, true] {
        let mut app = test_app(Host {
            is_vertical,
            ..Host::default()
        })
        .unwrap();
        // The preferred size is the minimal one.
        assert_eq!(extent(&app, INCREASE), (38, 52));
        assert_eq!(extent(&app, PAGER), (13, 39));
        assert_eq!(extent(&app, GRIP), (13, 26));
        resize(&mut app, is_vertical, 1);
        assert_eq!(extent(&app, INCREASE), (38, 52));

        resize(&mut app, is_vertical, 200);
        assert_eq!(extent(&app, INCREASE), (186, 200));
        assert_eq!(extent(&app, PAGER), (13, 187));
        assert_eq!(extent(&app, GRIP), (13, 129));
    }
}

#[test]
fn scroll_bar_does_not_take_extra_space_across_the_axis() {
    let window = Window::new("window").with_child(horizontal_bar().with_key("bar").arc());
    let mut app = test_app(window.unwrap()).unwrap();
    let root = app.ui().root();
    let size = Size::new(100.ppx(), 80.ppx());
    app.resized(root, Some(size)).unwrap();
    let id = app.ui().find(&path(".bar")).unwrap();
    let size = app.ui().geometry(id).unwrap().unwrap().size;
    assert_eq!(size, Size::new(100.ppx(), 14.ppx()));
}

#[test]
fn changing_axis_keeps_value() {
    let mut app = app(Host::default());
    press_key(&mut app, NamedKey::End);
    change_host(&mut app, |host| host.is_vertical = true);
    resize(&mut app, true, 100);
    assert_eq!(value(&app), 100);
    assert_eq!(extent(&app, GRIP), (50, 87));
    assert_eq!(extent(&app, INCREASE), (86, 100));
}

#[test]
fn zoom_scales_parts() {
    let app = app_with_length(
        Host {
            css: "zoom: 2",
            range: Some(0..=10000),
            ..Host::default()
        },
        200,
    );
    assert_eq!(rect(&app, DECREASE).size(), Size::new(28.ppx(), 28.ppx()));
    assert_eq!(rect(&app, GRIP).size(), Size::new(26.ppx(), 28.ppx()));
}

#[test]
fn part_hidden_by_stylesheet_takes_no_space() {
    let mut app = app(Host::default());
    let css = ".scroll_left, .scroll_right { display: none }";
    app.system_mut().add_css(css).unwrap();
    app.process_events().unwrap();
    assert_eq!(extent(&app, PAGER), (0, 100));
    assert_eq!(extent(&app, GRIP), (0, 50));
    let css = ".scroll_grip_x { display: none }";
    app.system_mut().add_css(css).unwrap();
    app.process_events().unwrap();
    assert_eq!(rect(&app, PAGER).size_x(), 100.ppx());
}

#[test]
fn works_without_theme() {
    let window = Window::new("window").with_child(horizontal_bar().with_key("bar").arc());
    let app = test_app_builder(window.unwrap())
        .with_theme(Theme::empty())
        .build()
        .unwrap();
    assert!(app.ui().find(&path(".bar").child(GRIP)).is_some());
}

// Properties.

#[test]
fn arrows_are_disabled_at_the_ends_of_the_range() {
    let mut app = app(Host::default());
    assert!(!is_enabled(&app, DECREASE));
    assert!(is_enabled(&app, INCREASE));
    press_key(&mut app, NamedKey::ArrowRight);
    assert!(is_enabled(&app, DECREASE));
    assert!(is_enabled(&app, INCREASE));
    press_key(&mut app, NamedKey::End);
    assert!(is_enabled(&app, DECREASE));
    assert!(!is_enabled(&app, INCREASE));
}

#[test]
fn range_with_one_value_has_no_grip() {
    let mut app = app(Host {
        range: Some(7..=7),
        ..Host::default()
    });
    assert_eq!(value(&app), 7);
    assert!(rect(&app, GRIP).is_empty());
    for part in [DECREASE, PAGER, INCREASE] {
        assert!(!is_enabled(&app, part), "{part}");
    }
    move_to(&mut app, 60, 5);
    press(&mut app);
    release(&mut app);
    press_key(&mut app, NamedKey::End);
    assert_eq!(take_changes(&mut app), [0; 0]);

    change_host(&mut app, |host| host.range = Some(0..=100));
    assert!(!rect(&app, GRIP).is_empty());
    assert!(is_enabled(&app, PAGER));
}

#[test]
fn invalid_values_are_rejected() {
    #[allow(clippy::reversed_empty_ranges)]
    let range = 10..=5;
    let error = ScrollBar::new(Axis::X, range).unwrap_err();
    assert_eq!(error.to_string(), "invalid range of a scroll bar: 10..=5");
    for value in [-1, 101] {
        let error = horizontal_bar().with_value(value).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("value of a scroll bar is not in the range 0..=100: {value}")
        );
    }
    for value in [0, 100] {
        let bar = horizontal_bar().with_value(value).unwrap();
        assert_eq!(bar.value(), value);
    }
}

#[test]
fn default_value_is_start_of_range() {
    for (range, expected) in [(10..=20, 10), (-20..=-10, -20), (-50..=50, -50), (7..=7, 7)] {
        let bar = ScrollBar::new(Axis::X, range.clone()).unwrap();
        assert_eq!(bar.value(), expected);
        assert!(!bar.value.is_specified());

        // It's not reported as a change.
        let mut app = app(Host {
            range: Some(range),
            ..Host::default()
        });
        assert_eq!(value(&app), expected);
        assert_eq!(take_changes(&mut app), [0; 0]);
    }
}

#[test]
fn kept_value_is_moved_to_new_range() {
    let mut app = app(Host::default());
    press_key(&mut app, NamedKey::End);
    take_changes(&mut app);
    change_host(&mut app, |host| host.range = Some(0..=50));
    assert_eq!(value(&app), 50);
    // The grip is at the end.
    assert_eq!(extent(&app, GRIP).1, 87);
    assert!(!is_enabled(&app, INCREASE));
    assert_eq!(take_changes(&mut app), [50]);

    // The previous value is not restored.
    change_host(&mut app, |host| host.range = None);
    assert_eq!(value(&app), 50);
    assert_eq!(take_changes(&mut app), [0; 0]);
    change_host(&mut app, |host| host.range = Some(60..=70));
    assert_eq!(value(&app), 60);
    assert_eq!(take_changes(&mut app), [60]);
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(take_changes(&mut app), [65]);
}

#[test]
fn unspecified_value_is_never_requested() {
    let mut app = app(Host::default());
    press_key(&mut app, NamedKey::ArrowRight);
    change_host(&mut app, |host| host.range = Some(50..=60));
    assert_eq!(take_changes(&mut app), [5, 50]);
    assert_eq!(take_requests(&mut app), [0; 0]);
}

#[test]
fn value_changed_by_owner_is_reported() {
    let mut app = app(Host {
        value: Some(20),
        ..Host::default()
    });
    // The initial value is not a change.
    assert_eq!(take_changes(&mut app), [0; 0]);
    change_host(&mut app, |host| host.value = Some(30));
    assert_eq!(take_changes(&mut app), [30]);
    change_host(&mut app, |host| host.range = Some(0..=50));
    assert_eq!(take_changes(&mut app), [0; 0]);
    assert_eq!(take_requests(&mut app), [0; 0]);

    // The value and the range change at once.
    change_host(&mut app, |host| {
        host.value = Some(80);
        host.range = Some(70..=90);
    });
    assert_eq!(take_changes(&mut app), [80]);

    assert_eq!(take_requests(&mut app), [0; 0]);
}

#[test]
fn value_is_reset_when_it_is_no_longer_specified() {
    for (old_range, new_range) in [
        (0..=100, 0..=100),
        (0..=200, 100..=200),
        (-200..=200, -200..=-100),
        (-200..=200, -200..=200),
    ] {
        let expected = *new_range.start();
        let mut app = app(Host {
            value: Some(80),
            range: Some(old_range),
            ..Host::default()
        });
        change_host(&mut app, |host| {
            host.value = None;
            host.range = Some(new_range);
        });
        assert_eq!(value(&app), expected);
        assert_eq!(take_changes(&mut app), [expected]);
        assert_eq!(take_requests(&mut app), [0; 0]);

        // The value is not specified: the user can change it.
        press_key(&mut app, NamedKey::ArrowRight);
        assert_eq!(value(&app), expected + 5);
        assert_eq!(take_changes(&mut app), [expected + 5]);
        assert_eq!(take_requests(&mut app), [0; 0]);
    }

    // The specified value is the same as the one it's reset to.
    let mut app = app(Host {
        value: Some(100),
        range: Some(100..=200),
        ..Host::default()
    });
    change_host(&mut app, |host| host.value = None);
    assert_eq!(value(&app), 100);
    assert_eq!(take_changes(&mut app), [0; 0]);
}

#[test]
fn accepted_request_is_reported_as_one_change() {
    let mut app = app(Host {
        value: Some(30),
        ..Host::default()
    });
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(value(&app), 35);
    assert_eq!(take_requests(&mut app), [35]);
    assert_eq!(take_changes(&mut app), [35]);

    // The same value can be requested again after the owner has changed it.
    change_host(&mut app, |host| host.value = Some(30));
    assert_eq!(take_changes(&mut app), [30]);
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(take_requests(&mut app), [35]);
    assert_eq!(take_changes(&mut app), [35]);
}

#[test]
fn update_of_each_property_is_reported() {
    for new in [
        ScrollBar::new(Axis::Y, 0..=100).unwrap(),
        ScrollBar::new(Axis::X, 0..=10).unwrap(),
        horizontal_bar().with_value(1).unwrap(),
        horizontal_bar().with_step(1),
    ] {
        let mut persistent = horizontal_bar();
        let flags = persistent.update_for_tests(&new).unwrap();
        assert_eq!(flags, UpdateFlags::data_modified, "{new:?}");
        assert_eq!(persistent.axis, new.axis);
        assert_eq!(persistent.value_range, new.value_range);
        assert_eq!(persistent.value(), new.value());
        assert_eq!(persistent.value.is_specified(), new.value.is_specified());
        assert_eq!(persistent.step, new.step);
        let flags = persistent.update_for_tests(&new).unwrap();
        assert_eq!(flags, UpdateFlags::empty(), "{new:?}");
    }
    assert_eq!(
        horizontal_bar().update_for_tests(&Button::new("a")),
        Err(TypeMismatch)
    );
}

#[test]
fn specified_value_is_changed_only_by_owner() {
    let mut app = app(Host {
        value: Some(20),
        ignores_requests: true,
        ..Host::default()
    });
    let grip = extent(&app, GRIP);
    press_key(&mut app, NamedKey::ArrowRight);
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(take_requests(&mut app), [25, 25]);
    assert_eq!(take_changes(&mut app), [0; 0]);
    assert_eq!(value(&app), 20);
    assert_eq!(extent(&app, GRIP), grip);

    change_host(&mut app, |host| host.ignores_requests = false);
    press_key(&mut app, NamedKey::ArrowRight);
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(take_requests(&mut app), [25, 30]);
    assert_eq!(take_changes(&mut app), [25, 30]);
    assert_eq!(value(&app), 30);
}

#[test]
fn disabled_scroll_bar_ignores_mouse() {
    let mut app = app(Host {
        value: Some(50),
        disabled: true,
        ..Host::default()
    });
    for x in [5, 20, 50, 80, 95] {
        move_to(&mut app, x, 5);
        press(&mut app);
        release(&mut app);
        scroll(&mut app, MouseScrollDelta::LineDelta(0.0, -1.0));
    }
    assert_eq!(take_changes(&mut app), [0; 0]);
}

// Keyboard.

#[test]
fn keyboard_changes_value() {
    let mut app = app(Host {
        range: Some(0..=10000),
        ..Host::default()
    });
    for (key, expected) in [
        (NamedKey::ArrowDown, 5),
        (NamedKey::ArrowRight, 10),
        (NamedKey::PageDown, 110),
        (NamedKey::PageDown, 210),
        (NamedKey::ArrowUp, 205),
        (NamedKey::ArrowLeft, 200),
        (NamedKey::PageUp, 100),
        (NamedKey::PageUp, 0),
        (NamedKey::End, 10000),
        (NamedKey::Home, 0),
    ] {
        assert!(press_key(&mut app, key));
        assert_eq!(value(&app), expected, "{key:?}");
        assert_eq!(take_changes(&mut app), [expected], "{key:?}");
    }
    // The key is consumed even if the value is the same.
    assert!(press_key(&mut app, NamedKey::Home));
    assert_eq!(take_changes(&mut app), [0; 0]);

    assert!(!press_key(&mut app, NamedKey::Tab));
    let release = KeyboardInput::named(NamedKey::End, ElementState::Released);
    assert!(!app.keyboard_input(&path(BAR), release).unwrap());
    assert_eq!(value(&app), 0);
}

#[test]
fn value_does_not_leave_the_range() {
    let mut app = app(Host {
        range: Some(i32::MIN..=i32::MAX),
        value: Some(i32::MAX - 2),
        ..Host::default()
    });
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(value(&app), i32::MAX);
    press_key(&mut app, NamedKey::PageDown);
    assert_eq!(value(&app), i32::MAX);
    change_host(&mut app, |host| host.value = Some(i32::MIN + 2));
    press_key(&mut app, NamedKey::PageUp);
    assert_eq!(value(&app), i32::MIN);
}

#[test]
fn page_follows_length_of_scroll_bar() {
    let mut app = app(Host {
        range: Some(0..=10000),
        ..Host::default()
    });
    press_key(&mut app, NamedKey::PageDown);
    assert_eq!(value(&app), 100);
    // The length is not stored in the widget: it comes with each event.
    resize(&mut app, false, 250);
    press_key(&mut app, NamedKey::PageDown);
    assert_eq!(value(&app), 350);
}

#[test]
fn page_is_one_step_before_layout() {
    let mut bar = horizontal_bar();
    bar.page_forward(&Arranged::default());
    assert_eq!(bar.value(), 1);
}

// Mouse wheel.

#[test]
fn wheel_changes_value() {
    let mut app = app(Host::default());
    // Over the pager.
    move_to(&mut app, 80, 5);
    // The line height of the theme is 18.
    scroll(&mut app, MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(value(&app), 18);
    scroll(&mut app, MouseScrollDelta::LineDelta(-1.0, 0.0));
    assert_eq!(value(&app), 36);
    scroll(&mut app, MouseScrollDelta::LineDelta(0.0, 1.0));
    assert_eq!(value(&app), 18);
    scroll(&mut app, MouseScrollDelta::LineDelta(2.0, 0.0));
    assert_eq!(value(&app), 0);

    // The larger distance is used.
    let pixels = |x, y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y));
    scroll(&mut app, pixels(-3.0, -7.4));
    assert_eq!(value(&app), 7);
    scroll(&mut app, pixels(-10.0, 2.0));
    assert_eq!(value(&app), 17);
    scroll(&mut app, pixels(f64::NEG_INFINITY, 0.0));
    assert_eq!(value(&app), 100);
}

#[test]
fn wheel_works_over_disabled_arrow_and_uses_scaled_line_height() {
    let mut app = app_with_length(
        Host {
            css: "zoom: 2",
            ..Host::default()
        },
        200,
    );
    assert!(!is_enabled(&app, DECREASE));
    move_to(&mut app, 5, 5);
    scroll(&mut app, MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(value(&app), 36);
}

// Arrows.

#[test]
fn arrow_repeats_while_held() {
    let mut app = app(Host::default());
    move_to(&mut app, 95, 5);
    press(&mut app);
    assert_eq!(value(&app), 5);
    release(&mut app);
    assert_eq!(value(&app), 5);

    press(&mut app);
    assert_eq!(value(&app), 10);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(value(&app), 15);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(value(&app), 20);
    release(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 2);
    assert_eq!(value(&app), 20);

    move_to(&mut app, 5, 5);
    press(&mut app);
    release(&mut app);
    assert_eq!(value(&app), 15);
}

#[test]
fn arrow_stops_repeating_at_the_end_of_the_range() {
    let mut app = app(Host {
        range: Some(0..=10),
        ..Host::default()
    });
    move_to(&mut app, 95, 5);
    press(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(value(&app), 10);
    assert_eq!(app.next_timer_deadline(), None);

    // The mouse button is still held down.
    press_key(&mut app, NamedKey::Home);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY * 2);
    assert_eq!(value(&app), 0);
}

// Pager.

#[test]
fn pager_moves_grip_towards_pointer() {
    let mut app = app(Host {
        range: Some(0..=1000),
        ..Host::default()
    });
    // The grip moves by 61 pixels.
    assert_eq!(extent(&app, GRIP), (13, 26));
    move_to(&mut app, 80, 5);
    press(&mut app);
    assert_eq!(take_changes(&mut app), [100]);
    release(&mut app);
    assert_eq!(take_changes(&mut app), [0; 0]);
    move_to(&mut app, 14, 5);
    press(&mut app);
    release(&mut app);
    assert_eq!(take_changes(&mut app), [0]);
}

#[test]
fn pager_stops_when_grip_reaches_pointer() {
    let mut app = app(Host {
        range: Some(0..=1000),
        ..Host::default()
    });
    move_to(&mut app, 40, 5);
    press(&mut app);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(value(&app), 200);
    assert_eq!(extent(&app, GRIP), (25, 38));
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(value(&app), 300);
    assert_eq!(extent(&app, GRIP), (31, 44));
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(value(&app), 300);

    // The movement goes on if the pointer moves on, but only in the same direction.
    move_to(&mut app, 46, 5);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(value(&app), 400);
    move_to(&mut app, 14, 5);
    advance_time(&mut app, DEFAULT_AUTO_REPEAT_INTERVAL);
    assert_eq!(value(&app), 400);
    release(&mut app);
}

#[test]
fn pager_uses_current_position_of_grip() {
    let mut app = app(Host {
        range: Some(0..=1000),
        ..Host::default()
    });
    // The pointer is over the grip, and then the grip moves away.
    move_to(&mut app, 20, 5);
    press_key(&mut app, NamedKey::End);
    take_changes(&mut app);
    press(&mut app);
    release(&mut app);
    assert_eq!(take_changes(&mut app), [900]);
}

#[test]
fn other_mouse_buttons_do_nothing() {
    let mut app = app(Host::default());
    for x in [20, 80, 95] {
        move_to(&mut app, x, 5);
        for button in [MouseButton::Right, MouseButton::Middle] {
            mouse_button(&mut app, &path(BAR), ElementState::Pressed, button);
            move_to(&mut app, x + 1, 5);
            mouse_button(&mut app, &path(BAR), ElementState::Released, button);
        }
    }
    assert_eq!(take_changes(&mut app), [0; 0]);
}

// Grip.

#[test]
fn grip_is_dragged() {
    for is_vertical in [false, true] {
        let mut app = app(Host {
            is_vertical,
            ..Host::default()
        });
        let move_along = |app: &mut App, pos, cross| {
            if is_vertical {
                move_to(app, cross, pos);
            } else {
                move_to(app, pos, cross);
            }
        };
        move_along(&mut app, 20, 5);
        press(&mut app);
        assert_eq!(value(&app), 0);
        move_along(&mut app, 30, 5);
        assert_eq!(value(&app), 27);
        assert_eq!(extent(&app, GRIP), (23, 60));
        // Only the movement along the axis is important.
        move_along(&mut app, 30, 500);
        assert_eq!(value(&app), 27);
        move_along(&mut app, 25, -500);
        assert_eq!(value(&app), 14);
        assert_eq!(extent(&app, GRIP), (18, 55));
        release(&mut app);
        move_along(&mut app, 40, 5);
        assert_eq!(value(&app), 14);
    }
}

#[test]
fn dragged_grip_stops_at_the_ends_of_the_pager() {
    let mut app = app(Host::default());
    move_to(&mut app, 20, 5);
    press(&mut app);
    move_to(&mut app, 300, 5);
    assert_eq!(value(&app), 100);
    assert_eq!(extent(&app, GRIP), (50, 87));
    // The grip follows the point where it was pressed.
    move_to(&mut app, 57, 5);
    assert_eq!(value(&app), 100);
    move_to(&mut app, 56, 5);
    assert_eq!(value(&app), 97);
    move_to(&mut app, -300, 5);
    assert_eq!(value(&app), 0);
    move_to(&mut app, 10, 5);
    assert_eq!(value(&app), 0);
    release(&mut app);
}

#[test]
fn moved_pointer_gives_value_of_position_of_grip() {
    let mut app = app(Host {
        range: Some(0..=10000),
        value: Some(4321),
        ..Host::default()
    });
    let (start, _) = extent(&app, GRIP);
    move_to(&mut app, start + 2, 5);
    press(&mut app);
    assert_eq!(take_changes(&mut app), [0; 0]);
    // The grip isn't moved along the axis. Many values have this position of the grip,
    // and the value becomes the one that the position stands for.
    move_to(&mut app, start + 2, 8);
    let snapped = take_changes(&mut app);
    assert_eq!(snapped.len(), 1);
    assert_ne!(snapped[0], 4321);
    assert_eq!(extent(&app, GRIP).0, start);
    move_to(&mut app, start + 2, 9);
    assert_eq!(take_changes(&mut app), [0; 0]);
    move_to(&mut app, start + 3, 8);
    assert_eq!(take_changes(&mut app).len(), 1);
    move_to(&mut app, start + 2, 8);
    assert_eq!(take_changes(&mut app), snapped);
    release(&mut app);
}

#[test]
fn drag_ends_when_grab_is_lost() {
    let mut app = app(Host::default());
    move_to(&mut app, 20, 5);
    press(&mut app);
    let window = window(&app);
    app.window_focus_changed(window, false).unwrap();
    move_to(&mut app, 30, 5);
    assert_eq!(value(&app), 0);

    // The same for the pager.
    move_to(&mut app, 80, 5);
    press(&mut app);
    assert_eq!(value(&app), 100);
    app.window_focus_changed(window, false).unwrap();
    let bar = app.ui().widget_at::<ScrollBar>(&path(BAR)).unwrap();
    assert!(bar.paging.is_none() && bar.drag.is_none());
}

// Focus.

#[test]
fn press_on_any_part_gives_focus() {
    let other = Button::new("other").with_style("width: 10px; height: 10px");
    for part in [DECREASE, PAGER, GRIP, INCREASE] {
        let bar = horizontal_bar().with_value(50).unwrap();
        let window = Window::new("window")
            .with_child(other.clone().with_key("a").arc())
            .unwrap()
            .with_child(bar.with_key("bar").arc())
            .unwrap();
        let mut app = test_app(window).unwrap();
        let root = app.ui().root();
        assert_eq!(app.ui().focused_widget(root), app.ui().find(&path(".a")));
        let bar = app.ui().find(&path(".bar")).unwrap();
        let id = app.ui().find(&path(".bar").child(part)).unwrap();
        let rect = app.ui().rect_in_window(id).unwrap().unwrap();
        // The grip is over the pager, so the pager is pressed at its start.
        let pos = rect.top_left() + Point::new(2.ppx(), 2.ppx());
        app.cursor_moved(root, DeviceId::dummy(), pos).unwrap();
        app.mouse_input(
            root,
            DeviceId::dummy(),
            ElementState::Pressed,
            MouseButton::Left,
        )
        .unwrap();
        assert_eq!(app.ui().focused_widget(root), Some(bar), "{part}");
        assert_eq!(app.ui().mouse_grabber(root), Some(id), "{part}");
    }
}

#[test]
fn border_of_focused_grip_is_not_covered_by_other_parts() {
    for is_vertical in [false, true] {
        let mut app = app(Host {
            is_vertical,
            ..Host::default()
        });
        let window = window(&app);
        let (width, height) = if is_vertical { (14, 100) } else { (100, 14) };
        // The focus is not shown in a window that is not active.
        press_key(&mut app, NamedKey::Home);
        let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
        app.draw_window(window, &mut pixmap).unwrap();
        let (start, _) = extent(&app, GRIP);
        let (x, y) = if is_vertical { (7, start) } else { (start, 7) };
        let color = pixmap.pixel(x as u32, y as u32).unwrap();
        assert_eq!(
            (color.red(), color.green(), color.blue()),
            (0xc4, 0xc4, 0xc4)
        );
        app.window_focus_changed(window, true).unwrap();
        for key in [NamedKey::Home, NamedKey::End] {
            press_key(&mut app, key);
            let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
            app.draw_window(window, &mut pixmap).unwrap();
            let (start, end) = extent(&app, GRIP);
            // `--focus-border` of the theme. The grip is drawn last, so the borders
            // of the buttons that it touches at the ends of the range are under it.
            let focus_border = (0x26, 0x70, 0x9e);
            for pos in [start, end - 1] {
                let pos = pos as u32;
                let (x, y) = if is_vertical { (7, pos) } else { (pos, 7) };
                let color = pixmap.pixel(x, y).unwrap();
                assert_eq!(
                    (color.red(), color.green(), color.blue()),
                    focus_border,
                    "{key:?} {x},{y}"
                );
            }
        }
    }
}

// Updates.

#[test]
fn change_of_value_only_arranges_scroll_bar() {
    let window = Window::new("window")
        .with_child(horizontal_bar().with_key("bar").arc())
        .unwrap()
        .with_child(Block::new().with_key("other").arc())
        .unwrap();
    let mut app = test_app(window).unwrap();
    let log = log_layouts(app.ui_mut());
    let input = KeyboardInput::named(NamedKey::ArrowRight, ElementState::Pressed);
    app.keyboard_input(&path(".bar"), input).unwrap();
    let bar = app.ui().find(&path(".bar")).unwrap();
    let arranged = log.take();
    assert!(arranged.contains(&bar));
    let bar_path = app.ui().path_of(bar).unwrap().to_string();
    for id in arranged {
        let path = app.ui().path_of(id).unwrap().to_string();
        assert!(path.starts_with(&bar_path), "{path}");
    }
}

// Accessibility.

fn node(app: &mut App) -> accesskit::Node {
    let id = app.ui().find(&path(BAR)).unwrap();
    let window = window(app);
    app.set_accessibility_active(window, false).unwrap();
    app.set_accessibility_active(window, true).unwrap();
    let update = app.accessibility_update(window).unwrap();
    let node = update
        .nodes
        .into_iter()
        .find(|(node, _)| node.0 == id.as_u64());
    node.unwrap().1
}

fn action(app: &mut App, action: accesskit::Action, data: Option<accesskit::ActionData>) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(app.ui().find(&path(BAR)).unwrap().as_u64()),
        data,
    };
    let window = window(app);
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn accessibility_node() {
    let mut app = app(Host {
        is_vertical: true,
        range: Some(-10..=20),
        value: Some(5),
        ..Host::default()
    });
    let node = node(&mut app);
    assert_eq!(node.role(), accesskit::Role::ScrollBar);
    assert_eq!(node.orientation(), Some(accesskit::Orientation::Vertical));
    assert_eq!(node.numeric_value(), Some(5.0));
    assert_eq!(node.min_numeric_value(), Some(-10.0));
    assert_eq!(node.max_numeric_value(), Some(20.0));
    assert_eq!(node.numeric_value_step(), Some(5.0));
    // The parts have no nodes.
    assert!(node.children().is_empty());
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(!tree.contains("Button"), "{tree}");
}

#[test]
fn accessibility_update_is_sent_when_value_changes() {
    let mut app = app(Host::default());
    node(&mut app);
    press_key(&mut app, NamedKey::ArrowRight);
    let window = window(&app);
    let update = app.accessibility_update(window).unwrap();
    let values: Vec<_> = update
        .nodes
        .iter()
        .map(|(_, node)| node.numeric_value())
        .collect();
    assert_eq!(values, [Some(5.0)]);
}

#[traced_test]
#[test]
fn accessibility_actions() {
    let number = |value| Some(accesskit::ActionData::NumericValue(value));
    let mut app = app(Host::default());
    accessibility_tree(&mut app, &path(".#0"));
    action(&mut app, accesskit::Action::Increment, None);
    assert_eq!(value(&app), 5);
    action(&mut app, accesskit::Action::SetValue, number(41.6));
    assert_eq!(value(&app), 42);
    action(&mut app, accesskit::Action::Decrement, None);
    assert_eq!(value(&app), 37);
    action(&mut app, accesskit::Action::SetValue, number(1e100));
    assert_eq!(value(&app), 100);
    assert_eq!(take_changes(&mut app), [5, 42, 37, 100]);

    action(&mut app, accesskit::Action::SetValue, number(f64::NAN));
    assert!(logs_contain("invalid value of a scroll bar: NaN"));
    action(&mut app, accesskit::Action::SetValue, None);
    assert!(logs_contain("unexpected data of SetValue: None"));
    action(&mut app, accesskit::Action::Increment, number(1.0));
    assert!(logs_contain("unexpected data of Increment"));
    action(&mut app, accesskit::Action::Click, None);
    assert!(logs_contain("unsupported action of a scroll bar: Click"));
    assert_eq!(value(&app), 100);
}

// Binding.

/// Builds a scroll bar bound to its field.
#[derive(Debug, Clone, Default, Widget)]
struct Bound {
    value: i32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Bound {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let bar = horizontal_bar().bind_value(ctx, bind!(self.value))?;
        Ok(Window::new("test")
            .with_child(bar.with_key("bar").arc())?
            .arc()
            .into())
    }
}

#[test]
fn value_is_bound() {
    let mut app = test_app(Bound {
        value: 30,
        ..Bound::default()
    })
    .unwrap();
    assert_eq!(value(&app), 30);
    press_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(value(&app), 35);
    let root = app.ui().root();
    let bound = app.ui().widget(root).unwrap().downcast_ref::<Bound>();
    assert_eq!(bound.unwrap().value, 35);
}

#[traced_test]
#[test]
fn bound_value_out_of_range_is_rejected() {
    let bound = Bound {
        value: 101,
        ..Bound::default()
    };
    let app = test_app(bound).unwrap();
    assert!(app.ui().find(&path(BAR)).is_none());
    assert!(logs_contain(
        "value of a scroll bar is not in the range 0..=100: 101"
    ));
}
