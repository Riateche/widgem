use {
    super::*,
    crate::{
        app::App,
        build_context::BuildContext,
        event::{Event, event_queue},
        input::{FocusReason, MouseInputEvent},
        key::{Key, KeyPath},
        style::computed::Padding,
        system::Shortcut,
        test_widgets::{
            KeyCode, Proxy, UpdateForTests, accessibility_changes, accessibility_tree,
            built_children, key_input, log_builds, test_app_with_font,
        },
        tree::WidgetId,
        types::PpxSuffix,
        widget_ref::DynWidgetRef,
        widgets::{Block, Button, Text, TextArea, TextInput},
    },
    derive_more::Debug,
    tracing_test::traced_test,
    winit::{event::ElementState, keyboard::ModifiersState},
};

fn keys(children: &Children) -> Vec<String> {
    children.keys().map(Key::to_string).collect()
}

#[test]
fn builders() {
    let window = Window::new("title");
    assert_eq!(window.title(), "title");
    assert!(built_children(&window).is_empty());

    let window = window
        .with_child(Block::new().with_key("content").arc())
        .unwrap()
        .with_child(Text::new().with_text("ready").with_key("status").arc())
        .unwrap();
    assert_eq!(keys(&built_children(&window)), ["content", "status"]);
}

#[test]
fn update_overwrites_title_and_children() {
    let mut window = Window::new("old")
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    window
        .update_for_tests(
            &Window::new("new")
                .with_child(Text::new().with_text("b").with_key("b").arc())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(window.title(), "new");
    assert_eq!(keys(&built_children(&window)), ["b"]);
}

#[test]
fn update_rejects_other_type() {
    let mut window = Window::new("old")
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    assert_eq!(window.update_for_tests(&Block::new()), Err(TypeMismatch));
    assert_eq!(window.title(), "old");
    assert_eq!(keys(&built_children(&window)), ["a"]);
}

#[test]
fn children_returns_shared_copy() {
    let widget = Window::new("title")
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    let first = built_children(&widget);
    let second = built_children(&widget);
    assert_eq!(keys(&first), ["a"]);
    assert!(first.ptr_eq(&second));
    // The widget is not modified.
    assert_eq!(keys(&built_children(&widget)), ["a"]);

    assert!(built_children(&Window::new("title")).is_empty());
}

#[test]
fn clone_box_copies_children() {
    let copy = Window::new("title")
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap()
        .clone_box();
    let copy = copy.downcast_ref::<Window>().unwrap();
    assert_eq!(copy.title(), "title");
    assert_eq!(keys(&built_children(copy)), ["a"]);
}

#[test]
fn with_child_rejects_duplicate_key() {
    let error = Window::new("title")
        .with_child(Text::new().with_text("first").with_key("a").arc())
        .unwrap()
        .with_child(Text::new().with_text("second").with_key("a").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
}

#[test]
fn mouse_events_are_registered_and_replaced_by_update() {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Window, _: Event<'_, MouseInputEvent>| Ok(());
    assert_eq!(
        Window::new("a")
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );

    // Registering a handler does not modify the widget.
    let mut persistent = Window::new("a");
    assert!(
        !persistent
            .update_for_tests(&Window::new("a").after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let events = persistent.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(events.mouse_input.handler_counts(), (0, 1));

    // Replacing or removing handlers does not modify the widget.
    assert!(
        !persistent
            .update_for_tests(&Window::new("a").after_mouse_input(&ctx, handler))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !persistent
            .update_for_tests(&Window::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(
        persistent
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );
}

#[test]
fn has_no_key_events() {
    // It doesn't handle the keyboard, so it cannot be focused.
    let mut widget = Window::new("a");
    assert!(widget.as_widget_with_key_events().is_none());
    assert!(widget.as_widget_with_key_events_mut().is_none());
}

#[test]
fn update_reports_modification() {
    let mut window = Window::new("a");
    assert!(
        !window
            .update_for_tests(&Window::new("a"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        window
            .update_for_tests(&Window::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    let new = Window::new("b")
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    assert!(
        window
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        !window
            .update_for_tests(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert!(
        window
            .update_for_tests(&Window::new("b"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn style_builders_and_update() {
    let plain = Window::new("title");
    let properties = plain.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("dark"));
    assert_eq!(properties.inline(), "");

    let mut widget = Window::new("title")
        .with_class("dark")
        .with_style("color: #ffffff");
    let properties = widget.as_widget_with_style().unwrap().as_ref();
    assert!(properties.has_class("dark"));
    assert_eq!(properties.inline(), "color: #ffffff");

    // A change of style doesn't require building the widget again.
    let new = Window::new("title").with_class("light");
    assert_eq!(
        widget.update_for_tests(&new),
        Ok(UpdateFlags::style_modified)
    );
    assert_eq!(widget.update_for_tests(&new), Ok(UpdateFlags::empty()));
    let properties = widget.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("dark"));
    assert!(properties.has_class("light"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn tag() {
    assert_eq!(Window::new("title").tag(), "Window");
}

#[test]
fn enabled_state_change_is_style_modification() {
    let mut widget = Window::new("title");
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Window::new("title").with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Window::new("title")),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    // Nothing changes.
    assert_eq!(
        widget.update_for_tests(&Window::new("title")),
        Ok(UpdateFlags::empty())
    );
}

#[test]
fn update_keeps_scale() {
    let mut window = Window::new("title");
    assert_eq!(window.scale(), 1.0);
    window.set_scale(2.0);
    assert_eq!(
        window.update_for_tests(&Window::new("title")),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(window.scale(), 2.0);
}

// Active window.

#[test]
fn update_keeps_active_state() {
    let mut window = Window::new("title");
    assert!(!window.is_active());
    assert_eq!(window.pseudoclasses(), PseudoClasses::empty());
    window.set_active(true);
    assert_eq!(
        window.update_for_tests(&Window::new("title")),
        Ok(UpdateFlags::empty())
    );
    assert!(window.is_active());
    assert_eq!(window.pseudoclasses(), PseudoClasses::ACTIVE);
}

/// An application with the default theme and two windows:
///
/// ```text
/// .0.first         Window
/// .0.first.input   TextInput
/// .0.first.notes   TextArea
/// .0.second        Window
/// .0.second.input  TextInput
/// ```
fn two_windows() -> App {
    let first = Window::new("first")
        .with_child(TextInput::new().with_key("input").arc())
        .unwrap()
        .with_child(TextArea::new().with_key("notes").arc())
        .unwrap();
    let second = Window::new("second")
        .with_child(TextInput::new().with_key("input").arc())
        .unwrap();
    let windows = Block::new()
        .with_child(first.with_key("first").arc())
        .unwrap()
        .with_child(second.with_key("second").arc())
        .unwrap();
    test_app_with_font(Proxy::new(windows.arc()))
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&at.parse().unwrap()).unwrap()
}

fn is_active(app: &App, at: &str) -> bool {
    let window = app.ui().widget_at::<Window>(&at.parse().unwrap());
    window.unwrap().is_active()
}

fn border_color(app: &App, at: &str) -> tiny_skia::Color {
    app.ui().common_style(id(app, at)).unwrap().border.color.top
}

#[test]
fn window_is_built_again_when_it_becomes_active() {
    let mut app = two_windows();
    let (first, second) = (id(&app, ".#0.first"), id(&app, ".#0.second"));
    let builds = log_builds(app.ui_mut());
    // The change of the widget is not missed: it's handled like a change
    // made by an event handler.
    app.window_focus_changed(first, true).unwrap();
    let built = builds.take();
    assert!(built.contains(&first), "{built:?}");
    assert!(!built.contains(&second), "{built:?}");
    // Nothing has changed.
    app.window_focus_changed(first, true).unwrap();
    assert_eq!(builds.take(), []);
}

#[test]
fn window_is_active_while_os_window_is_active() {
    let mut app = two_windows();
    let (first, second) = (id(&app, ".#0.first"), id(&app, ".#0.second"));
    assert!(!is_active(&app, ".#0.first"));
    assert!(!is_active(&app, ".#0.second"));

    app.window_focus_changed(first, true).unwrap();
    assert!(is_active(&app, ".#0.first"));
    assert!(!is_active(&app, ".#0.second"));

    app.window_focus_changed(first, false).unwrap();
    app.window_focus_changed(second, true).unwrap();
    assert!(!is_active(&app, ".#0.first"));
    assert!(is_active(&app, ".#0.second"));
}

#[test]
fn theme_marks_focused_text_input_only_in_active_window() {
    let mut app = two_windows();
    let (first, second) = (id(&app, ".#0.first"), id(&app, ".#0.second"));
    // The first focusable widget of each window has the focus from the start.
    assert!(app.ui().is_focused(id(&app, ".#0.first.input")).unwrap());
    assert!(app.ui().is_focused(id(&app, ".#0.second.input")).unwrap());
    let normal = border_color(&app, ".#0.first.notes");
    assert_eq!(border_color(&app, ".#0.first.input"), normal);
    assert_eq!(border_color(&app, ".#0.second.input"), normal);

    app.window_focus_changed(first, true).unwrap();
    let focused = border_color(&app, ".#0.first.input");
    assert_ne!(focused, normal);
    assert_eq!(border_color(&app, ".#0.first.notes"), normal);
    assert_eq!(border_color(&app, ".#0.second.input"), normal);

    // The widget keeps the focus in the inactive window, but it's not marked.
    app.window_focus_changed(first, false).unwrap();
    app.window_focus_changed(second, true).unwrap();
    assert!(app.ui().is_focused(id(&app, ".#0.first.input")).unwrap());
    assert_eq!(border_color(&app, ".#0.first.input"), normal);
    assert_eq!(border_color(&app, ".#0.second.input"), focused);

    // The same applies to a text area.
    let area = id(&app, ".#0.first.notes");
    app.set_focus(area, FocusReason::Keyboard).unwrap();
    assert_eq!(border_color(&app, ".#0.first.notes"), normal);
    app.window_focus_changed(second, false).unwrap();
    app.window_focus_changed(first, true).unwrap();
    assert_eq!(border_color(&app, ".#0.first.notes"), focused);
    assert_eq!(border_color(&app, ".#0.first.input"), normal);
}

#[test]
fn clone_has_no_native_window() {
    let window = Window::new("title");
    assert!(window.needs_native());
    assert_eq!(window.winit_id(), None);
    let clone = window.clone();
    assert!(clone.needs_native());
    assert_eq!(clone.winit_id(), None);
}

#[test]
fn native_window_is_not_created_without_event_loop() {
    let mut system = System::new();
    let mut window = Window::new("title");
    let size = Size::new(100.ppx(), 50.ppx());
    let hints = WindowSizeHints {
        min: Size::new(10.ppx(), 5.ppx()),
        preferred: size,
    };
    assert_eq!(system.work_area(None), None);
    assert!(!window.init_native(&mut system, hints, None, None).unwrap());
    assert_eq!(window.winit_id(), None);
    // It can be created later.
    assert!(window.needs_native());
    // Nothing happens.
    window.request_native_size(size);
    assert_eq!(window.sync_native_size(hints), None);
}

fn size(x: i32, y: i32) -> Size {
    Size::new(x.ppx(), y.ppx())
}

#[test]
fn initial_size_is_preferred_size_limited_by_work_area_and_min_size() {
    let hints = WindowSizeHints {
        min: size(40, 30),
        preferred: size(300, 200),
    };
    assert_eq!(hints.initial_size(None), size(300, 200));
    let large = Rect::from_xywh(0.ppx(), 27.ppx(), 1600.ppx(), 873.ppx());
    assert_eq!(hints.initial_size(Some(large)), size(300, 200));
    let narrow = Rect::from_xywh(0.ppx(), 0.ppx(), 100.ppx(), 873.ppx());
    assert_eq!(hints.initial_size(Some(narrow)), size(100, 200));
    let low = Rect::from_xywh(0.ppx(), 0.ppx(), 1600.ppx(), 150.ppx());
    assert_eq!(hints.initial_size(Some(low)), size(300, 150));
    // The content doesn't fit in a window that is smaller than the minimal size.
    let tiny = Rect::from_xywh(0.ppx(), 0.ppx(), 20.ppx(), 10.ppx());
    assert_eq!(hints.initial_size(Some(tiny)), size(40, 30));
}

#[test]
fn window_grows_to_preferred_size_when_hints_change() {
    let hints = WindowSizeHints {
        min: size(40, 30),
        preferred: size(300, 200),
    };
    assert_eq!(hints.adjusted_size(size(300, 200), None, true), None);
    assert_eq!(hints.adjusted_size(size(500, 400), None, true), None);
    assert_eq!(
        hints.adjusted_size(size(100, 100), None, true),
        Some(size(300, 200))
    );
    // A window never shrinks.
    assert_eq!(
        hints.adjusted_size(size(100, 400), None, true),
        Some(size(300, 400))
    );
    assert_eq!(
        hints.adjusted_size(size(500, 100), None, true),
        Some(size(500, 200))
    );
}

#[test]
fn window_only_grows_to_min_size_when_hints_stay() {
    let hints = WindowSizeHints {
        min: size(40, 30),
        preferred: size(300, 200),
    };
    // The user has made the window smaller than its preferred size.
    assert_eq!(hints.adjusted_size(size(100, 100), None, false), None);
    assert_eq!(hints.adjusted_size(size(40, 30), None, false), None);
    assert_eq!(
        hints.adjusted_size(size(20, 100), None, false),
        Some(size(40, 100))
    );
    assert_eq!(
        hints.adjusted_size(size(1, 1), None, false),
        Some(size(40, 30))
    );
}

#[test]
fn position_of_new_window_is_inside_work_area() {
    let area = Rect::from_xywh(0.ppx(), 27.ppx(), 1600.ppx(), 873.ppx());
    let window = size(200, 100);
    assert_eq!(
        position_in_work_area(point(50, 60), window, area),
        point(50, 60)
    );
    assert_eq!(
        position_in_work_area(point(-5, 10), window, area),
        point(0, 27)
    );
    assert_eq!(
        position_in_work_area(point(1500, 850), window, area),
        point(1400, 800)
    );
    // A window that doesn't fit starts at the top left corner.
    assert_eq!(
        position_in_work_area(point(100, 100), size(2000, 1000), area),
        point(0, 27)
    );
}

// Accessibility.

#[test]
fn accessibility_node_is_window_with_title() {
    let window = Window::new("Settings").with_style("width: 40px; height: 30px");
    let mut app = test_app_with_font(window);
    let root: KeyPath = "root".parse().unwrap();
    assert_eq!(
        accessibility_tree(&mut app, &root),
        "tree root=root\n\
         root: Window label=\"Settings\"\n\
         focus=root\n"
    );

    // The node follows the title.
    let id = app.ui().root();
    let window = app.ui_mut().widget_mut(id).unwrap();
    let new = Window::new("Other").with_style("width: 40px; height: 30px");
    window.update_for_tests(&new).unwrap();
    app.process_events().unwrap();
    assert_eq!(
        accessibility_changes(&mut app, &root),
        "root: Window label=\"Other\"\n\
         focus=root\n"
    );
}

#[test]
fn accessibility_can_be_turned_off() {
    let window = Window::new("title");
    assert!(window.accessibility.is_enabled());
    let mut window = window.with_accessibility_enabled(false);
    assert!(!window.accessibility.is_enabled());
    assert_eq!(
        window.update_for_tests(&Window::new("title")),
        Ok(UpdateFlags::accessibility_modified)
    );
    assert!(window.accessibility.is_enabled());
    assert!(window.as_widget_with_accessibility().is_some());
    assert!(window.as_widget_with_accessibility_mut().is_some());
}

#[traced_test]
#[test]
fn accessibility_action_is_rejected() {
    let mut app = test_app_with_font(Window::new("title"));
    let root = app.ui().root();
    accessibility_tree(&mut app, &"root".parse().unwrap());
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(root.as_u64()),
        data: None,
    };
    app.accessibility_action(root, request).unwrap();
    assert!(logs_contain("unsupported action of a window: Click"));
}

// Settings of the OS window.

fn point(x: i32, y: i32) -> Point {
    Point::new(x.ppx(), y.ppx())
}

fn popup() -> Window {
    Window::new("popup")
        .with_initial_position(point(30, -40))
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_x11_window_type(X11WindowType::PopupMenu)
        .with_skip_taskbar(true)
        .with_shadow(false)
}

#[test]
fn new_window_is_ordinary_window() {
    let window = Window::new("title");
    assert_eq!(window.initial_position(), None);
    assert!(window.decorations());
    assert!(window.is_resizable());
    assert!(!window.is_always_on_top());
    assert_eq!(window.x11_window_type(), None);
    assert!(!window.skip_taskbar());
    assert!(window.shadow());
    assert_eq!(window.inner_position(), None);
}

#[test]
fn builders_set_settings_of_os_window() {
    let window = popup();
    assert_eq!(window.initial_position(), Some(point(30, -40).into()));
    assert!(!window.decorations());
    assert!(!window.is_resizable());
    assert!(window.is_always_on_top());
    assert_eq!(window.x11_window_type(), Some(X11WindowType::PopupMenu));
    assert!(window.skip_taskbar());
    assert!(!window.shadow());
}

#[test]
fn native_attributes_of_ordinary_window() {
    let hints = WindowSizeHints {
        min: size(40, 30),
        preferred: size(300, 200),
    };
    let attributes = Window::new("title").native_attributes(hints, None, None);
    assert_eq!(attributes.title, "title");
    assert_eq!(
        attributes.inner_size,
        Some(PhysicalSize::new(300u32, 200u32).into())
    );
    assert_eq!(
        attributes.min_inner_size,
        Some(PhysicalSize::new(40u32, 30u32).into())
    );
    assert_eq!(attributes.position, None);
    assert!(attributes.decorations);
    assert!(attributes.resizable);
    assert_eq!(attributes.window_level, WindowLevel::Normal);
    // The event loop shows the window.
    assert!(!attributes.visible);
}

#[test]
fn native_attributes_of_popup() {
    let hints = WindowSizeHints {
        min: size(5, 6),
        preferred: size(50, 60),
    };
    let attributes = popup().native_attributes(hints, None, None);
    assert_eq!(attributes.title, "popup");
    assert_eq!(
        attributes.inner_size,
        Some(PhysicalSize::new(50u32, 60u32).into())
    );
    assert_eq!(
        attributes.position,
        Some(PhysicalPosition::new(30i32, -40i32).into())
    );
    assert!(!attributes.decorations);
    assert!(!attributes.resizable);
    assert_eq!(attributes.window_level, WindowLevel::AlwaysOnTop);
    assert!(!attributes.visible);
}

#[test]
fn native_attributes_keep_window_in_work_area() {
    let hints = WindowSizeHints {
        min: size(5, 6),
        preferred: size(50, 600),
    };
    // The popup is at (30, -40).
    let area = Rect::from_xywh(0.ppx(), 27.ppx(), 1600.ppx(), 400.ppx());
    let attributes = popup().native_attributes(hints, Some(area), None);
    assert_eq!(
        attributes.inner_size,
        Some(PhysicalSize::new(50u32, 400u32).into())
    );
    assert_eq!(
        attributes.position,
        Some(PhysicalPosition::new(30i32, 27i32).into())
    );
}

#[test]
fn update_overwrites_settings_of_os_window() {
    let mut window = Window::new("title");
    window.update_for_tests(&popup()).unwrap();
    assert_eq!(window.initial_position(), Some(point(30, -40).into()));
    assert!(!window.decorations());
    assert!(!window.is_resizable());
    assert!(window.is_always_on_top());
    assert_eq!(window.x11_window_type(), Some(X11WindowType::PopupMenu));
    assert!(window.skip_taskbar());
    assert!(!window.shadow());

    // Settings that are no longer specified are reset.
    window.update_for_tests(&Window::new("title")).unwrap();
    assert_eq!(window.initial_position(), None);
    assert!(window.decorations());
    assert!(window.is_resizable());
    assert!(!window.is_always_on_top());
    assert_eq!(window.x11_window_type(), None);
    assert!(!window.skip_taskbar());
    assert!(window.shadow());
}

#[test]
fn update_keeps_position_of_os_window() {
    let mut window = Window::new("title");
    window.set_inner_position(Some(point(5, 6)));
    assert_eq!(window.inner_position(), Some(point(5, 6)));

    window.update_for_tests(&popup()).unwrap();
    assert_eq!(window.inner_position(), Some(point(5, 6)));
    window.set_inner_position(None);
    assert_eq!(window.inner_position(), None);
}

// Shortcuts.

/// Path of the text input built by `ShortcutHost`.
const SHORTCUT_INPUT: &str = ".#0.input";

/// Builds a window with the shortcuts "A" and "B or 1" and counts how many times
/// each of them was triggered. The window has a text input, unless `empty` is set.
/// The first shortcut is not registered once the second one has been triggered
/// an odd number of times.
#[derive(Debug, Clone, Default, Widget)]
struct ShortcutHost {
    is_empty: Property<bool>,
    a_count: usize,
    b_count: usize,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for ShortcutHost {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let combinations = |text| KeyCombinations::from_str_portable(text).unwrap();
        let mut window =
            Window::new("test").on_shortcut(ctx, combinations("B; 1"), |this: &mut Self, _| {
                this.b_count += 1;
                Ok(())
            });
        if self.b_count.is_multiple_of(2) {
            window = window.on_shortcut(ctx, combinations("A"), |this: &mut Self, _| {
                this.a_count += 1;
                Ok(())
            });
        }
        if !self.is_empty() {
            window = window.with_child(TextInput::new().with_key("input").arc())?;
        }
        Ok(window.arc().into())
    }
}

/// Sends a key event of the key that produces `char` to the window of `ShortcutHost`.
fn send_key(app: &mut App, char: char, state: ElementState) {
    let window = id(app, ".#0");
    app.window_keyboard_input(window, key_input(KeyCode::Char(char), state))
        .unwrap();
}

fn press_key(app: &mut App, char: char) {
    send_key(app, char, ElementState::Pressed);
}

/// How many times each shortcut of `ShortcutHost` was triggered.
fn shortcut_counts(app: &App) -> (usize, usize) {
    let host = app.ui().widget_at::<ShortcutHost>(&KeyPath::root());
    let host = host.unwrap();
    (host.a_count, host.b_count)
}

fn input_value(app: &App) -> String {
    let input = app
        .ui()
        .widget_at::<TextInput>(&SHORTCUT_INPUT.parse().unwrap());
    input.unwrap().value().to_owned()
}

#[test]
fn shortcut_is_triggered_by_press_of_any_of_its_combinations() {
    let mut app = test_app_with_font(ShortcutHost::new().with_empty(true));
    assert_eq!(shortcut_counts(&app), (0, 0));

    press_key(&mut app, 'a');
    assert_eq!(shortcut_counts(&app), (1, 0));
    // A release is not a press.
    send_key(&mut app, 'a', ElementState::Released);
    assert_eq!(shortcut_counts(&app), (1, 0));
    // Not a shortcut.
    press_key(&mut app, 'x');
    assert_eq!(shortcut_counts(&app), (1, 0));

    press_key(&mut app, '1');
    assert_eq!(shortcut_counts(&app), (1, 1));
    press_key(&mut app, 'b');
    assert_eq!(shortcut_counts(&app), (1, 2));
}

#[test]
fn shortcut_is_triggered_on_each_repeat_of_press() {
    let mut app = test_app_with_font(ShortcutHost::new().with_empty(true));
    let window = id(&app, ".#0");
    let repeat = key_input(KeyCode::Char('a'), ElementState::Pressed).with_repeat(true);
    app.window_keyboard_input(window, repeat.clone()).unwrap();
    app.window_keyboard_input(window, repeat).unwrap();
    assert_eq!(shortcut_counts(&app), (2, 0));
}

#[test]
fn shortcut_with_modifiers_requires_them() {
    let mut app = test_app_with_font(ShortcutHost::new().with_empty(true));
    let window = id(&app, ".#0");
    let input =
        key_input(KeyCode::Char('a'), ElementState::Pressed).with_modifiers(ModifiersState::SHIFT);
    app.window_keyboard_input(window, input).unwrap();
    assert_eq!(shortcut_counts(&app), (0, 0));
}

#[test]
fn shortcut_is_triggered_when_focused_widget_consumes_key() {
    let mut app = test_app_with_font(ShortcutHost::new());
    let (window, input) = (id(&app, ".#0"), id(&app, SHORTCUT_INPUT));
    assert_eq!(app.ui().focused_widget(window), Some(input));

    press_key(&mut app, 'a');
    // The text input has handled the key.
    assert_eq!(input_value(&app), "a");
    assert_eq!(shortcut_counts(&app), (1, 0));

    press_key(&mut app, 'x');
    assert_eq!(input_value(&app), "ax");
    assert_eq!(shortcut_counts(&app), (1, 0));
}

#[test]
fn shortcuts_are_replaced_when_window_is_built_again() {
    let mut app = test_app_with_font(ShortcutHost::new().with_empty(true));
    press_key(&mut app, 'b');
    assert_eq!(shortcut_counts(&app), (0, 1));
    // The shortcut is no longer registered.
    press_key(&mut app, 'a');
    assert_eq!(shortcut_counts(&app), (0, 1));

    press_key(&mut app, 'b');
    press_key(&mut app, 'a');
    assert_eq!(shortcut_counts(&app), (1, 2));
}

#[test]
fn shortcuts_of_another_window_are_not_triggered() {
    let windows = Block::new()
        .with_child(ShortcutHost::new().with_empty(true).with_key("host").arc())
        .unwrap()
        .with_child(Window::new("other").with_key("other").arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(windows.arc()));
    let host = || {
        app.ui()
            .widget_at::<ShortcutHost>(&".#0.host".parse().unwrap())
    };
    assert_eq!(host().unwrap().a_count, 0);

    let other = id(&app, ".#0.other");
    let press = key_input(KeyCode::Char('a'), ElementState::Pressed);
    app.window_keyboard_input(other, press.clone()).unwrap();
    let host = || {
        app.ui()
            .widget_at::<ShortcutHost>(&".#0.host".parse().unwrap())
    };
    assert_eq!(host().unwrap().a_count, 0);

    let window = id(&app, ".#0.host.#0");
    app.window_keyboard_input(window, press).unwrap();
    let host = app
        .ui()
        .widget_at::<ShortcutHost>(&".#0.host".parse().unwrap());
    assert_eq!(host.unwrap().a_count, 1);
}

/// Registers the shortcut "A" of the application when it's added to the tree
/// and counts how many times it was triggered.
#[derive(Debug, Clone, Default)]
struct Registrar {
    count: usize,
    shortcut: Option<Shortcut>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Registrar {
    fn triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.count += 1;
        Ok(())
    }
}

impl Build for Registrar {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl Widget for Registrar {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(UpdateFlags::empty())
    }

    fn added(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        let combinations = KeyCombinations::from_str_portable("A").unwrap();
        let shortcut = event.system().on_shortcut(combinations, Self::triggered);
        self.shortcut = Some(shortcut);
        Ok(())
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

/// An application with two windows (`.0.a` and `.0.b`) and, if `with_registrar` is set,
/// a `Registrar` at `.0.r`.
fn app_shortcut_app(with_registrar: bool) -> App {
    let mut content = Block::new()
        .with_child(Window::new("a").with_key("a").arc())
        .unwrap()
        .with_child(Window::new("b").with_key("b").arc())
        .unwrap();
    if with_registrar {
        content = content
            .with_child(Registrar::default().with_key("r").arc())
            .unwrap();
    }
    test_app_with_font(Proxy::new(content.arc()))
}

fn registrar_count(app: &App) -> usize {
    let registrar = app.ui().widget_at::<Registrar>(&".#0.r".parse().unwrap());
    registrar.unwrap().count
}

#[test]
fn shortcut_of_application_is_triggered_in_any_window() {
    let mut app = app_shortcut_app(true);
    assert_eq!(app.system().shortcut_count(), 1);
    let press = |char| key_input(KeyCode::Char(char), ElementState::Pressed);
    for (window, expected) in [(".#0.a", 1), (".#0.b", 2)] {
        let window = id(&app, window);
        app.window_keyboard_input(window, press('a')).unwrap();
        assert_eq!(registrar_count(&app), expected);
        // Neither another key nor a release triggers it.
        app.window_keyboard_input(window, press('x')).unwrap();
        let release = key_input(KeyCode::Char('a'), ElementState::Released);
        app.window_keyboard_input(window, release).unwrap();
        assert_eq!(registrar_count(&app), expected);
    }
}

#[test]
fn shortcut_of_application_can_be_removed() {
    let mut app = app_shortcut_app(true);
    let registrar = app.ui().widget_at::<Registrar>(&".#0.r".parse().unwrap());
    let shortcut = registrar.unwrap().shortcut.unwrap();
    app.system_mut().remove_shortcut(shortcut);
    assert_eq!(app.system().shortcut_count(), 0);
    // Removing it again does nothing.
    app.system_mut().remove_shortcut(shortcut);

    let window = id(&app, ".#0.a");
    let press = key_input(KeyCode::Char('a'), ElementState::Pressed);
    app.window_keyboard_input(window, press).unwrap();
    assert_eq!(registrar_count(&app), 0);
}

#[test]
fn shortcut_of_application_is_removed_with_its_widget() {
    let mut app = app_shortcut_app(true);
    assert_eq!(app.system().shortcut_count(), 1);
    let without_registrar = app_shortcut_app(false);
    let root = without_registrar.ui().root();
    let new_root = without_registrar.ui().widget(root).unwrap().clone_box();
    let (ui, system) = app.ui_and_system_mut();
    let root = ui.root();
    ui.widget_mut(root).unwrap().clone_from(&new_root);
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
    assert!(app.ui().find(&".#0.r".parse().unwrap()).is_none());
    assert_eq!(app.system().shortcut_count(), 0);

    let window = id(&app, ".#0.a");
    let press = key_input(KeyCode::Char('a'), ElementState::Pressed);
    app.window_keyboard_input(window, press).unwrap();
}

#[test]
fn update_does_not_report_change_of_shortcuts() {
    // It differs from the built window only in the shortcuts.
    let mut window = Window::new("test");
    assert_eq!(window.shortcuts.len(), 0);
    let app = test_app_with_font(ShortcutHost::new().with_empty(true));
    let built = app.ui().widget_at::<Window>(&".#0".parse().unwrap());
    let built = built.unwrap().clone();
    assert_eq!(built.shortcuts.len(), 2);
    assert_eq!(
        window.update_for_tests(&built).unwrap(),
        UpdateFlags::empty()
    );
    assert_eq!(window.shortcuts.len(), 2);
}

// Default padding.

#[test]
fn theme_gives_padding_only_to_window_with_default_padding() {
    let windows = Block::new()
        .with_child(Window::new("plain").with_key("plain").arc())
        .unwrap()
        .with_child(
            Window::new("padded")
                .with_default_padding()
                .with_key("padded")
                .arc(),
        )
        .unwrap();
    let app = test_app_with_font(Proxy::new(windows.arc()));
    let style = |at| app.ui().common_style(id(&app, at)).unwrap();
    let padding = |size: i32| Padding {
        top: size.ppx(),
        right: size.ppx(),
        bottom: size.ppx(),
        left: size.ppx(),
    };
    assert_eq!(style(".#0.plain").padding, padding(0));
    assert_eq!(style(".#0.plain").min_padding, padding(0));
    assert_eq!(style(".#0.padded").padding, padding(11));
    assert_eq!(style(".#0.padded").min_padding, padding(1));
}

#[test]
fn window_is_not_asked_for_min_size_after_larger_size_is_requested() {
    let hints = WindowSizeHints {
        min: size(90, 73),
        preferred: size(116, 99),
    };
    // The hints have changed: the window is asked to grow to the preferred height.
    let requested = hints.adjusted_size(size(374, 35), None, true);
    assert_eq!(requested, Some(size(374, 99)));
    // The OS has not applied it yet. Asking for the minimal height would cancel it.
    assert_eq!(hints.adjusted_size(size(374, 35), requested, false), None);
    assert_eq!(hints.adjusted_size(size(374, 73), requested, false), None);
    assert_eq!(hints.adjusted_size(size(374, 99), requested, false), None);
    // A request that doesn't reach the minimal size doesn't prevent another one.
    assert_eq!(
        hints.adjusted_size(size(50, 35), Some(size(374, 35)), false),
        Some(size(374, 73))
    );
    // New hints are applied regardless of the earlier request.
    assert_eq!(
        hints.adjusted_size(size(374, 35), Some(size(374, 50)), true),
        Some(size(374, 99))
    );
}

#[test]
fn theme_marks_focused_button_only_in_active_window() {
    let window = Window::new("window")
        .with_child(Button::new("first").with_key("first").arc())
        .unwrap()
        .with_child(Button::new("second").with_key("second").arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(window.arc()));
    let window = id(&app, ".#0");
    assert!(app.ui().is_focused(id(&app, ".#0.first")).unwrap());
    let normal = border_color(&app, ".#0.second");
    assert_eq!(border_color(&app, ".#0.first"), normal);

    app.window_focus_changed(window, true).unwrap();
    assert_ne!(border_color(&app, ".#0.first"), normal);
    assert_eq!(border_color(&app, ".#0.second"), normal);

    // For example, a menu of the window has been opened.
    app.window_focus_changed(window, false).unwrap();
    assert!(app.ui().is_focused(id(&app, ".#0.first")).unwrap());
    assert_eq!(border_color(&app, ".#0.first"), normal);
}

#[test]
fn size_request_is_pending_until_window_has_another_size() {
    let hints = WindowSizeHints {
        min: size(90, 73),
        preferred: size(116, 99),
    };
    let request = SizeRequest {
        from: size(374, 35),
        to: size(374, 99),
    };
    // The OS has not reacted yet.
    assert_eq!(request.pending(size(374, 35)), Some(size(374, 99)));
    // The window has been resized, by the request or by something else.
    assert_eq!(request.pending(size(374, 99)), None);
    assert_eq!(request.pending(size(374, 73)), None);
    assert_eq!(request.pending(size(1, 1)), None);
    // A window that is made smaller than its minimal size later is asked to grow.
    let requested = request.pending(size(1, 1));
    assert_eq!(
        hints.adjusted_size(size(1, 1), requested, false),
        Some(size(90, 73))
    );
}

// Position requests.

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx())
}

/// The work area used by the tests of the position requests.
fn work_area() -> Rect {
    rect(0, 30, 800, 570)
}

fn over(rect: Rect) -> PopupPositionRequest {
    PopupPositionRequest::OverRect {
        rect,
        item: DynWidgetRef::new(),
    }
}

#[test]
fn point_converts_into_position_request() {
    let request: PopupPositionRequest = point(3, 4).into();
    assert_eq!(request, PopupPositionRequest::AtPoint(point(3, 4)));
    assert_eq!(request.anchor(), point(3, 4));
}

#[test]
fn at_point_is_top_left_corner() {
    let request = PopupPositionRequest::AtPoint(point(100, 200));
    assert_eq!(request.resolve(size(50, 60), None, None), point(100, 200));
    assert_eq!(
        request.resolve(size(50, 60), Some(work_area()), None),
        point(100, 200)
    );
    // The window is moved inside the work area.
    let request = PopupPositionRequest::AtPoint(point(790, 590));
    assert_eq!(
        request.resolve(size(50, 60), Some(work_area()), None),
        point(750, 540)
    );
    assert_eq!(request.resolve(size(50, 60), None, None), point(790, 590));
}

#[test]
fn above_or_below_is_below_when_it_fits() {
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 200, 80, 20));
    assert_eq!(request.anchor(), point(100, 220));
    assert_eq!(request.resolve(size(50, 60), None, None), point(100, 220));
    assert_eq!(
        request.resolve(size(50, 60), Some(work_area()), None),
        point(100, 220)
    );
    // It fits exactly.
    assert_eq!(
        request.resolve(size(50, 380), Some(work_area()), None),
        point(100, 220)
    );
}

#[test]
fn above_or_below_is_above_when_it_does_not_fit_below() {
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 500, 80, 20));
    // 80 pixels below, 470 above.
    assert_eq!(
        request.resolve(size(50, 100), Some(work_area()), None),
        point(100, 400)
    );
    // The work area is not known.
    assert_eq!(request.resolve(size(50, 100), None, None), point(100, 520));
}

#[test]
fn above_or_below_is_on_larger_side_when_it_fits_neither() {
    // 280 pixels below, 270 above.
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 300, 80, 20));
    assert_eq!(
        request.resolve(size(50, 400), Some(work_area()), None),
        point(100, 200)
    );
    // 250 pixels below, 300 above.
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 330, 80, 20));
    assert_eq!(
        request.resolve(size(50, 400), Some(work_area()), None),
        point(100, 30)
    );
}

#[test]
fn above_or_below_stays_in_work_area_horizontally() {
    let request = PopupPositionRequest::AboveOrBelow(rect(780, 200, 80, 20));
    assert_eq!(
        request.resolve(size(50, 60), Some(work_area()), None),
        point(750, 220)
    );
}

#[test]
fn over_rect_puts_item_over_rect() {
    let request = over(rect(100, 200, 80, 20));
    assert_eq!(request.anchor(), point(100, 200));
    // Four rows of 20 pixels in a window with a border of 1 pixel.
    for (item_top, top) in [(1, 199), (21, 179), (41, 159), (61, 139)] {
        let item_rect = Some(rect(1, item_top, 78, 20));
        assert_eq!(
            request.resolve(size(80, 82), None, item_rect),
            point(100, top)
        );
        assert_eq!(
            request.resolve(size(80, 82), Some(work_area()), item_rect),
            point(100, top)
        );
    }
}

#[test]
fn over_rect_without_item_puts_top_of_window_at_top_of_rect() {
    let request = over(rect(100, 200, 80, 20));
    assert_eq!(request.resolve(size(80, 80), None, None), point(100, 200));
    assert_eq!(
        request.resolve(size(80, 80), Some(work_area()), None),
        point(100, 200)
    );
}

#[test]
fn request_tells_its_item() {
    let item = DynWidgetRef::new();
    let target = rect(100, 200, 80, 20);
    let request = PopupPositionRequest::OverRect { rect: target, item };
    assert_eq!(request.item(), Some(item));
    assert_eq!(PopupPositionRequest::AtPoint(point(1, 2)).item(), None);
    assert_eq!(PopupPositionRequest::AboveOrBelow(target).item(), None);
}

#[test]
fn other_requests_ignore_item_rect() {
    let item_rect = Some(rect(0, 40, 80, 20));
    let request = PopupPositionRequest::AtPoint(point(100, 200));
    assert_eq!(
        request.resolve(size(50, 60), None, item_rect),
        point(100, 200)
    );
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 200, 80, 20));
    assert_eq!(
        request.resolve(size(50, 60), None, item_rect),
        point(100, 220)
    );
}

#[test]
fn over_rect_stays_in_work_area() {
    // The rows above the rect don't fit.
    let request = over(rect(100, 40, 80, 20));
    let item_rect = Some(rect(0, 60, 80, 20));
    assert_eq!(
        request.resolve(size(80, 80), Some(work_area()), item_rect),
        point(100, 30)
    );
    assert_eq!(
        request.resolve(size(80, 80), None, item_rect),
        point(100, -20)
    );
    // The rows below the rect don't fit.
    let request = over(rect(100, 570, 80, 20));
    let item_rect = Some(rect(0, 0, 80, 20));
    assert_eq!(
        request.resolve(size(80, 80), Some(work_area()), item_rect),
        point(100, 520)
    );
    // The item is scrolled out of a window that is as tall as the work area.
    let request = over(rect(100, 300, 80, 20));
    let item_rect = Some(rect(0, 900, 80, 20));
    assert_eq!(
        request.resolve(size(80, 570), Some(work_area()), item_rect),
        point(100, 30)
    );
}

#[test]
fn new_window_is_at_least_as_wide_as_rect_it_covers() {
    let hints = WindowSizeHints {
        min: size(5, 6),
        preferred: size(50, 60),
    };
    let window = Window::new("popup").with_initial_position(over(rect(100, 200, 80, 20)));
    assert_eq!(window.initial_size(hints, None), size(80, 60));
    assert_eq!(window.initial_size(hints, Some(work_area())), size(80, 60));
    let item_rect = Some(rect(0, 20, 80, 20));
    let attributes = window.native_attributes(hints, Some(work_area()), item_rect);
    assert_eq!(
        attributes.inner_size,
        Some(PhysicalSize::new(80u32, 60u32).into())
    );
    assert_eq!(
        attributes.position,
        Some(PhysicalPosition::new(100i32, 180i32).into())
    );

    // The content needs more than the rect has.
    let window = Window::new("popup").with_initial_position(over(rect(100, 200, 30, 20)));
    assert_eq!(window.initial_size(hints, None), size(50, 60));

    // The rect is wider than the work area.
    let window = Window::new("popup").with_initial_position(over(rect(0, 200, 900, 20)));
    assert_eq!(window.initial_size(hints, None), size(900, 60));
    assert_eq!(window.initial_size(hints, Some(work_area())), size(800, 60));

    // Other requests don't change the size.
    for request in [
        PopupPositionRequest::AtPoint(point(100, 200)),
        PopupPositionRequest::AboveOrBelow(rect(100, 200, 80, 20)),
    ] {
        let window = Window::new("popup").with_initial_position(request);
        assert_eq!(window.initial_size(hints, None), size(50, 60));
    }
    assert_eq!(Window::new("title").initial_size(hints, None), size(50, 60));
}

#[test]
fn native_attributes_place_window_below_or_above_rect() {
    let hints = WindowSizeHints {
        min: size(5, 6),
        preferred: size(50, 100),
    };
    let request = PopupPositionRequest::AboveOrBelow(rect(100, 500, 80, 20));
    let window = Window::new("popup").with_initial_position(request);
    let attributes = window.native_attributes(hints, Some(work_area()), None);
    assert_eq!(
        attributes.position,
        Some(PhysicalPosition::new(100i32, 400i32).into())
    );
    let attributes = window.native_attributes(hints, None, None);
    assert_eq!(
        attributes.position,
        Some(PhysicalPosition::new(100i32, 520i32).into())
    );
}

#[test]
fn mouse_popup_is_off_by_default_and_updated() {
    let mut window = Window::new("title");
    assert!(!window.is_mouse_popup());
    let popup = Window::new("title").with_mouse_popup(true);
    assert!(popup.is_mouse_popup());
    window.update_for_tests(&popup).unwrap();
    assert!(window.is_mouse_popup());
    window.update_for_tests(&Window::new("title")).unwrap();
    assert!(!window.is_mouse_popup());
}
