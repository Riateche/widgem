use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        input::{FocusReason, KeyboardInput},
        key::{Key, KeyPath},
        style::WidgetWithStyle,
        system::ScrollRequest,
        test_widgets::{Proxy, UpdateForTests, log_builds, mouse_button, test_app},
        tree::WidgetId,
        types::{Point, PpxSuffix, Size},
        widgets::{Block, Button, Window},
    },
    derive_more::Debug,
    tiny_skia::{Color, Pixmap},
    winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::NamedKey,
    },
};

/// Path of the scroll area built by `Host`.
const AREA: &str = ".#0.area";

/// Width of a vertical scroll bar and height of a horizontal one in the built-in theme.
const BAR: i32 = 14;

/// The smallest length of a scroll bar in the built-in theme.
const BAR_MIN_LENGTH: i32 = 52;

/// Height of a line of text in the built-in theme: the distance of a line
/// scrolled with the mouse wheel.
const LINE: i32 = 18;

/// Makes a widget take extra space along both axes.
const EXPANDING: &str = "size-policy-x: expanding; size-policy-y: expanding;";

/// Builds a window with a scroll area that shows a button.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    /// Size of the content. 300x400 if it's `None`.
    content_size: Option<(i32, i32)>,
    content_css: &'static str,
    area_css: &'static str,
    x_policy: ScrollBarPolicy,
    y_policy: ScrollBarPolicy,
    forbids_expand_x: bool,
    /// The specified position of the content.
    scroll: Option<(i32, i32)>,
    /// Whether `scroll_y` is bound to `bound_y`.
    is_bound: bool,
    bound_y: i32,
    /// Whether the changes of the position are not handled, so the host
    /// is not built again when the content is scrolled.
    ignores_changes: bool,
    /// Whether a widget that is 100 pixels high is placed below the scroll area.
    has_widget_below: bool,
    /// Whether the scroll area is in two containers (`.0.outer.inner.area`).
    is_nested: bool,
    /// What has happened: `x=1` and `y=1` for the changes of the position,
    /// `x?1` and `y?1` for the requested changes, `clicked` for the content.
    log: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn x_changed(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.log.push(format!("x={}", event.data()));
        Ok(())
    }

    fn y_changed(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.log.push(format!("y={}", event.data()));
        Ok(())
    }

    fn x_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.log.push(format!("x?{}", event.data()));
        Ok(())
    }

    fn y_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.log.push(format!("y?{}", event.data()));
        Ok(())
    }

    fn clicked(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.log.push("clicked".into());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let (width, height) = self.content_size.unwrap_or((300, 400));
        let css = format!("width: {width}px; height: {height}px; {}", self.content_css);
        let content = Button::new("content")
            .with_style(css)
            .on_triggered(ctx, Self::clicked);
        let mut area = ScrollArea::new(content.arc())
            .with_x_policy(self.x_policy)
            .with_y_policy(self.y_policy)
            .with_allow_expand_x(!self.forbids_expand_x)
            .with_style(self.area_css);
        if !self.ignores_changes {
            area = area
                .on_scroll_x_changed(ctx, Self::x_changed)
                .on_scroll_y_changed(ctx, Self::y_changed);
        }
        if let Some((x, y)) = self.scroll {
            area = area
                .with_scroll_x(x)
                .with_scroll_y(y)
                .on_scroll_x_change_requested(ctx, Self::x_change_requested)
                .on_scroll_y_change_requested(ctx, Self::y_change_requested);
        }
        if self.is_bound {
            area = area.bind_scroll_y(ctx, bind!(self.bound_y));
        }
        let mut window = Window::new("test");
        window = if self.is_nested {
            let inner = Block::new().with_child(area.with_key("area").arc())?;
            let outer = Block::new().with_child(inner.with_key("inner").arc())?;
            window.with_child(outer.with_key("outer").arc())?
        } else {
            window.with_child(area.with_key("area").arc())?
        };
        if self.has_widget_below {
            let below = Block::new().with_style("height: 100px");
            window = window.with_child(below.with_key("below").arc())?;
        }
        Ok(window.arc().into())
    }
}

/// A host whose scroll area takes the whole window.
fn host() -> Host {
    Host {
        area_css: EXPANDING,
        ..Host::default()
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

/// Path of a child of the scroll area.
fn part(key: &Key) -> KeyPath {
    path(AREA).child(key.clone())
}

fn id(app: &App, path: &KeyPath) -> WidgetId {
    app.ui().find(path).unwrap()
}

fn window(app: &App) -> WidgetId {
    app.ui().find(&path(".#0")).unwrap()
}

fn resize(app: &mut App, width: i32, height: i32) {
    let size = Size::new(width.ppx(), height.ppx());
    let window = window(app);
    app.resized(window, Some(size)).unwrap();
}

/// Creates an application with a window of the specified size.
fn app(host: Host, width: i32, height: i32) -> App {
    let mut app = test_app(host).unwrap();
    resize(&mut app, width, height);
    app
}

fn tuple(rect: Rect) -> (i32, i32, i32, i32) {
    (
        rect.left().to_i32(),
        rect.top().to_i32(),
        rect.size_x().to_i32(),
        rect.size_y().to_i32(),
    )
}

/// Returns the position in the scroll area and the size of its child (x, y, width, height).
fn rect(app: &App, key: &Key) -> (i32, i32, i32, i32) {
    let geometry = app.ui().geometry(id(app, &part(key))).unwrap().unwrap();
    tuple(geometry.rect())
}

/// Returns the part of a child of the scroll area that is shown, in the coordinates
/// of the scroll area (x, y, width, height).
fn shown(app: &App, key: &Key) -> (i32, i32, i32, i32) {
    let geometry = app.ui().geometry(id(app, &part(key))).unwrap().unwrap();
    tuple(geometry.clip)
}

fn has_child(app: &App, key: &Key) -> bool {
    app.ui().find(&part(key)).is_some()
}

fn area(app: &App) -> &ScrollArea {
    app.ui().widget_at::<ScrollArea>(&path(AREA)).unwrap()
}

/// Returns the position of the content: `scroll_x` and `scroll_y` of the scroll area.
fn scroll(app: &App) -> (i32, i32) {
    (area(app).scroll_x(), area(app).scroll_y())
}

/// Returns the largest value and the value of a scroll bar.
fn bar(app: &App, key: &Key) -> (i32, i32) {
    let bar = app.ui().widget_at::<ScrollBar>(&part(key)).unwrap();
    assert_eq!(*bar.value_range().start(), 0);
    (*bar.value_range().end(), bar.value())
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap()
}

/// Changes the root widget and processes all events.
fn change_host(app: &mut App, change: impl FnOnce(&mut Host)) {
    let root = app.ui().root();
    change(host_mut(app));
    let (ui, system) = app.ui_and_system_mut();
    ui.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

/// What has happened since the previous call (see `Host::log`).
fn take_log(app: &mut App) -> Vec<String> {
    std::mem::take(&mut host_mut(app).log)
}

fn move_to(app: &mut App, x: i32, y: i32) {
    let pos = Point::new(x.ppx(), y.ppx());
    let window = window(app);
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

fn click(app: &mut App, x: i32, y: i32) {
    move_to(app, x, y);
    mouse_button(app, &path(AREA), ElementState::Pressed, MouseButton::Left);
    mouse_button(app, &path(AREA), ElementState::Released, MouseButton::Left);
}

fn wheel(app: &mut App, delta: MouseScrollDelta) {
    let window = window(app);
    app.mouse_wheel(window, DeviceId::dummy(), delta, TouchPhase::Moved)
        .unwrap();
}

/// Scrolls by lines with the mouse wheel. A positive number moves the content
/// to the right or down.
fn wheel_lines(app: &mut App, x: f32, y: f32) {
    wheel(app, MouseScrollDelta::LineDelta(x, y));
}

/// Scrolls by pixels, like a touchpad does.
fn wheel_pixels(app: &mut App, x: f64, y: f64) {
    wheel(
        app,
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y)),
    );
}

const HIDDEN: (i32, i32, i32, i32) = (0, 0, 0, 0);

// Building.

#[test]
fn defaults() {
    let area = ScrollArea::new(Block::new().arc());
    assert_eq!(area.x_policy(), ScrollBarPolicy::AsNeeded);
    assert_eq!(area.y_policy(), ScrollBarPolicy::AsNeeded);
    assert!(area.allow_expand_x());
    assert_eq!((area.scroll_x(), area.scroll_y()), (0, 0));
    assert!(!area.scroll_x.is_specified());
    assert!(!area.scroll_y.is_specified());
    assert_eq!(area.tag(), "ScrollArea");
}

#[test]
fn update_takes_properties_and_content() {
    let content = Block::new().arc();
    let mut persistent = ScrollArea::new(content.clone());

    let same = ScrollArea::new(content.clone());
    assert_eq!(
        persistent.update_for_tests(&same).unwrap(),
        UpdateFlags::empty()
    );

    let other = Block::new().arc();
    let flags = persistent
        .update_for_tests(&ScrollArea::new(other.clone()))
        .unwrap();
    assert_eq!(flags, UpdateFlags::data_modified);
    assert!(persistent.content().ptr_eq(&other));

    let new = ScrollArea::new(other.clone())
        .with_x_policy(ScrollBarPolicy::AlwaysOn)
        .with_y_policy(ScrollBarPolicy::AlwaysOff)
        .with_allow_expand_x(false)
        .with_scroll_x(3)
        .with_scroll_y(4);
    let flags = persistent.update_for_tests(&new).unwrap();
    assert_eq!(flags, UpdateFlags::data_modified);
    assert_eq!(persistent.x_policy(), ScrollBarPolicy::AlwaysOn);
    assert_eq!(persistent.y_policy(), ScrollBarPolicy::AlwaysOff);
    assert!(!persistent.allow_expand_x());
    assert_eq!((persistent.scroll_x(), persistent.scroll_y()), (3, 4));

    let flags = persistent
        .update_for_tests(&ScrollArea::new(other).with_style("width: 5px"))
        .unwrap();
    assert!(flags.contains(UpdateFlags::style_modified));
    assert_eq!(
        persistent.update_for_tests(&Block::new()),
        Err(TypeMismatch)
    );
}

#[test]
fn scroll_bars_are_built_according_to_policies() {
    use ScrollBarPolicy::{AlwaysOff, AlwaysOn, AsNeeded};
    for (x_policy, y_policy, forbids_expand_x, has_x, has_y) in [
        (AsNeeded, AsNeeded, false, true, true),
        (AlwaysOn, AlwaysOn, false, true, true),
        (AlwaysOff, AsNeeded, false, false, true),
        (AsNeeded, AlwaysOff, false, true, false),
        // The content cannot be wider than the shown part.
        (AsNeeded, AsNeeded, true, false, true),
        (AlwaysOn, AsNeeded, true, true, true),
    ] {
        let app = app(
            Host {
                x_policy,
                y_policy,
                forbids_expand_x,
                ..host()
            },
            200,
            200,
        );
        let context = format!("{x_policy:?} {y_policy:?} {forbids_expand_x}");
        assert_eq!(has_child(&app, &BAR_X), has_x, "{context}");
        assert_eq!(has_child(&app, &BAR_Y), has_y, "{context}");
    }
}

#[test]
fn scroll_bars_cannot_be_focused() {
    let app = app(host(), 200, 200);
    let focusable: Vec<WidgetId> = app.ui().focusable_widgets(window(&app)).collect();
    assert_eq!(focusable, [id(&app, &part(&CONTENT))]);
}

// Geometry.

#[test]
fn content_that_fits_has_no_scroll_bars() {
    let app = app(host(), 300, 400);
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (0, 0));
}

#[test]
fn vertical_scroll_bar_is_shown_when_content_is_too_high() {
    let app = app(host(), 320, 200);
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (0, 0, 300, 200));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), (320 - BAR, 0, BAR, 200));
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (200, 0));
}

#[test]
fn horizontal_scroll_bar_is_shown_when_content_is_too_wide() {
    let app = app(host(), 200, 420);
    assert_eq!(shown(&app, &CONTENT), (0, 0, 200, 400));
    assert_eq!(rect(&app, &BAR_X), (0, 420 - BAR, 200, BAR));
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);
    assert_eq!(bar(&app, &BAR_X), (100, 0));
    assert_eq!(bar(&app, &BAR_Y), (0, 0));
}

#[test]
fn both_scroll_bars_leave_the_corner_empty() {
    let app = app(host(), 200, 200);
    let viewport = 200 - BAR;
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (0, 0, viewport, viewport));
    assert_eq!(rect(&app, &BAR_X), (0, viewport, viewport, BAR));
    assert_eq!(rect(&app, &BAR_Y), (viewport, 0, BAR, viewport));
    assert_eq!(bar(&app, &BAR_X), (300 - viewport, 0));
    assert_eq!(bar(&app, &BAR_Y), (400 - viewport, 0));
}

#[test]
fn scroll_bar_can_be_needed_because_of_the_other_one() {
    // The content fits horizontally until the vertical scroll bar takes its space.
    let app = app(host(), 300, 390);
    assert_eq!(rect(&app, &BAR_X), (0, 390 - BAR, 300 - BAR, BAR));
    assert_eq!(rect(&app, &BAR_Y), (300 - BAR, 0, BAR, 390 - BAR));
    assert_eq!(bar(&app, &BAR_X), (BAR, 0));
    assert_eq!(bar(&app, &BAR_Y), (10 + BAR, 0));
}

#[test]
fn scroll_bars_that_are_always_on_are_shown_without_range() {
    let always_on = Host {
        x_policy: ScrollBarPolicy::AlwaysOn,
        y_policy: ScrollBarPolicy::AlwaysOn,
        ..host()
    };
    let app = app(always_on, 400, 500);
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(rect(&app, &BAR_X), (0, 500 - BAR, 400 - BAR, BAR));
    assert_eq!(rect(&app, &BAR_Y), (400 - BAR, 0, BAR, 500 - BAR));
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (0, 0));
}

#[test]
fn content_is_scrolled_without_scroll_bars() {
    let always_off = Host {
        x_policy: ScrollBarPolicy::AlwaysOff,
        y_policy: ScrollBarPolicy::AlwaysOff,
        ..host()
    };
    let mut app = app(always_off, 200, 200);
    assert_eq!(shown(&app, &CONTENT), (0, 0, 200, 200));

    move_to(&mut app, 50, 50);
    wheel_pixels(&mut app, -1000.0, -1000.0);
    assert_eq!(scroll(&app), (100, 200));
    assert_eq!(rect(&app, &CONTENT), (-100, -200, 300, 400));
}

#[test]
fn content_does_not_expand_horizontally_if_it_is_not_allowed() {
    let mut app = app(
        Host {
            forbids_expand_x: true,
            ..host()
        },
        200,
        200,
    );
    // The content takes the width that the vertical scroll bar leaves.
    assert_eq!(rect(&app, &CONTENT), (0, 0, 200 - BAR, 400));
    assert_eq!(rect(&app, &BAR_Y), (200 - BAR, 0, BAR, 200));
    assert_eq!(bar(&app, &BAR_Y), (200, 0));

    move_to(&mut app, 50, 50);
    wheel_pixels(&mut app, -50.0, -50.0);
    assert_eq!(scroll(&app), (0, 50));

    // A scroll bar that is always on is shown, but there is nothing to scroll.
    change_host(&mut app, |host| host.x_policy = ScrollBarPolicy::AlwaysOn);
    assert_eq!(rect(&app, &CONTENT), (0, -50, 200 - BAR, 400));
    assert_eq!(rect(&app, &BAR_X), (0, 200 - BAR, 200 - BAR, BAR));
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (200 + BAR, 50));
}

#[test]
fn expanding_content_takes_the_shown_area() {
    let mut app = app(
        Host {
            content_css: EXPANDING,
            ..host()
        },
        500,
        600,
    );
    assert_eq!(rect(&app, &CONTENT), (0, 0, 500, 600));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);

    // It's not smaller than its preferred size.
    resize(&mut app, 500, 200);
    assert_eq!(rect(&app, &CONTENT), (0, 0, 500 - BAR, 400));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(bar(&app, &BAR_Y), (200, 0));
}

#[test]
fn padding_and_border_are_around_content_and_scroll_bars() {
    let app = app(
        Host {
            area_css: "size-policy-x: expanding; size-policy-y: expanding; \
                       padding: 10px; border: 2px solid #000000;",
            ..host()
        },
        224,
        224,
    );
    let viewport = 200 - BAR;
    assert_eq!(rect(&app, &CONTENT), (12, 12, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (12, 12, viewport, viewport));
    assert_eq!(rect(&app, &BAR_X), (12, 12 + viewport, viewport, BAR));
    assert_eq!(rect(&app, &BAR_Y), (12 + viewport, 12, BAR, viewport));
    assert_eq!(bar(&app, &BAR_X), (300 - viewport, 0));
    assert_eq!(bar(&app, &BAR_Y), (400 - viewport, 0));
}

#[test]
fn preferred_size_is_the_size_of_content() {
    let mut app = test_app(host()).unwrap();
    let area = id(&app, &path(AREA));
    let (ui, system) = app.ui_and_system_mut();
    let hints = ui.size_hint(system, area, None).unwrap();
    assert_eq!(hints.preferred, Size::new(300.ppx(), 400.ppx()));
    let min = (BAR + BAR_MIN_LENGTH).ppx();
    assert_eq!(hints.min, Size::new(min, min));
    // The window has its preferred size.
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);
}

#[test]
fn preferred_size_includes_scroll_bars_that_are_always_on() {
    let mut app = test_app(Host {
        x_policy: ScrollBarPolicy::AlwaysOn,
        y_policy: ScrollBarPolicy::AlwaysOn,
        ..host()
    })
    .unwrap();
    let area = id(&app, &path(AREA));
    let (ui, system) = app.ui_and_system_mut();
    let hints = ui.size_hint(system, area, None).unwrap();
    assert_eq!(
        hints.preferred,
        Size::new((300 + BAR).ppx(), (400 + BAR).ppx())
    );
    let min = (BAR + BAR_MIN_LENGTH).ppx();
    assert_eq!(hints.min, Size::new(min, min));
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (0, 0));
}

/// Returns the minimal size of the scroll area that `host` builds.
fn min_size(host: Host) -> (i32, i32) {
    let mut app = test_app(host).unwrap();
    let area = id(&app, &path(AREA));
    let (ui, system) = app.ui_and_system_mut();
    let min = ui.size_hint(system, area, None).unwrap().min;
    (min.x().to_i32(), min.y().to_i32())
}

#[test]
fn min_size_is_made_of_scroll_bars_that_can_be_shown() {
    use ScrollBarPolicy::{AlwaysOff, AlwaysOn, AsNeeded};
    // It doesn't depend on the content, but it's not larger than the preferred size.
    let both = (BAR_MIN_LENGTH + BAR, BAR + BAR_MIN_LENGTH);
    assert_eq!(min_size(host()), both);
    let large = Host {
        content_size: Some((1000, 2000)),
        ..host()
    };
    assert_eq!(min_size(large), both);
    let small = Host {
        content_size: Some((10, 20)),
        ..host()
    };
    assert_eq!(min_size(small), (10, 20));

    let policies = |x_policy, y_policy| Host {
        x_policy,
        y_policy,
        ..host()
    };
    assert_eq!(min_size(policies(AlwaysOn, AlwaysOn)), both);
    assert_eq!(
        min_size(policies(AlwaysOff, AsNeeded)),
        (BAR, BAR_MIN_LENGTH)
    );
    assert_eq!(
        min_size(policies(AlwaysOn, AlwaysOff)),
        (BAR_MIN_LENGTH, BAR)
    );
    assert_eq!(min_size(policies(AlwaysOff, AlwaysOff)), (0, 0));
    // A horizontal scroll bar is not shown as needed if the content
    // is not allowed to be wider than the area.
    let narrow = Host {
        forbids_expand_x: true,
        ..host()
    };
    assert_eq!(min_size(narrow), (BAR, BAR_MIN_LENGTH));
}

#[test]
fn min_size_includes_padding_and_border_and_can_be_replaced_by_stylesheet() {
    let padded = Host {
        area_css: "padding: 10px; border: 2px solid black",
        ..host()
    };
    let bars = BAR_MIN_LENGTH + BAR;
    assert_eq!(min_size(padded), (bars + 24, bars + 24));
    let fixed = Host {
        area_css: "width: 20px; height: 30px",
        ..host()
    };
    assert_eq!(min_size(fixed), (20, 30));
}

#[test]
fn scroll_area_is_not_smaller_than_its_min_size_in_window_of_min_size() {
    let host = Host {
        has_widget_below: true,
        ..host()
    };
    // The widget below is 100 pixels high, and the smallest gap is 1 pixel.
    let min = BAR + BAR_MIN_LENGTH;
    let app = app(host, 200, min + 101);
    assert_eq!(rect(&app, &CONTENT).1, 0);
    let geometry = app.ui().geometry(id(&app, &path(AREA))).unwrap();
    let area = geometry.unwrap().rect();
    assert_eq!(area.size_y().to_i32(), min);
}

#[test]
fn ranges_follow_the_size_of_the_scroll_area() {
    let mut app = app(host(), 200, 200);
    assert_eq!(bar(&app, &BAR_Y), (400 - (200 - BAR), 0));

    resize(&mut app, 200, 300);
    assert_eq!(bar(&app, &BAR_X), (300 - (200 - BAR), 0));
    assert_eq!(bar(&app, &BAR_Y), (400 - (300 - BAR), 0));

    resize(&mut app, 400, 500);
    assert_eq!(bar(&app, &BAR_X), (0, 0));
    assert_eq!(bar(&app, &BAR_Y), (0, 0));
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);
}

// Scrolling.

#[test]
fn mouse_wheel_moves_content() {
    let mut app = app(host(), 200, 200);
    let viewport = 200 - BAR;
    move_to(&mut app, 50, 50);

    wheel_lines(&mut app, 0.0, -1.0);
    assert_eq!(scroll(&app), (0, LINE));
    assert_eq!(rect(&app, &CONTENT), (0, -LINE, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (0, 0, viewport, viewport));
    assert_eq!(bar(&app, &BAR_Y), (400 - viewport, LINE));
    assert_eq!(take_log(&mut app), ["y=18"]);

    wheel_lines(&mut app, -2.0, 1.0);
    assert_eq!(scroll(&app), (2 * LINE, 0));
    assert_eq!(rect(&app, &CONTENT), (-2 * LINE, 0, 300, 400));
    assert_eq!(bar(&app, &BAR_X), (300 - viewport, 2 * LINE));
    assert_eq!(take_log(&mut app), ["x=36", "y=0"]);

    wheel_pixels(&mut app, -7.4, -10.6);
    assert_eq!(scroll(&app), (2 * LINE + 7, 11));
}

#[test]
fn position_stays_in_range() {
    let mut app = app(host(), 200, 200);
    let viewport = 200 - BAR;
    move_to(&mut app, 50, 50);

    wheel_pixels(&mut app, -10000.0, -10000.0);
    assert_eq!(scroll(&app), (300 - viewport, 400 - viewport));
    assert_eq!(
        rect(&app, &CONTENT),
        (viewport - 300, viewport - 400, 300, 400)
    );
    take_log(&mut app);

    // Nothing changes at the end of the range.
    wheel_lines(&mut app, -1.0, -1.0);
    assert_eq!(take_log(&mut app), [] as [&str; 0]);

    wheel_pixels(&mut app, 10000.0, 10000.0);
    assert_eq!(scroll(&app), (0, 0));
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
}

#[test]
fn scroll_bar_moves_content() {
    let mut app = app(host(), 200, 200);
    let down = id(&app, &part(&BAR_Y).child("3 increase"));
    let center = |app: &App, id: WidgetId| {
        let rect = app.ui().rect_in_window(id).unwrap().unwrap();
        (
            (rect.left() + rect.size_x() / 2).to_i32(),
            (rect.top() + rect.size_y() / 2).to_i32(),
        )
    };
    let (x, y) = center(&app, down);
    click(&mut app, x, y);
    assert_eq!(scroll(&app), (0, 5));
    assert_eq!(rect(&app, &CONTENT), (0, -5, 300, 400));
    assert_eq!(take_log(&mut app), ["y=5"]);

    let right = id(&app, &part(&BAR_X).child("3 increase"));
    let (x, y) = center(&app, right);
    click(&mut app, x, y);
    assert_eq!(scroll(&app), (5, 5));
    assert_eq!(rect(&app, &CONTENT), (-5, -5, 300, 400));
    assert_eq!(take_log(&mut app), ["x=5"]);
}

#[test]
fn specified_position_is_shown_and_changes_are_requested() {
    let mut app = app(
        Host {
            scroll: Some((50, 1000)),
            ..host()
        },
        200,
        200,
    );
    let viewport = 200 - BAR;
    // A value outside of the range is treated as the closest value of the range.
    assert_eq!(scroll(&app), (50, 1000));
    assert_eq!(rect(&app, &CONTENT), (-50, viewport - 400, 300, 400));
    assert_eq!(bar(&app, &BAR_X), (300 - viewport, 50));
    assert_eq!(bar(&app, &BAR_Y), (400 - viewport, 400 - viewport));

    move_to(&mut app, 50, 50);
    wheel_lines(&mut app, -1.0, 1.0);
    let requested_y = 400 - viewport - LINE;
    assert_eq!(
        take_log(&mut app),
        [format!("x?{}", 50 + LINE), format!("y?{requested_y}")]
    );
    // The owner has not changed the position.
    assert_eq!(scroll(&app), (50, 1000));
    assert_eq!(rect(&app, &CONTENT), (-50, viewport - 400, 300, 400));

    change_host(&mut app, |host| host.scroll = Some((0, 20)));
    assert_eq!(rect(&app, &CONTENT), (0, -20, 300, 400));
    assert_eq!(bar(&app, &BAR_Y), (400 - viewport, 20));
    assert_eq!(take_log(&mut app), ["x=0", "y=20"]);
}

#[test]
fn position_can_be_bound() {
    let mut app = app(
        Host {
            is_bound: true,
            bound_y: 30,
            ..host()
        },
        200,
        200,
    );
    assert_eq!(rect(&app, &CONTENT), (0, -30, 300, 400));

    move_to(&mut app, 50, 50);
    wheel_lines(&mut app, 0.0, -1.0);
    assert_eq!(host_mut(&mut app).bound_y, 30 + LINE);
    assert_eq!(rect(&app, &CONTENT), (0, -30 - LINE, 300, 400));

    change_host(&mut app, |host| host.bound_y = 7);
    assert_eq!(scroll(&app), (0, 7));
    assert_eq!(rect(&app, &CONTENT), (0, -7, 300, 400));
}

#[test]
fn position_is_limited_when_content_shrinks() {
    let mut app = app(host(), 200, 200);
    let viewport = 200 - BAR;
    move_to(&mut app, 50, 50);
    wheel_pixels(&mut app, 0.0, -10000.0);
    assert_eq!(scroll(&app), (0, 400 - viewport));

    change_host(&mut app, |host| host.content_size = Some((300, 250)));
    assert_eq!(rect(&app, &CONTENT), (0, viewport - 250, 300, 250));
    assert_eq!(bar(&app, &BAR_Y), (250 - viewport, 250 - viewport));

    // Scrolling continues from the position that is shown.
    wheel_lines(&mut app, 0.0, 1.0);
    assert_eq!(scroll(&app), (0, 250 - viewport - LINE));
    assert_eq!(rect(&app, &CONTENT), (0, viewport - 250 + LINE, 300, 250));
}

// Clipping.

/// Creates a window of 300x200 with a scroll area in its upper half
/// that has no scroll bars.
fn app_with_widget_below() -> App {
    app(
        Host {
            area_css: "height: 100px; size-policy-x: expanding;",
            x_policy: ScrollBarPolicy::AlwaysOff,
            y_policy: ScrollBarPolicy::AlwaysOff,
            has_widget_below: true,
            ..Host::default()
        },
        300,
        200,
    )
}

#[test]
fn hidden_part_of_content_does_not_receive_mouse_events() {
    let mut app = app_with_widget_below();
    let content = id(&app, &part(&CONTENT));
    assert_eq!(rect(&app, &CONTENT), (0, 0, 300, 400));
    assert_eq!(shown(&app, &CONTENT), (0, 0, 300, 100));

    // The content continues under the widget below the scroll area.
    click(&mut app, 150, 150);
    assert_eq!(take_log(&mut app), [] as [&str; 0]);
    assert!(!app.ui().is_hovered(content).unwrap());

    click(&mut app, 150, 50);
    assert_eq!(take_log(&mut app), ["clicked"]);
    assert!(app.ui().is_hovered(content).unwrap());

    // The pointer leaves the content when it leaves the part that is shown.
    move_to(&mut app, 150, 150);
    assert!(!app.ui().is_hovered(content).unwrap());
}

#[test]
fn hidden_part_of_content_is_not_drawn() {
    let mut app = app(
        Host {
            content_css: "background: #ff0000; border: none;",
            ..host()
        },
        200,
        200,
    );
    let window = window(&app);
    let mut pixmap = Pixmap::new(200, 200).unwrap();
    app.draw_window(window, &mut pixmap).unwrap();
    let pixel = |x, y| {
        let color = pixmap.pixel(x, y).unwrap();
        [color.red(), color.green(), color.blue(), color.alpha()]
    };
    let viewport = (200 - BAR) as u32;
    assert_eq!(pixel(100, 100), [255, 0, 0, 255]);
    assert_eq!(pixel(viewport - 1, viewport - 1), [255, 0, 0, 255]);
    // Nothing is drawn between the scroll bars.
    let white = Color::WHITE.to_color_u8();
    let white = [white.red(), white.green(), white.blue(), white.alpha()];
    assert_eq!(pixel(viewport, viewport), white);
    assert_eq!(pixel(199, 199), white);
}

// Updates.

#[test]
fn scroll_area_is_built_again_only_when_its_geometry_changes() {
    let silent = Host {
        ignores_changes: true,
        ..host()
    };
    let mut app = app(silent, 200, 200);
    let area = id(&app, &path(AREA));
    let builds = log_builds(app.ui_mut());
    // Number of times the scroll area was built since the previous call.
    let area_builds = || {
        let built = builds.take();
        built.into_iter().filter(|id| *id == area).count()
    };

    app.process_events().unwrap();
    assert_eq!(area_builds(), 0);

    // The scroll area has handled an event. Only the position of the content
    // changes in the layout, so it's not built again after that.
    move_to(&mut app, 50, 50);
    wheel_lines(&mut app, 0.0, -1.0);
    assert_eq!(scroll(&app), (0, LINE));
    assert_eq!(area_builds(), 1);

    resize(&mut app, 200, 250);
    assert_eq!(area_builds(), 1);

    resize(&mut app, 200, 250);
    assert_eq!(area_builds(), 0);
}

// Arrangement.

fn plan_input(width: i32, height: i32) -> PlanInput {
    PlanInput {
        area: Rect::from_xywh(0.ppx(), 0.ppx(), width.ppx(), height.ppx()),
        x_policy: ScrollBarPolicy::AsNeeded,
        y_policy: ScrollBarPolicy::AsNeeded,
        allow_expand_x: true,
        bar_x_height: 10.ppx(),
        bar_y_width: 10.ppx(),
        content_width: 100.ppx(),
        expanding_x: false,
        expanding_y: false,
        scroll_x: 0,
        scroll_y: 0,
    }
}

/// Arranges a content whose preferred height is 100.
fn fixed_plan(input: &PlanInput) -> Plan {
    plan(input, &mut |_| 100.ppx())
}

/// Returns whether the horizontal and the vertical scroll bars are shown.
fn bars(plan: &Plan) -> (bool, bool) {
    (!plan.bar_x.is_empty(), !plan.bar_y.is_empty())
}

#[test]
fn plan_shows_scroll_bars_as_needed() {
    for (width, height, expected) in [
        (100, 100, (false, false)),
        (150, 150, (false, false)),
        (99, 99, (true, true)),
        // A scroll bar takes the space that the content needs along the other axis.
        (99, 100, (true, true)),
        (100, 99, (true, true)),
        (105, 99, (true, true)),
        (99, 105, (true, true)),
        (110, 99, (false, true)),
        (99, 110, (true, false)),
    ] {
        let plan = fixed_plan(&plan_input(width, height));
        assert_eq!(bars(&plan), expected, "{width}x{height}");
    }
}

#[test]
fn plan_follows_policies() {
    use ScrollBarPolicy::{AlwaysOff, AlwaysOn, AsNeeded};
    for (x_policy, y_policy, width, height, expected) in [
        (AlwaysOn, AlwaysOn, 200, 200, (true, true)),
        (AlwaysOff, AlwaysOff, 50, 50, (false, false)),
        // A scroll bar that is always on takes space.
        (AlwaysOn, AsNeeded, 200, 105, (true, true)),
        (AlwaysOn, AsNeeded, 200, 110, (true, false)),
        (AsNeeded, AlwaysOn, 105, 200, (true, true)),
        (AsNeeded, AlwaysOn, 110, 200, (false, true)),
        // A scroll bar that is always off doesn't.
        (AlwaysOff, AsNeeded, 50, 100, (false, false)),
        (AlwaysOff, AsNeeded, 50, 99, (false, true)),
        (AsNeeded, AlwaysOff, 100, 50, (false, false)),
        (AsNeeded, AlwaysOff, 99, 50, (true, false)),
    ] {
        let input = PlanInput {
            x_policy,
            y_policy,
            ..plan_input(width, height)
        };
        let plan = fixed_plan(&input);
        let context = format!("{x_policy:?} {y_policy:?} {width}x{height}");
        assert_eq!(bars(&plan), expected, "{context}");
    }
}

#[test]
fn plan_places_parts() {
    let input = PlanInput {
        area: Rect::from_xywh(5.ppx(), 7.ppx(), 60.ppx(), 80.ppx()),
        scroll_x: 20,
        scroll_y: 1000,
        ..plan_input(0, 0)
    };
    let plan = fixed_plan(&input);
    let rect = |x: i32, y: i32, width: i32, height: i32| {
        Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx())
    };
    assert_eq!(plan.viewport, rect(5, 7, 50, 70));
    // The vertical position is limited by the height of the content.
    assert_eq!(plan.content, rect(5 - 20, 7 - 30, 100, 100));
    assert_eq!(plan.bar_x, rect(5, 77, 50, 10));
    assert_eq!(plan.bar_y, rect(55, 7, 10, 70));

    let negative = PlanInput {
        scroll_x: -5,
        scroll_y: -5,
        ..input
    };
    assert_eq!(fixed_plan(&negative).content, rect(5, 7, 100, 100));
}

#[test]
fn plan_gives_content_the_height_for_its_width() {
    // The area of the content is 10000 pixels, like a text that is wrapped.
    let mut wrapped = |width: PhysicalPixels| (10000 / width.to_i32()).ppx();
    let size = |plan: &Plan| {
        (
            plan.content.size_x().to_i32(),
            plan.content.size_y().to_i32(),
        )
    };

    // The content has its preferred width.
    let wide = plan(&plan_input(80, 200), &mut wrapped);
    assert_eq!(size(&wide), (100, 100));
    assert_eq!(bars(&wide), (true, false));

    // The content is as wide as the shown part.
    let input = PlanInput {
        allow_expand_x: false,
        x_policy: ScrollBarPolicy::AlwaysOff,
        ..plan_input(80, 200)
    };
    let narrow = plan(&input, &mut wrapped);
    assert_eq!(size(&narrow), (80, 125));
    assert_eq!(bars(&narrow), (false, false));

    // The vertical scroll bar makes the content narrower and higher.
    let low = plan(
        &PlanInput {
            area: Rect::from_xywh(0.ppx(), 0.ppx(), 80.ppx(), 100.ppx()),
            ..input
        },
        &mut wrapped,
    );
    assert_eq!(size(&low), (70, 142));
    assert_eq!(bars(&low), (false, true));
}

#[test]
fn plan_expands_content_that_takes_extra_space() {
    let input = PlanInput {
        expanding_x: true,
        expanding_y: true,
        ..plan_input(150, 160)
    };
    let plan = fixed_plan(&input);
    assert_eq!(plan.content, input.area);
    assert_eq!(bars(&plan), (false, false));

    // The content is not wider than the shown part because of the scroll bar.
    let low = fixed_plan(&PlanInput {
        area: Rect::from_xywh(0.ppx(), 0.ppx(), 150.ppx(), 50.ppx()),
        ..input
    });
    assert_eq!(low.content.size_x().to_i32(), 140);
    assert_eq!(low.content.size_y().to_i32(), 100);
    assert_eq!(bars(&low), (false, true));
}

#[test]
fn plan_keeps_scroll_bars_inside_small_area() {
    let input = PlanInput {
        x_policy: ScrollBarPolicy::AlwaysOn,
        y_policy: ScrollBarPolicy::AlwaysOn,
        ..plan_input(4, 6)
    };
    let plan = fixed_plan(&input);
    assert!(plan.viewport.is_empty());
    assert!(input.area.contains_rect(plan.viewport));
    assert_eq!(plan.bar_x.size_y().to_i32(), 6);
    assert_eq!(plan.bar_y.size_x().to_i32(), 4);
}

// Showing widgets.

#[test]
fn scroll_delta_shows_as_much_as_possible() {
    // The shown part is from 10 to 110.
    for (start, end, expected) in [
        // It's already shown.
        (10, 110, 0),
        (40, 60, 0),
        // It's moved to the closest edge.
        (0, 20, -10),
        (-50, -30, -60),
        (100, 120, 10),
        (200, 220, 110),
        // It's larger than the shown part: the shown part stays inside of it.
        (0, 150, 0),
        (10, 300, 0),
        (-300, 110, 0),
        // Otherwise its closest edge is moved to the edge of the shown part.
        (50, 300, 40),
        (-300, 60, -50),
        (200, 500, 190),
        (-500, -200, -310),
    ] {
        assert_eq!(
            scroll_delta(start, end, 10, 110),
            expected,
            "{start}..{end}"
        );
    }
}

/// Creates a window of the specified size with a scroll area (`AREA`)
/// that takes the whole window and shows `content`.
fn content_app(content: WidgetArc, width: i32, height: i32) -> App {
    let area = ScrollArea::new(content).with_style(EXPANDING);
    let window = Window::new("test")
        .with_child(area.with_key("area").arc())
        .unwrap();
    app_of(Proxy::new(window.arc()), width, height)
}

fn app_of(root: impl Widget, width: i32, height: i32) -> App {
    let mut app = test_app(root).unwrap();
    resize(&mut app, width, height);
    app
}

/// A column of buttons of 120x60 with the keys from 0.
fn rows(count: i32) -> WidgetArc {
    let mut rows = Block::vertical();
    for row in 0..count {
        let button = Button::new("row").with_style("width: 120px; height: 60px");
        rows = rows.with_child(button.with_key(row).arc()).unwrap();
    }
    rows.arc()
}

/// Path of a button of `rows` that is the content of the scroll area.
fn row(index: i32) -> KeyPath {
    part(&CONTENT).child(index)
}

/// Whether no part of the widget is cut off.
fn is_fully_shown(app: &App, path: &KeyPath) -> bool {
    let geometry = app.ui().geometry(id(app, path)).unwrap().unwrap();
    // Both are in the coordinates of the parent.
    !geometry.rect().is_empty() && geometry.clip == geometry.rect()
}

fn focus(app: &mut App, path: &KeyPath, reason: FocusReason) {
    let id = id(app, path);
    app.set_focus(id, reason).unwrap();
}

#[test]
fn widget_that_receives_focus_is_shown() {
    let mut app = content_app(rows(10), 200, 150);
    // The first button has the focus.
    assert_eq!(scroll(&app), (0, 0));
    assert!(is_fully_shown(&app, &row(0)));
    assert!(!is_fully_shown(&app, &row(9)));

    for reason in [FocusReason::Keyboard, FocusReason::Accessibility] {
        focus(&mut app, &row(9), reason);
        assert!(is_fully_shown(&app, &row(9)), "{reason:?}");
        assert!(!is_fully_shown(&app, &row(0)), "{reason:?}");
        let (_, limit) = scroll_limits_of(&app);
        assert_eq!(scroll(&app), (0, limit), "{reason:?}");

        focus(&mut app, &row(0), reason);
        assert!(is_fully_shown(&app, &row(0)), "{reason:?}");
    }
}

/// The largest values of `scroll_x` and `scroll_y`.
fn scroll_limits_of(app: &App) -> (i32, i32) {
    (bar(app, &BAR_X).0, bar(app, &BAR_Y).0)
}

#[test]
fn widget_that_receives_focus_from_mouse_is_not_shown() {
    let mut app = content_app(rows(10), 200, 150);
    focus(&mut app, &row(9), FocusReason::Mouse);
    assert_eq!(scroll(&app), (0, 0));

    // A click on a button that is partly shown gives it the focus.
    let partly_shown = (0..10).find(|index| {
        let geometry = *app.ui().geometry(id(&app, &row(*index))).unwrap().unwrap();
        !geometry.clip.is_empty() && geometry.clip != geometry.rect()
    });
    let partly_shown = row(partly_shown.unwrap());
    let button = id(&app, &partly_shown);
    let top = app.ui().rect_in_window(button).unwrap().unwrap().top();
    click(&mut app, 50, top.to_i32() + 2);
    assert_eq!(app.ui().focused_widget(window(&app)), Some(button));
    assert_eq!(scroll(&app), (0, 0));
    assert!(!is_fully_shown(&app, &partly_shown));
}

#[test]
fn widget_that_receives_focus_automatically_is_not_shown() {
    // The only widget that can be focused is below the shown part.
    let content = Block::vertical()
        .with_child(
            Block::new()
                .with_style("height: 300px")
                .with_key("above")
                .arc(),
        )
        .unwrap()
        .with_child(Button::new("button").with_key("button").arc())
        .unwrap();
    let app = content_app(content.arc(), 200, 150);
    let button = id(&app, &part(&CONTENT).child("button"));
    assert_eq!(app.ui().focused_widget(window(&app)), Some(button));
    assert_eq!(scroll(&app), (0, 0));
}

#[test]
fn content_is_moved_as_little_as_possible() {
    let mut app = content_app(rows(10), 200, 150);
    focus(&mut app, &row(5), FocusReason::Keyboard);
    // The button is at the bottom of the shown part.
    let (_, y) = scroll(&app);
    assert!(is_fully_shown(&app, &row(5)));
    assert!(!is_fully_shown(&app, &row(6)));

    // A widget that is shown doesn't move the content.
    focus(&mut app, &row(4), FocusReason::Keyboard);
    assert_eq!(scroll(&app), (0, y));

    // The button is at the top of the shown part.
    focus(&mut app, &row(2), FocusReason::Keyboard);
    assert!(scroll(&app).1 < y);
    assert!(is_fully_shown(&app, &row(2)));
    assert!(!is_fully_shown(&app, &row(1)));
}

#[test]
fn tab_key_shows_next_widget() {
    let mut app = content_app(rows(10), 200, 150);
    let window = window(&app);
    for index in 1..10 {
        let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
        app.window_keyboard_input(window, tab).unwrap();
        assert_eq!(app.ui().focused_widget(window), Some(id(&app, &row(index))));
        assert!(is_fully_shown(&app, &row(index)), "{index}");
    }
    // The focus returns to the first button.
    let tab = KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    app.window_keyboard_input(window, tab).unwrap();
    assert_eq!(scroll(&app), (0, 0));
}

#[test]
fn widget_in_nested_scroll_areas_is_shown() {
    // The inner scroll area is below the part of the outer one that is shown.
    // Its scroll bar leaves enough space for the width of the buttons.
    let inner = ScrollArea::new(rows(10)).with_style("width: 160px; height: 100px");
    let content = Block::vertical()
        .with_child(
            Block::new()
                .with_style("height: 300px")
                .with_key("above")
                .arc(),
        )
        .unwrap()
        .with_child(inner.with_key("inner").arc())
        .unwrap();
    let mut app = content_app(content.arc(), 200, 150);
    let inner = part(&CONTENT).child("inner");
    let row = |index: i32| inner.clone().child(CONTENT.clone()).child(index);
    assert!(!is_fully_shown(&app, &row(0)));

    focus(&mut app, &row(9), FocusReason::Keyboard);
    assert!(is_fully_shown(&app, &row(9)));
    let inner_area = app.ui().widget_at::<ScrollArea>(&inner).unwrap();
    assert!(inner_area.scroll_y() > 0);
    assert!(scroll(&app).1 > 0);

    // Only the inner scroll area has to move its content.
    let outer_scroll = scroll(&app);
    focus(&mut app, &row(0), FocusReason::Keyboard);
    assert!(is_fully_shown(&app, &row(0)));
    let inner_area = app.ui().widget_at::<ScrollArea>(&inner).unwrap();
    assert_eq!(inner_area.scroll_y(), 0);
    assert_eq!(scroll(&app), outer_scroll);
}

/// Builds a button of 300x400 and asks to show `rect` (x, y, width, height),
/// a part of this widget, when the button is triggered.
#[derive(Debug, Clone, Widget)]
struct Beacon {
    #[property(required, copy)]
    rect: Property<(i32, i32, i32, i32)>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Beacon {
    fn triggered(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        let (x, y, width, height) = self.rect();
        let rect = Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx());
        event.system().scroll_to_rect(rect);
        Ok(())
    }
}

impl Build for Beacon {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let button = Button::new("beacon")
            .with_style("width: 300px; height: 400px")
            .on_triggered(ctx, Self::triggered);
        Ok(button.arc().into())
    }
}

/// The space that is shown around a part that the content is scrolled to.
const MARGIN: i32 = 3;

#[test]
fn widget_asks_to_show_its_part() {
    let mut app = content_app(Beacon::new((250, 350, 20, 20)).arc(), 200, 200);
    let viewport = 200 - BAR;
    click(&mut app, 50, 50);
    // The part is shown with the margin after it.
    let (x, y) = (270 + MARGIN - viewport, 370 + MARGIN - viewport);
    assert_eq!(scroll(&app), (x, y));
    assert_eq!(rect(&app, &CONTENT), (-x, -y, 300, 400));

    // The part is shown now.
    click(&mut app, 50, 50);
    assert_eq!(scroll(&app), (x, y));
}

#[test]
fn part_before_shown_part_is_moved_to_its_start() {
    let mut app = content_app(Beacon::new((10, 20, 30, 30)).arc(), 200, 200);
    move_to(&mut app, 50, 50);
    wheel_pixels(&mut app, -10000.0, -10000.0);
    assert_eq!(scroll(&app), scroll_limits_of(&app));

    click(&mut app, 50, 50);
    // The margin is before the part.
    assert_eq!(scroll(&app), (10 - MARGIN, 20 - MARGIN));
}

#[test]
fn margin_gives_way_to_part_that_fills_shown_part() {
    // The shown part is 186 wide and high: a margin of 1 fits at each side
    // horizontally, and no margin fits vertically.
    let viewport = 200 - BAR;
    let part = (50, 60, viewport - 2, viewport);
    let mut app = content_app(Beacon::new(part).arc(), 200, 200);
    click(&mut app, 50, 50);
    assert_eq!(scroll(&app), (49, 60));
}

#[test]
fn part_outside_of_content_moves_content_to_its_end() {
    let mut app = content_app(Beacon::new((1000, -1000, 20, 20)).arc(), 200, 200);
    click(&mut app, 50, 50);
    assert_eq!(scroll(&app), (scroll_limits_of(&app).0, 0));
}

#[test]
fn request_to_show_is_a_change_request_when_position_is_specified() {
    let mut app = app(
        Host {
            scroll: Some((0, 0)),
            ..host()
        },
        200,
        200,
    );
    let content = id(&app, &part(&CONTENT));
    app.system_mut().request_scroll(ScrollRequest {
        widget: content,
        rect: Some(Rect::from_xywh(250.ppx(), 0.ppx(), 20.ppx(), 20.ppx())),
        only_closest: false,
    });
    app.process_events().unwrap();
    let viewport = 200 - BAR;
    assert_eq!(
        take_log(&mut app),
        [format!("x?{}", 270 + MARGIN - viewport)]
    );
    assert_eq!(scroll(&app), (0, 0));
}

#[test]
fn request_for_widget_outside_of_layout_is_ignored() {
    let mut app = app(host(), 200, 200);
    let root = app.ui().root();
    for widget in [root, WidgetId::for_tests(1000)] {
        app.system_mut().request_scroll(ScrollRequest {
            widget,
            rect: None,
            only_closest: false,
        });
        app.process_events().unwrap();
        assert_eq!(scroll(&app), (0, 0));
    }
}

#[test]
fn content_stays_when_focus_does_not_move() {
    let mut app = content_app(rows(10), 200, 150);
    focus(&mut app, &row(9), FocusReason::Keyboard);
    move_to(&mut app, 50, 50);
    wheel_pixels(&mut app, 0.0, 10000.0);
    assert_eq!(scroll(&app), (0, 0));

    // The widget has the focus already.
    focus(&mut app, &row(9), FocusReason::Keyboard);
    assert_eq!(scroll(&app), (0, 0));

    let window = window(&app);
    app.window_focus_changed(window, false).unwrap();
    app.window_focus_changed(window, true).unwrap();
    assert_eq!(scroll(&app), (0, 0));
}

// Width that depends on the height.

/// Returns the size of the scroll area.
fn area_size(app: &App) -> (i32, i32) {
    let geometry = app.ui().geometry(id(app, &path(AREA))).unwrap().unwrap();
    (geometry.size.x().to_i32(), geometry.size.y().to_i32())
}

#[test]
fn area_gets_width_of_vertical_scroll_bar_when_its_height_is_restricted() {
    // The scroll area doesn't take extra space.
    let mut app = app(Host::default(), 500, 200);
    assert_eq!(area_size(&app), (300 + BAR, 200));
    assert_eq!(shown(&app, &CONTENT), (0, 0, 300, 200));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), (300, 0, BAR, 200));

    // The content fits, so the scroll bar is not needed.
    resize(&mut app, 500, 400);
    assert_eq!(area_size(&app), (300, 400));
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);

    // The window doesn't have the space for the scroll bar.
    resize(&mut app, 310, 200);
    assert_eq!(area_size(&app), (310, 200));
    assert_eq!(rect(&app, &BAR_X), (0, 200 - BAR, 310 - BAR, BAR));
    assert_eq!(rect(&app, &BAR_Y), (310 - BAR, 0, BAR, 200 - BAR));
}

#[test]
fn area_in_containers_gets_width_of_vertical_scroll_bar() {
    let host = Host {
        is_nested: true,
        ..Host::default()
    };
    let mut app = app(host, 500, 200);
    let size = |app: &App, path_in_window: &str| {
        let id = id(app, &path(path_in_window));
        let geometry = app.ui().geometry(id).unwrap().unwrap();
        (geometry.size.x().to_i32(), geometry.size.y().to_i32())
    };
    let paths = [".#0.outer", ".#0.outer.inner", ".#0.outer.inner.area"];
    for path in paths {
        assert_eq!(size(&app, path), (300 + BAR, 200), "{path}");
    }
    let bar_y = path(".#0.outer.inner.area").child(BAR_Y.clone());
    let bar_y = app.ui().geometry(id(&app, &bar_y)).unwrap().unwrap();
    assert_eq!(tuple(bar_y.rect()), (300, 0, BAR, 200));

    // The content fits, so the scroll bar is not needed.
    resize(&mut app, 500, 400);
    for path in paths {
        assert_eq!(size(&app, path), (300, 400), "{path}");
    }
}

#[test]
fn preferred_size_does_not_include_width_of_scroll_bar_shown_as_needed() {
    let mut app = app(Host::default(), 500, 200);
    assert_eq!(area_size(&app), (300 + BAR, 200));
    let (area, window) = (id(&app, &path(AREA)), window(&app));
    let (ui, system) = app.ui_and_system_mut();
    let hints = ui.size_hint(system, area, None).unwrap();
    assert_eq!(hints.preferred, Size::new(300.ppx(), 400.ppx()));
    let hints = ui.size_hint(system, window, None).unwrap();
    assert_eq!(hints.preferred, Size::new(300.ppx(), 400.ppx()));
}

#[test]
fn width_set_by_stylesheet_is_not_extended() {
    let host = Host {
        area_css: "width: 300px",
        ..Host::default()
    };
    let app = app(host, 500, 200);
    assert_eq!(area_size(&app), (300, 200));
    assert_eq!(rect(&app, &BAR_X), (0, 200 - BAR, 300 - BAR, BAR));
    assert_eq!(rect(&app, &BAR_Y), (300 - BAR, 0, BAR, 200 - BAR));
}

#[test]
fn width_is_not_extended_without_vertical_scroll_bar_shown_as_needed() {
    for y_policy in [ScrollBarPolicy::AlwaysOff, ScrollBarPolicy::AlwaysOn] {
        let host = Host {
            y_policy,
            ..Host::default()
        };
        let app = app(host, 500, 200);
        let bar = if y_policy == ScrollBarPolicy::AlwaysOn {
            BAR
        } else {
            0
        };
        // The scroll bar that is always shown is a part of the preferred width.
        assert_eq!(area_size(&app), (300 + bar, 200), "{y_policy:?}");
        assert_eq!(rect(&app, &BAR_X), HIDDEN, "{y_policy:?}");
    }
}

#[test]
fn width_for_height_counts_horizontal_scroll_bar_that_is_always_shown() {
    let host = Host {
        content_size: Some((300, 190)),
        x_policy: ScrollBarPolicy::AlwaysOn,
        // The horizontal scroll bar takes extra space.
        area_css: "size-policy-x: fixed",
        ..Host::default()
    };
    // The content fits in the window, but not above the horizontal scroll bar.
    let app = app(host, 500, 200);
    assert_eq!(area_size(&app), (300 + BAR, 200));
    assert_eq!(rect(&app, &BAR_X), (0, 200 - BAR, 300, BAR));
    assert_eq!(rect(&app, &BAR_Y), (300, 0, BAR, 200 - BAR));
    assert_eq!(bar(&app, &BAR_X), (0, 0));
}

#[test]
fn width_for_height_follows_content_when_hints_of_area_stay() {
    let host = Host {
        content_size: Some((300, 100)),
        area_css: "height: 200px",
        ..Host::default()
    };
    let mut app = app(host, 500, 300);
    assert_eq!(area_size(&app), (300, 200));
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);

    change_host(&mut app, |host| host.content_size = Some((300, 400)));
    assert_eq!(area_size(&app), (300 + BAR, 200));
    assert_eq!(rect(&app, &BAR_X), HIDDEN);
    assert_eq!(rect(&app, &BAR_Y), (300, 0, BAR, 200));

    change_host(&mut app, |host| host.content_size = Some((300, 150)));
    assert_eq!(area_size(&app), (300, 200));
    assert_eq!(rect(&app, &BAR_Y), HIDDEN);
}

#[tracing_test::traced_test]
#[test]
fn key_of_content_has_no_effect() {
    let area = ScrollArea::new(Button::new("content").arc());
    let children = crate::test_widgets::built_children(&area);
    assert!(children.contains_key(&ScrollArea::content_key()));
    assert!(!logs_contain("has no effect"));

    let area = ScrollArea::new(Button::new("content").with_key("other").arc());
    let children = crate::test_widgets::built_children(&area);
    let content = children.get(&ScrollArea::content_key()).unwrap();
    assert!(content.is::<Button>());
    assert!(!children.contains_key(&Key::from("other")));
    assert!(logs_contain(
        "the key of the widget has no effect here ignored=other used=0"
    ));
}
