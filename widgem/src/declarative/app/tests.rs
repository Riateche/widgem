use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue_with_waker},
        input::{Action, KeyCode, MouseInputEvent},
        render_context::RenderContext,
        render_output::RenderOutput,
        style::{ImageStyle, InheritedStyle, ResourceOrigin},
        test_widgets::{
            Broken, Clicker, IdLog, Label, LifecycleLog, Panel, Proxy, Tracked, emit_mouse_input,
            log_events, log_renders, mouse_input_event, test_app, test_app_builder, test_font_path,
            test_pixmap,
        },
        tree::WidgetId,
        widget::{Render, TypeMismatch, UpdateFlags, WidgetCommon},
        widgets::{Button, Image, Layout, Text, Window},
    },
    std::{
        sync::atomic::{AtomicUsize, Ordering},
        thread,
    },
    tracing_test::traced_test,
};

#[test]
fn new_expands_root() {
    let root = Proxy::new(
        Window::new("window")
            .with_child(
                "content",
                Layout::new()
                    .with_child("label", Label::new("hello").arc())
                    .unwrap()
                    .arc(),
            )
            .unwrap()
            .arc(),
    );
    let app = test_app(root).unwrap();
    let tree = app.tree();
    assert_eq!(tree.len(), 5);
    let path = ".0.content.label.0".parse().unwrap();
    assert_eq!(
        tree.widget_at::<Text>(&path).unwrap().text(),
        "hello clicks=0 highlighted=false"
    );
}

#[test]
fn new_with_text_root() {
    let app = test_app(Text::new("only")).unwrap();
    assert_eq!(
        app.tree().dump(),
        "root Text { text: \"only\", mouse_events: [], style: Style, common: WidgetCommon }\n"
    );
}

#[test]
fn new_tolerates_render_error() {
    // The root renders fine; the widget it renders fails and gets no children.
    let app = test_app(Proxy::new(Broken::new().arc())).unwrap();
    assert_eq!(app.tree().len(), 2);
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

/// Returns the widgets at the specified paths.
fn ids<const N: usize>(app: &App, paths: [&str; N]) -> [WidgetId; N] {
    paths.map(|at| app.tree().find(&path(at)).unwrap())
}

fn text<'a>(app: &'a App, at: &str) -> &'a str {
    app.tree().widget_at::<Text>(&path(at)).unwrap().text()
}

fn mouse_down() -> MouseInputEvent {
    mouse_input_event(ElementState::Pressed)
}

fn click(app: &mut App, at: &str) {
    emit_mouse_input(app, &path(at), mouse_down()).unwrap();
}

fn press(app: &mut App, at: &str, key: KeyCode) {
    let input = KeyboardInput::new(key, Action::Down);
    app.keyboard_input(&path(at), input).unwrap();
}

/// An application of a `Panel`:
///
/// ```text
/// root               Panel
/// .0                 Layout
/// .0.clicker         Clicker
/// .0.clicker.0       Layout
/// .0.clicker.0.text  Text
/// .0.summary         Text
/// ```
struct PanelApp {
    app: App,
    panel: WidgetId,
    clicker: WidgetId,
    /// Widgets rendered after the creation of the application.
    renders: IdLog,
    /// Widgets whose event handlers were called.
    events: IdLog,
}

fn panel_app() -> PanelApp {
    let mut app = test_app(Panel::new()).unwrap();
    assert_eq!(app.tree().len(), 6);
    PanelApp {
        panel: app.tree().root(),
        clicker: app.tree().find(&path(".0.clicker")).unwrap(),
        renders: log_renders(app.tree_mut()),
        events: log_events(app.tree_mut()),
        app,
    }
}

#[test]
fn mouse_input_calls_handler_and_rerenders() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    assert_eq!(text(&app, ".0.text"), r#"clicks=0 typed="""#);
    click(&mut app, ".0");
    assert_eq!(text(&app, ".0.text"), r#"clicks=1 typed="""#);
    click(&mut app, ".0");
    assert_eq!(text(&app, ".0.text"), r#"clicks=2 typed="""#);

    // The handler ignores button releases.
    let release = mouse_input_event(ElementState::Released);
    emit_mouse_input(&mut app, &path(".0"), release).unwrap();
    assert_eq!(text(&app, ".0.text"), r#"clicks=2 typed="""#);
}

#[test]
fn keyboard_input_calls_handler_and_rerenders() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    press(&mut app, ".0", KeyCode::Char('h'));
    press(&mut app, ".0", KeyCode::Char('i'));
    press(&mut app, ".0", KeyCode::Space);
    assert_eq!(text(&app, ".0.text"), r#"clicks=0 typed="hi ""#);
    press(&mut app, ".0", KeyCode::Backspace);
    assert_eq!(text(&app, ".0.text"), r#"clicks=0 typed="hi""#);
}

#[test]
fn input_keeps_persistent_widgets() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let ids = |app: &App| ["root", ".0", ".0.text"].map(|at| app.tree().find(&path(at)).unwrap());
    let before = ids(&app);
    click(&mut app, ".0");
    assert_eq!(ids(&app), before);
    assert_eq!(app.tree().len(), 3);
}

#[test]
fn handler_is_not_called_after_it_is_no_longer_registered() {
    let mut app = test_app(Clicker::new(2)).unwrap();
    let events = log_events(app.tree_mut());
    click(&mut app, ".0");
    click(&mut app, ".0");
    assert_eq!(text(&app, ".0.text"), r#"clicks=2 typed="""#);
    assert_eq!(events.take().len(), 2);
    // The last render has not registered the mouse handler.
    let layout = app.tree().widget_at::<Layout>(&path(".0")).unwrap();
    assert_eq!(
        layout
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
    assert_ne!(
        layout
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        0
    );

    click(&mut app, ".0");
    assert_eq!(text(&app, ".0.text"), r#"clicks=2 typed="""#);
    assert_eq!(events.take(), []);
}

#[test]
fn input_without_handler_changes_nothing() {
    let mut s = panel_app();
    let before = s.app.tree().dump();
    click(&mut s.app, ".0.summary");
    click(&mut s.app, ".0");
    assert_eq!(s.app.tree().dump(), before);
    assert_eq!(s.events.take(), []);
    assert_eq!(s.renders.take(), []);
}

#[test]
fn event_emitted_by_handler_is_processed() {
    let mut s = panel_app();
    assert_eq!(text(&s.app, ".0.summary"), "clicker clicks=0");
    // The clicker handles the click and emits `clicked`, which is handled by the panel.
    click(&mut s.app, ".0.clicker.0");
    assert_eq!(s.events.take(), [s.clicker, s.panel]);
    assert_eq!(text(&s.app, ".0.clicker.0.text"), r#"clicks=1 typed="""#);
    assert_eq!(text(&s.app, ".0.summary"), "clicker clicks=1");
}

#[test]
fn widgets_that_handled_events_are_rendered_once() {
    let mut s = panel_app();
    click(&mut s.app, ".0.clicker.0");
    // The panel renders an equal clicker, so the clicker is rendered separately.
    let expected = [
        "root",
        ".0",
        ".0.summary",
        ".0.clicker",
        ".0.clicker.0",
        ".0.clicker.0.text",
    ];
    assert_eq!(s.renders.take(), ids(&s.app, expected));
}

#[test]
fn only_changed_subtree_is_rendered() {
    let mut s = panel_app();
    // Only the clicker handles its keyboard input.
    press(&mut s.app, ".0.clicker.0", KeyCode::Char('a'));
    assert_eq!(text(&s.app, ".0.clicker.0.text"), r#"clicks=0 typed="a""#);
    assert_eq!(s.events.take(), [s.clicker]);
    // The layout that receives the input is rendered, then the clicker that handles it.
    let expected = [
        ".0.clicker.0",
        ".0.clicker",
        ".0.clicker.0",
        ".0.clicker.0.text",
    ];
    assert_eq!(s.renders.take(), ids(&s.app, expected));
}

#[test]
fn handler_can_remove_and_restore_widgets() {
    let mut s = panel_app();
    press(&mut s.app, ".0.clicker.0", KeyCode::Char('a'));
    let clicker_paths = [
        ".0.clicker.0",
        ".0.clicker",
        ".0.clicker.0",
        ".0.clicker.0.text",
    ];
    assert_eq!(s.renders.take(), ids(&s.app, clicker_paths));

    press(&mut s.app, ".0", KeyCode::Space);
    assert_eq!(s.app.tree().len(), 3);
    assert!(!s.app.tree().contains(s.clicker));
    assert_eq!(s.renders.take(), ids(&s.app, [".0", "root", ".0"]));

    // The new clicker has no state of the old one.
    press(&mut s.app, ".0", KeyCode::Space);
    assert_eq!(s.app.tree().len(), 6);
    assert_eq!(text(&s.app, ".0.clicker.0.text"), r#"clicks=0 typed="""#);
    let new_clicker = s.app.tree().find(&path(".0.clicker")).unwrap();
    assert_ne!(new_clicker, s.clicker);
    let expected = [
        ".0",
        "root",
        ".0",
        ".0.clicker",
        ".0.clicker.0",
        ".0.clicker.0.text",
    ];
    assert_eq!(s.renders.take(), ids(&s.app, expected));
}

#[test]
fn event_for_removed_widget_is_discarded() {
    let mut s = panel_app();
    // Keep the events of the clicker's layout, which call the clicker.
    let layout = s
        .app
        .tree()
        .widget_at::<Layout>(&path(".0.clicker.0"))
        .unwrap();
    let mouse_events = layout
        .as_widget_with_mouse_events()
        .unwrap()
        .mouse_events()
        .clone();
    press(&mut s.app, ".0", KeyCode::Space);
    assert!(!s.app.tree().contains(s.clicker));
    let before = s.app.tree().dump();
    s.events.take();
    s.renders.take();

    mouse_events.mouse_input.emit(mouse_down());
    s.app.process_events().unwrap();
    assert_eq!(s.app.tree().dump(), before);
    assert_eq!(s.events.take(), []);
    assert_eq!(s.renders.take(), []);
}

#[test]
fn process_events_without_events_does_nothing() {
    let mut s = panel_app();
    s.app.process_events().unwrap();
    assert_eq!(s.events.take(), []);
    assert_eq!(s.renders.take(), []);
}

#[traced_test]
#[test]
fn failed_handler_is_logged_and_widget_is_rerendered() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let root = app.tree().root();
    let renders = log_renders(app.tree_mut());
    press(&mut app, ".0", KeyCode::Enter);
    assert!(logs_contain("event handler failed: Enter is not supported"));
    // The layout that receives the input is rendered, then the clicker whose handler failed.
    let layout = ids(&app, [".0"])[0];
    assert_eq!(renders.take(), [layout, root, layout]);
    assert_eq!(text(&app, ".0.text"), r#"clicks=0 typed="""#);
    press(&mut app, ".0", KeyCode::Char('a'));
    assert_eq!(text(&app, ".0.text"), r#"clicks=0 typed="a""#);
}

#[test]
fn input_at_unknown_path_is_an_error() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let error = emit_mouse_input(&mut app, &path(".0.missing"), mouse_down()).unwrap_err();
    assert_eq!(error.to_string(), "no widget at .0.missing");
    let input = KeyboardInput::new(KeyCode::Space, Action::Down);
    let error = app.keyboard_input(&path(".0.0"), input).unwrap_err();
    assert_eq!(error.to_string(), "no widget at .0.0");
}

#[test]
fn input_on_widget_without_events_is_an_error() {
    let layout = Layout::new().with_child("a", Text::new("a").arc()).unwrap();
    let mut app = test_app(Proxy::new(layout.arc())).unwrap();
    let key = KeyboardInput::new(KeyCode::Space, Action::Down);

    // Root widget has no events.
    let error = emit_mouse_input(&mut app, &path("root"), mouse_down()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "widget at root does not have mouse events"
    );
    let error = app.keyboard_input(&path("root"), key).unwrap_err();
    assert_eq!(
        error.to_string(),
        "widget at root does not have keyboard events"
    );

    // A `Text` has only mouse events.
    emit_mouse_input(&mut app, &path(".0.a"), mouse_down()).unwrap();
    let error = app.keyboard_input(&path(".0.a"), key).unwrap_err();
    assert_eq!(
        error.to_string(),
        "widget at .0.a does not have keyboard events"
    );
}

fn text_width(app: &App) -> Option<i32> {
    let tree = app.tree();
    let style = tree.item_style(tree.root()).unwrap();
    style.width.map(|width| width.to_i32())
}

fn border_width(app: &App, at: &str) -> i32 {
    let tree = app.tree();
    let id = tree.find(&at.parse().unwrap()).unwrap();
    tree.container_style(id).unwrap().border.width.to_i32()
}

#[test]
fn new_uses_built_in_theme() {
    let app = test_app(Button::new("ok")).unwrap();
    let rules = app.system().style_sheets().rules().len();
    assert!(rules > 10);
    assert_eq!(border_width(&app, "root"), 1);

    let default = test_app_builder(Button::new("ok")).build().unwrap();
    assert_eq!(default.system().style_sheets().rules().len(), rules);
}

#[test]
fn builder_without_theme() {
    let app = test_app_builder(Button::new("ok"))
        .with_theme(Theme::empty())
        .build()
        .unwrap();
    assert!(app.system().style_sheets().rules().is_empty());
    let tree = app.tree();
    assert_eq!(
        **tree.inherited_style(tree.root()).unwrap(),
        InheritedStyle::default()
    );
    assert_eq!(border_width(&app, "root"), 0);
}

#[test]
fn builder_style_sheets_take_priority_in_order_of_addition() {
    let theme = Theme::empty()
        .with_style_sheet(Arc::new(StyleSheet::parse("Text { width: 1px }").unwrap()));
    let build = |sheets: &[&str]| {
        let mut builder = test_app_builder(Text::new("a")).with_theme(theme.clone());
        for css in sheets {
            builder = builder.with_css(css).unwrap();
        }
        builder.build().unwrap()
    };
    assert_eq!(text_width(&build(&[])), Some(1));
    assert_eq!(text_width(&build(&["Text { width: 2px }"])), Some(2));
    assert_eq!(
        text_width(&build(&["Text { width: 2px }", "Text { width: 3px }"])),
        Some(3)
    );
    // The theme applies where the added stylesheets say nothing.
    assert_eq!(text_width(&build(&["Image { width: 2px }"])), Some(1));
}

#[test]
fn css_added_later_takes_priority_over_builder_style_sheets() {
    let mut app = test_app_builder(Text::new("a"))
        .with_css("Text { width: 2px }")
        .unwrap()
        .build()
        .unwrap();
    app.system_mut().add_css("Text { width: 4px }").unwrap();
    assert_eq!(text_width(&app), Some(2));
    app.process_events().unwrap();
    assert_eq!(text_width(&app), Some(4));
}

#[test]
fn builder_rejects_invalid_css() {
    let err = test_app_builder(Text::new("a"))
        .with_css("Text > { width: 1px }")
        .unwrap_err();
    assert!(err.to_string().contains("invalid CSS"), "{err}");
}

#[test]
fn builder_style_sheet_keeps_its_origin() {
    let sheet = StyleSheet::parse("Image { content: url('a.svg') }")
        .unwrap()
        .with_origin(ResourceOrigin::bundle([("a.svg", &b"<svg/>"[..])]));
    let app = test_app_builder(Image::new(test_pixmap()))
        .with_theme(Theme::empty())
        .with_style_sheet(Arc::new(sheet))
        .build()
        .unwrap();
    let style = app.tree().style_at::<ImageStyle>(&"root".parse().unwrap());
    let content = style.unwrap().content.as_ref().unwrap();
    assert_eq!(content.path(), "a.svg");
    assert_eq!(&*content.load().unwrap(), b"<svg/>");
}

/// Font families available to the application.
fn font_families(app: &mut App) -> Vec<String> {
    let font_system = app.system_mut().font_system_mut();
    let mut families: Vec<String> = font_system
        .db()
        .faces()
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect();
    families.sort();
    families.dedup();
    families
}

#[test]
fn builder_without_fonts() {
    let mut app = App::builder(Text::new("a"))
        .with_system_fonts(false)
        .build()
        .unwrap();
    assert_eq!(font_families(&mut app), Vec::<String>::new());
}

#[test]
fn builder_loads_custom_font_and_makes_it_default() {
    let mut app = App::builder(Text::new("a"))
        .with_system_fonts(false)
        .with_font(test_font_path())
        .build()
        .unwrap();
    assert_eq!(font_families(&mut app), ["Noto Sans"]);
    let font_system = app.system_mut().font_system_mut();
    assert_eq!(
        font_system
            .db()
            .family_name(&cosmic_text::fontdb::Family::SansSerif),
        "Noto Sans"
    );
}

#[test]
#[traced_test]
fn builder_skips_missing_font_file() {
    let mut app = App::builder(Text::new("a"))
        .with_system_fonts(false)
        .with_font("/nonexistent/font.ttf")
        .with_font(test_font_path())
        .build()
        .unwrap();
    assert_eq!(font_families(&mut app), ["Noto Sans"]);
    assert!(logs_contain(
        "failed to load font from \"/nonexistent/font.ttf\""
    ));
}

#[test]
fn builder_keeps_custom_font_with_system_fonts() {
    let mut app = App::builder(Text::new("a"))
        .with_font(test_font_path())
        .build()
        .unwrap();
    assert!(font_families(&mut app).contains(&"Noto Sans".to_string()));
}

#[test]
fn dropping_app_removes_all_widgets_root_last() {
    let log = LifecycleLog::default();
    let content = Tracked::new("inner", &log).arc();
    let app = test_app(Tracked::new("root", &log).with_content(content)).unwrap();
    assert_eq!(log.take(), ["added root", "added inner"]);

    drop(app);
    assert_eq!(log.take(), ["removed inner", "removed root"]);
}

#[test]
fn widgets_are_added_with_the_fonts_of_the_app() {
    /// Fails in `added` if no fonts are loaded.
    #[derive(Debug, Clone)]
    struct NeedsFonts(WidgetCommon);

    impl Render for NeedsFonts {
        fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
            Ok(Text::new("a").arc().into())
        }
    }

    impl Widget for NeedsFonts {
        fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
            new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
            Ok(UpdateFlags::default())
        }

        fn added(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
            assert_eq!(event.system().font_system_mut().db().len(), 1);
            Ok(())
        }

        fn clone_box(&self) -> WidgetBox {
            self.clone().boxed()
        }

        fn common(&self) -> &WidgetCommon {
            &self.0
        }

        fn common_mut(&mut self) -> &mut WidgetCommon {
            &mut self.0
        }
    }

    test_app_builder(NeedsFonts(WidgetCommon::default()))
        .with_font(test_font_path())
        .build()
        .unwrap();
}

// Windows and quitting.

/// Renders a `Layout` with a `main` window and, if `with_extra` is set,
/// an `extra` window that ignores close requests.
///
/// When the `main` window is requested to close, the widget stops rendering it,
/// or exits the application with `exit_status` if it's specified.
#[derive(Debug, Clone, Widget)]
struct Closable {
    #[required]
    with_extra: bool,
    #[required]
    exit_status: Option<i32>,
    #[hidden]
    closed: bool,
    common: WidgetCommon,
}

impl Closable {
    fn close_requested(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if let Some(status) = self.exit_status {
            event.system().exit(status);
        } else {
            self.closed = true;
        }
        Ok(())
    }
}

impl Render for Closable {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut layout = Layout::new();
        if !self.closed {
            let window = Window::new("main").on_close_requested(ctx, Self::close_requested);
            layout = layout.with_child("main", window.arc())?;
        }
        if self.with_extra {
            layout = layout.with_child("extra", Window::new("extra").arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn window_count(app: &App) -> usize {
    app.tree().windows().count()
}

/// Requests the window at the specified path to close.
fn request_close(app: &mut App, at: &str) {
    let [window] = ids(app, [at]);
    app.close_requested(window).unwrap();
}

#[test]
fn exit_requested_by_handler() {
    let mut app = test_app(Closable::new(false, Some(7))).unwrap();
    assert_eq!(app.exit_status(), None);
    request_close(&mut app, ".0.main");
    assert_eq!(app.exit_status(), Some(7));
    assert_eq!(app.system().exit_status(), Some(7));
    // The window is still there.
    assert_eq!(window_count(&app), 1);
}

#[test]
fn exit_after_last_window_closes() {
    let mut app = test_app(Closable::new(false, None)).unwrap();
    assert_eq!(window_count(&app), 1);
    assert_eq!(app.exit_status(), None);
    request_close(&mut app, ".0.main");
    assert_eq!(window_count(&app), 0);
    assert_eq!(app.exit_status(), Some(0));
    assert_eq!(app.system().exit_status(), None);
}

#[test]
fn exit_after_last_window_closes_can_be_turned_off() {
    let mut app = test_app_builder(Closable::new(false, None))
        .with_exit_after_last_window_closes(false)
        .build()
        .unwrap();
    request_close(&mut app, ".0.main");
    assert_eq!(window_count(&app), 0);
    assert_eq!(app.exit_status(), None);

    app.system_mut().exit(2);
    assert_eq!(app.exit_status(), Some(2));
}

#[test]
fn no_exit_while_another_window_exists() {
    let mut app = test_app(Closable::new(true, None)).unwrap();
    assert_eq!(window_count(&app), 2);
    request_close(&mut app, ".0.main");
    assert_eq!(window_count(&app), 1);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn unhandled_close_request_does_nothing() {
    let mut app = test_app(Closable::new(true, None)).unwrap();
    request_close(&mut app, ".0.extra");
    assert_eq!(window_count(&app), 2);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn no_exit_without_windows() {
    let mut app = test_app(Text::new("only")).unwrap();
    app.process_events().unwrap();
    assert_eq!(window_count(&app), 0);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn close_can_only_be_requested_for_window() {
    let mut app = test_app(Closable::new(false, None)).unwrap();
    let [layout] = ids(&app, [".0"]);
    let error = app.close_requested(layout).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("widget {layout} is not a Window")
    );
    assert_eq!(window_count(&app), 1);
}

#[test]
fn queue_with_waker_is_handled_by_process_events() {
    // This is how an application works in an event loop.
    let wakes = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = event_queue_with_waker(16, {
        let wakes = Arc::clone(&wakes);
        move || {
            wakes.fetch_add(1, Ordering::SeqCst);
        }
    });
    let mut app = test_app_builder(Closable::new(false, None))
        .build_with_sender(sender.clone(), receiver)
        .unwrap();
    let renders = log_renders(app.tree_mut());
    let [root, layout] = ids(&app, ["root", ".0"]);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);

    // An event emitted while the application handles input is handled right away.
    request_close(&mut app, ".0.main");
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    // The layout no longer contains the window.
    assert_eq!(renders.take(), [root, layout]);
    assert_eq!(window_count(&app), 0);
    assert!(app.tree().find(&path(".0.main")).is_none());
    assert_eq!(app.exit_status(), Some(0));

    // A call added from another thread waits in the queue until the application
    // is woken up.
    thread::spawn(move || sender.push(root, |_widget, system| system.exit(3)))
        .join()
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert_eq!(app.system().exit_status(), None);
    assert_eq!(renders.take(), []);
    app.process_events().unwrap();
    assert_eq!(app.system().exit_status(), Some(3));
    assert_eq!(renders.take(), [root]);

    // Being woken up when there is nothing in the queue is fine.
    app.process_events().unwrap();
    assert_eq!(renders.take(), []);
}

#[test]
fn builder_sets_scale_of_windows() {
    let app = test_app_builder(Closable::new(true, None))
        .with_scale(1.5)
        .build()
        .unwrap();
    for at in [".0.main", ".0.extra"] {
        let window = app.tree().widget_at::<Window>(&path(at)).unwrap();
        assert_eq!(window.scale(), 1.5);
    }
    assert_eq!(app.system().fixed_scale(), Some(1.5));
}
