use {
    super::*,
    crate::{
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, EventEmitter, EventQueueSender, event_queue_with_waker},
        input::{MouseEvents, MouseInputEvent, WidgetWithMouseEvents},
        key::Key,
        property::Property,
        style::{ImageStyle, InheritedStyle, ResourceOrigin, WidgetWithStyle},
        test_widgets::{
            Broken, Caption, Clicker, IdLog, KeyCode, LifecycleLog, Panel, Proxy, Tracked,
            advance_time, click_at, deliver_mouse_input, key_input, log_builds, log_events,
            mouse_input_event, test_app, test_app_builder, test_font_path, test_pixmap,
        },
        tree::WidgetId,
        types::{Point, PpxSuffix, Rect},
        widget::{Build, TypeMismatch, UpdateFlags, WidgetCommon},
        widgets::{Block, Button, Image, Text, Window},
    },
    derive_more::Debug,
    std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
        time::Duration,
    },
    tracing_test::traced_test,
};

#[test]
fn new_expands_root() {
    let root = Proxy::new(
        Window::new("window")
            .with_child(
                Block::new()
                    .with_child(Caption::new("hello").with_key("label").arc())
                    .unwrap()
                    .with_key("content")
                    .arc(),
            )
            .unwrap()
            .arc(),
    );
    let app = test_app(root).unwrap();
    let tree = app.ui();
    assert_eq!(tree.len(), 5);
    let path = ".#0.content.label.#0".parse().unwrap();
    assert_eq!(
        tree.widget_at::<Text>(&path).unwrap().text(),
        "hello clicks=0 highlighted=false"
    );
}

#[test]
fn new_with_text_root() {
    let app = test_app(Text::new().with_text("only")).unwrap();
    assert_eq!(
        app.ui().dump(),
        "root Text { text: Specified(\"only\"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }\n"
    );
}

#[test]
fn new_tolerates_build_error() {
    // The root builds fine; the widget it builds fails and gets no children.
    let app = test_app(Proxy::new(Broken::new().arc())).unwrap();
    assert_eq!(app.ui().len(), 2);
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

/// Returns the widgets at the specified paths.
fn ids<const N: usize>(app: &App, paths: [&str; N]) -> [WidgetId; N] {
    paths.map(|at| app.ui().find(&path(at)).unwrap())
}

fn text<'a>(app: &'a App, at: &str) -> &'a str {
    app.ui().widget_at::<Text>(&path(at)).unwrap().text()
}

fn mouse_down() -> MouseInputEvent {
    mouse_input_event(ElementState::Pressed)
}

fn click(app: &mut App, at: &str) {
    deliver_mouse_input(app, &path(at), mouse_down()).unwrap();
}

fn press(app: &mut App, at: &str, key: KeyCode) {
    let input = key_input(key, ElementState::Pressed);
    app.keyboard_input(&path(at), input).unwrap();
}

/// An application of a `Panel`:
///
/// ```text
/// root               Panel
/// .0                 Block
/// .0.clicker         Clicker
/// .0.clicker.0       Block
/// .0.clicker.0.text  Text
/// .0.summary         Text
/// ```
struct PanelApp {
    app: App,
    panel: WidgetId,
    clicker: WidgetId,
    /// Widgets built after the creation of the application.
    builds: IdLog,
    /// Widgets whose event handlers were called.
    events: IdLog,
    /// Adds event handler calls to the queue of the application.
    sender: EventQueueSender,
}

fn panel_app() -> PanelApp {
    let (sender, receiver) = event_queue(DEFAULT_EVENT_QUEUE_CAPACITY);
    let mut app = test_app_builder(Panel::new())
        .build_with_sender(sender.clone(), receiver)
        .unwrap();
    assert_eq!(app.ui().len(), 6);
    PanelApp {
        sender,
        panel: app.ui().root(),
        clicker: app.ui().find(&path(".#0.clicker")).unwrap(),
        builds: log_builds(app.ui_mut()),
        events: log_events(app.ui_mut()),
        app,
    }
}

#[test]
fn mouse_input_calls_handler_and_rebuilds() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    assert_eq!(text(&app, ".#0.text"), r#"clicks=0 typed="""#);
    click(&mut app, ".#0");
    assert_eq!(text(&app, ".#0.text"), r#"clicks=1 typed="""#);
    click(&mut app, ".#0");
    assert_eq!(text(&app, ".#0.text"), r#"clicks=2 typed="""#);

    // The handler ignores button releases.
    let release = mouse_input_event(ElementState::Released);
    deliver_mouse_input(&mut app, &path(".#0"), release).unwrap();
    assert_eq!(text(&app, ".#0.text"), r#"clicks=2 typed="""#);
}

#[test]
fn keyboard_input_calls_handler_and_rebuilds() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    press(&mut app, "root", KeyCode::Char('h'));
    press(&mut app, "root", KeyCode::Char('i'));
    press(&mut app, "root", KeyCode::Space);
    assert_eq!(text(&app, ".#0.text"), r#"clicks=0 typed="hi ""#);
    press(&mut app, "root", KeyCode::Backspace);
    assert_eq!(text(&app, ".#0.text"), r#"clicks=0 typed="hi""#);
}

#[test]
fn input_keeps_persistent_widgets() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let ids = |app: &App| ["root", ".#0", ".#0.text"].map(|at| app.ui().find(&path(at)).unwrap());
    let before = ids(&app);
    click(&mut app, ".#0");
    assert_eq!(ids(&app), before);
    assert_eq!(app.ui().len(), 3);
}

#[test]
fn handler_is_not_called_after_it_is_no_longer_registered() {
    let mut app = test_app(Clicker::new(2)).unwrap();
    let events = log_events(app.ui_mut());
    click(&mut app, ".#0");
    click(&mut app, ".#0");
    assert_eq!(text(&app, ".#0.text"), r#"clicks=2 typed="""#);
    assert_eq!(events.take().len(), 2);
    // The last build has not registered the mouse handler.
    let layout = app.ui().widget_at::<Block>(&path(".#0")).unwrap();
    assert_eq!(
        layout
            .as_widget_with_mouse_events()
            .unwrap()
            .as_ref()
            .mouse_input
            .handler_counts(),
        (0, 0)
    );

    click(&mut app, ".#0");
    assert_eq!(text(&app, ".#0.text"), r#"clicks=2 typed="""#);
    assert_eq!(events.take(), []);
}

#[test]
fn input_without_handler_changes_nothing() {
    let mut s = panel_app();
    let before = s.app.ui().dump();
    click(&mut s.app, ".#0.summary");
    click(&mut s.app, ".#0");
    assert_eq!(s.app.ui().dump(), before);
    assert_eq!(s.events.take(), []);
    // Only the widgets that have received the input are built.
    assert_eq!(s.builds.take(), ids(&s.app, [".#0.summary", ".#0"]));
}

#[test]
fn event_emitted_by_handler_is_processed() {
    let mut s = panel_app();
    assert_eq!(text(&s.app, ".#0.summary"), "clicker clicks=0");
    // The clicker handles the click and emits `clicked`, which is handled by the panel.
    click(&mut s.app, ".#0.clicker.#0");
    assert_eq!(s.events.take(), [s.clicker, s.panel]);
    assert_eq!(text(&s.app, ".#0.clicker.#0.text"), r#"clicks=1 typed="""#);
    assert_eq!(text(&s.app, ".#0.summary"), "clicker clicks=1");
}

#[test]
fn widgets_that_handled_events_are_built_once() {
    let mut s = panel_app();
    click(&mut s.app, ".#0.clicker.#0");
    // The panel builds an equal clicker, so the clicker is built separately.
    let expected = [
        "root",
        ".#0",
        ".#0.summary",
        ".#0.clicker",
        ".#0.clicker.#0",
        ".#0.clicker.#0.text",
    ];
    assert_eq!(s.builds.take(), ids(&s.app, expected));
}

#[test]
fn only_changed_subtree_is_built() {
    let mut s = panel_app();
    // Only the clicker handles its keyboard input.
    press(&mut s.app, ".#0.clicker", KeyCode::Char('a'));
    assert_eq!(text(&s.app, ".#0.clicker.#0.text"), r#"clicks=0 typed="a""#);
    // No event is emitted.
    assert_eq!(s.events.take(), []);
    let expected = [".#0.clicker", ".#0.clicker.#0", ".#0.clicker.#0.text"];
    assert_eq!(s.builds.take(), ids(&s.app, expected));
}

#[test]
fn handler_can_remove_and_restore_widgets() {
    let mut s = panel_app();
    press(&mut s.app, ".#0.clicker", KeyCode::Char('a'));
    let clicker_paths = [".#0.clicker", ".#0.clicker.#0", ".#0.clicker.#0.text"];
    assert_eq!(s.builds.take(), ids(&s.app, clicker_paths));

    press(&mut s.app, "root", KeyCode::Space);
    assert_eq!(s.app.ui().len(), 3);
    assert!(!s.app.ui().contains(s.clicker));
    assert_eq!(s.builds.take(), ids(&s.app, ["root", ".#0"]));

    // The new clicker has no state of the old one.
    press(&mut s.app, "root", KeyCode::Space);
    assert_eq!(s.app.ui().len(), 6);
    assert_eq!(text(&s.app, ".#0.clicker.#0.text"), r#"clicks=0 typed="""#);
    let new_clicker = s.app.ui().find(&path(".#0.clicker")).unwrap();
    assert_ne!(new_clicker, s.clicker);
    let expected = [
        "root",
        ".#0",
        ".#0.clicker",
        ".#0.clicker.#0",
        ".#0.clicker.#0.text",
    ];
    assert_eq!(s.builds.take(), ids(&s.app, expected));
}

#[test]
fn event_for_removed_widget_is_discarded() {
    let mut s = panel_app();
    // An event of the clicker's layout that calls the clicker.
    let mut emitter = EventEmitter::new();
    let ctx = BuildContext::new(s.clicker, &s.sender);
    emitter.add_handler(&ctx, |clicker: &mut Clicker, _: Event<'_, ()>| {
        clicker.clicks += 1;
        Ok(())
    });
    press(&mut s.app, "root", KeyCode::Space);
    assert!(!s.app.ui().contains(s.clicker));
    let before = s.app.ui().dump();
    s.events.take();
    s.builds.take();

    emitter.emit(());
    s.app.process_events().unwrap();
    assert_eq!(s.app.ui().dump(), before);
    assert_eq!(s.events.take(), []);
    assert_eq!(s.builds.take(), []);
}

#[test]
fn process_events_without_events_does_nothing() {
    let mut s = panel_app();
    s.app.process_events().unwrap();
    assert_eq!(s.events.take(), []);
    assert_eq!(s.builds.take(), []);
}

#[traced_test]
#[test]
fn failed_handler_is_logged_and_widget_is_rebuilt() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let root = app.ui().root();
    let builds = log_builds(app.ui_mut());
    press(&mut app, "root", KeyCode::Enter);
    assert!(logs_contain(
        "`keyboard_input` handler failed: Enter is not supported"
    ));
    // The clicker whose callback failed is built.
    assert_eq!(builds.take(), [root, ids(&app, [".#0"])[0]]);
    assert_eq!(text(&app, ".#0.text"), r#"clicks=0 typed="""#);
    press(&mut app, "root", KeyCode::Char('a'));
    assert_eq!(text(&app, ".#0.text"), r#"clicks=0 typed="a""#);
}

#[test]
fn input_at_unknown_path_is_an_error() {
    let mut app = test_app(Clicker::new(10)).unwrap();
    let error = deliver_mouse_input(&mut app, &path(".#0.missing"), mouse_down()).unwrap_err();
    assert_eq!(error.to_string(), "no widget at .#0.missing");
    let input = key_input(KeyCode::Space, ElementState::Pressed);
    let error = app.keyboard_input(&path(".#0.#0"), input).unwrap_err();
    assert_eq!(error.to_string(), "no widget at .#0.#0");
}

#[test]
fn input_on_widget_without_events_is_an_error() {
    let layout = Block::new()
        .with_child(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    let mut app = test_app(Proxy::new(layout.arc())).unwrap();
    let key = key_input(KeyCode::Space, ElementState::Pressed);

    // Root widget has no events.
    let error = deliver_mouse_input(&mut app, &path("root"), mouse_down()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "widget at root does not have mouse events"
    );
    let error = app.keyboard_input(&path("root"), key.clone()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "widget at root does not have keyboard events"
    );

    // A `Text` has both, but it doesn't consume keys unless it's editable.
    deliver_mouse_input(&mut app, &path(".#0.a"), mouse_down()).unwrap();
    assert!(!app.keyboard_input(&path(".#0.a"), key).unwrap());
}

fn text_width(app: &App) -> Option<i32> {
    let tree = app.ui();
    let style = tree.item_style(tree.root()).unwrap();
    style.width.map(|width| width.to_i32())
}

fn border_width(app: &App, at: &str) -> i32 {
    let tree = app.ui();
    let id = tree.find(&at.parse().unwrap()).unwrap();
    tree.common_style(id).unwrap().border.width.top.to_i32()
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
    let tree = app.ui();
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
        let mut builder = test_app_builder(Text::new().with_text("a")).with_theme(theme.clone());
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
    let mut app = test_app_builder(Text::new().with_text("a"))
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
    let err = test_app_builder(Text::new().with_text("a"))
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
    let style = app.ui().style_at::<ImageStyle>(&"root".parse().unwrap());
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
    let mut app = App::builder(Text::new().with_text("a"))
        .with_system_fonts(false)
        .build()
        .unwrap();
    assert_eq!(font_families(&mut app), Vec::<String>::new());
}

#[test]
fn builder_loads_custom_font_and_makes_it_default() {
    let mut app = App::builder(Text::new().with_text("a"))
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
    let mut app = App::builder(Text::new().with_text("a"))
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
    let mut app = App::builder(Text::new().with_text("a"))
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

    impl Build for NeedsFonts {
        fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
            Ok(Text::new().with_text("a").arc().into())
        }
    }

    impl Widget for NeedsFonts {
        fn update(
            &mut self,
            new: &dyn Widget,
            _event: Event<'_, ()>,
        ) -> Result<UpdateFlags, TypeMismatch> {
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

/// Builds a `Block` with a `main` window and, if `with_extra` is set,
/// an `extra` window that ignores close requests.
///
/// When the `main` window is requested to close, the widget stops building it,
/// or exits the application with `exit_status` if it's specified.
#[derive(Debug, Clone, Widget)]
struct Closable {
    #[property(required)]
    with_extra: Property<bool>,
    #[property(required)]
    exit_status: Property<Option<i32>>,
    closed: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Closable {
    fn close_requested(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if let Some(status) = self.exit_status() {
            event.system().exit(status);
        } else {
            self.closed = true;
        }
        Ok(())
    }
}

impl Build for Closable {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut layout = Block::new();
        if !self.closed {
            let window = Window::new("main").on_close_requested(ctx, Self::close_requested);
            layout = layout.with_child(window.with_key("main").arc())?;
        }
        if self.with_extra() {
            layout = layout.with_child(Window::new("extra").with_key("extra").arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn window_count(app: &App) -> usize {
    app.ui().windows().count()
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
    request_close(&mut app, ".#0.main");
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
    request_close(&mut app, ".#0.main");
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
    request_close(&mut app, ".#0.main");
    assert_eq!(window_count(&app), 0);
    assert_eq!(app.exit_status(), None);

    app.system_mut().exit(2);
    assert_eq!(app.exit_status(), Some(2));
}

#[test]
fn no_exit_while_another_window_exists() {
    let mut app = test_app(Closable::new(true, None)).unwrap();
    assert_eq!(window_count(&app), 2);
    request_close(&mut app, ".#0.main");
    assert_eq!(window_count(&app), 1);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn close_request_without_handler_quits() {
    let mut app = test_app(Closable::new(true, None)).unwrap();
    request_close(&mut app, ".#0.extra");
    // The windows are not removed: the application is going to quit.
    assert_eq!(window_count(&app), 2);
    assert_eq!(app.exit_status(), Some(0));
    assert_eq!(app.system().exit_status(), Some(0));
}

#[test]
fn quit_on_window_close_can_be_turned_off() {
    let mut app = test_app_builder(Closable::new(true, None))
        .with_quit_on_window_close(false)
        .build()
        .unwrap();
    request_close(&mut app, ".#0.extra");
    assert_eq!(window_count(&app), 2);
    assert_eq!(app.exit_status(), None);

    // A window that has a handler works in the same way with either setting.
    request_close(&mut app, ".#0.main");
    assert_eq!(window_count(&app), 1);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn removing_window_does_not_quit_because_of_quit_on_window_close() {
    let mut app = test_app(Closable::new(true, None)).unwrap();
    // The handler of the window removes it.
    request_close(&mut app, ".#0.main");
    assert_eq!(window_count(&app), 1);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn hidden_window_is_not_shown() {
    let mut app = test_app_builder(Closable::new(true, None))
        .with_css(".hidden { display: none }")
        .unwrap()
        .build()
        .unwrap();
    let [main, extra, layout] = ids(&app, [".#0.main", ".#0.extra", ".#0"]);
    assert!(app.is_window_shown(main));
    assert!(app.is_window_shown(extra));
    // Only a `Window` has an OS window.
    assert!(!app.is_window_shown(layout));

    // A window is hidden together with the widget that contains it.
    let mut hidden = app.ui().widget(layout).unwrap().clone_box();
    let block = hidden.downcast_mut::<Block>().unwrap();
    *block = block.clone().with_class("hidden");
    app.ui_mut().widget_mut(layout).unwrap().clone_from(&hidden);
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, layout).unwrap();
    app.process_events().unwrap();
    assert!(!app.is_window_shown(main));
    assert!(!app.is_window_shown(extra));
    // Hiding a window is not a request to close it.
    assert_eq!(app.exit_status(), None);
}

#[test]
fn no_exit_without_windows() {
    let mut app = test_app(Text::new().with_text("only")).unwrap();
    app.process_events().unwrap();
    assert_eq!(window_count(&app), 0);
    assert_eq!(app.exit_status(), None);
}

#[test]
fn close_can_only_be_requested_for_window() {
    let mut app = test_app(Closable::new(false, None)).unwrap();
    let [layout] = ids(&app, [".#0"]);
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
    let builds = log_builds(app.ui_mut());
    let [root, layout] = ids(&app, ["root", ".#0"]);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);

    // An event emitted while the application handles input is handled right away.
    request_close(&mut app, ".#0.main");
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    // The layout no longer contains the window.
    assert_eq!(builds.take(), [root, layout]);
    assert_eq!(window_count(&app), 0);
    assert!(app.ui().find(&path(".#0.main")).is_none());
    assert_eq!(app.exit_status(), Some(0));

    // A call added from another thread waits in the queue until the application
    // is woken up.
    thread::spawn(move || sender.push(root, |_widget, system| system.exit(3)))
        .join()
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert_eq!(app.system().exit_status(), None);
    assert_eq!(builds.take(), []);
    app.process_events().unwrap();
    assert_eq!(app.system().exit_status(), Some(3));
    assert_eq!(builds.take(), [root]);

    // Being woken up when there is nothing in the queue is fine.
    app.process_events().unwrap();
    assert_eq!(builds.take(), []);
}

#[test]
fn builder_sets_scale_of_windows() {
    let app = test_app_builder(Closable::new(true, None))
        .with_scale(1.5)
        .build()
        .unwrap();
    for at in [".#0.main", ".#0.extra"] {
        let window = app.ui().widget_at::<Window>(&path(at)).unwrap();
        assert_eq!(window.scale(), 1.5);
    }
    assert_eq!(app.system().fixed_scale(), Some(1.5));
}

// Style and geometry in events.

/// What an event has told an `Observer` about it.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    event: &'static str,
    font_size: Option<f32>,
    size: Option<Size>,
    /// Position and size of the child `a`.
    a: Option<Rect>,
    pos_in_window: Option<Point>,
    pos_on_desktop: Option<Point>,
    window_rect_on_desktop: Option<Rect>,
}

/// Records what its events tell about its style and its geometry: a press
/// of a mouse button, the `triggered` event of the `Button` it builds (`b`)
/// and the tick of the timer that the press starts. Also builds a `Block` (`a`).
#[derive(Debug, Clone, Widget)]
struct Observer {
    #[provide_extension]
    #[debug(skip)]
    mouse_events: MouseEvents,
    seen: Vec<Seen>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Observer {
    fn record<E>(&mut self, name: &'static str, event: &Event<'_, E>) {
        let geometry = event.geometry();
        self.seen.push(Seen {
            event: name,
            font_size: event
                .style()
                .map(|style| style.inherited().font_size.to_f32()),
            size: geometry.map(|geometry| geometry.size()),
            a: geometry.and_then(|geometry| geometry.child_rect(&Key::from("a"))),
            pos_in_window: event.pos_in_window(),
            pos_on_desktop: event.pos_on_desktop(),
            window_rect_on_desktop: event.window_rect_on_desktop(),
        });
    }

    fn triggered(&mut self, event: Event<'_, ()>) -> anyhow::Result<()> {
        self.record("triggered", &event);
        Ok(())
    }

    fn tick(&mut self, event: Event<'_, ()>) -> anyhow::Result<()> {
        self.record("tick", &event);
        Ok(())
    }
}

impl WidgetWithMouseEvents for Observer {
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        self.record("mouse_input", &event);
        // The timer keeps working without its handle.
        event.system().add_timer(Duration::from_secs(1), Self::tick);
        Ok(true)
    }
}

impl Build for Observer {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let button = Button::new("b").on_triggered(ctx, Self::triggered);
        BuildOutput::new()
            .with_child(Block::new().with_class("a").with_key("a").arc())?
            .with_child(button.with_key("b").arc())
    }
}

const OBSERVER_CSS: &str = "
    Observer { font-size: 20px }
    .a { width: 30px; height: 10px }
    Button { width: 40px; height: 12px }
";

/// Creates an application with an `Observer` (`.0.o`) in a window.
fn observer_app() -> App {
    let window = Window::new("window")
        .with_child(Observer::new().with_key("o").arc())
        .unwrap();
    test_app_builder(Proxy::new(window.arc()))
        .with_theme(Theme::empty())
        .with_css(OBSERVER_CSS)
        .unwrap()
        .with_font(test_font_path())
        .build()
        .unwrap()
}

/// What the `Observer` at the specified path has recorded since the previous call.
fn take_seen(app: &mut App, at: &str) -> Vec<Seen> {
    let [id] = ids(app, [at]);
    let widget = app.ui_mut().widget_mut(id).unwrap();
    mem::take(&mut widget.downcast_mut::<Observer>().unwrap().seen)
}

/// What an event of the `Observer` at `.0.o` is expected to tell
/// while the position of its window on the desktop is not known.
fn expected_seen(app: &App, event: &'static str, font_size: f32) -> Seen {
    let [observer, a] = ids(app, [".#0.o", ".#0.o.a"]);
    let geometry = |id| *app.ui().geometry(id).unwrap().unwrap();
    let rect_in_window = app.ui().rect_in_window(observer).unwrap().unwrap();
    Seen {
        event,
        font_size: Some(font_size),
        size: Some(geometry(observer).size),
        a: Some(geometry(a).rect()),
        pos_in_window: Some(rect_in_window.top_left()),
        pos_on_desktop: None,
        window_rect_on_desktop: None,
    }
}

#[test]
fn events_give_style_and_geometry() {
    let mut app = observer_app();
    let [a] = ids(&app, [".#0.o.a"]);
    let size = app.ui().geometry(a).unwrap().unwrap().size;
    assert_eq!((size.x().to_i32(), size.y().to_i32()), (30, 10));

    // An input event.
    click(&mut app, ".#0.o");
    assert_eq!(
        take_seen(&mut app, ".#0.o"),
        [expected_seen(&app, "mouse_input", 20.0)]
    );
    // An emitted event.
    click_at(&mut app, &path(".#0.o.b"));
    assert_eq!(
        take_seen(&mut app, ".#0.o"),
        [expected_seen(&app, "triggered", 20.0)]
    );
    // A timer.
    advance_time(&mut app, Duration::from_secs(2));
    assert_eq!(
        take_seen(&mut app, ".#0.o"),
        [expected_seen(&app, "tick", 20.0)]
    );
}

#[test]
fn events_give_current_style_and_geometry() {
    let mut app = observer_app();
    let before = expected_seen(&app, "mouse_input", 25.0);
    app.system_mut()
        .add_css("Observer { font-size: 25px } .a { width: 50px; height: 20px }")
        .unwrap();
    app.process_events().unwrap();
    let after = expected_seen(&app, "mouse_input", 25.0);
    assert_ne!(before, after);

    click(&mut app, ".#0.o");
    assert_eq!(take_seen(&mut app, ".#0.o"), [after]);
}

#[test]
fn widget_outside_window_has_style_but_no_geometry() {
    let mut app = test_app_builder(Proxy::new(Observer::new().arc()))
        .with_theme(Theme::empty())
        .with_css(OBSERVER_CSS)
        .unwrap()
        .build()
        .unwrap();
    click(&mut app, ".#0");
    let seen = Seen {
        event: "mouse_input",
        font_size: Some(20.0),
        size: None,
        a: None,
        pos_in_window: None,
        pos_on_desktop: None,
        window_rect_on_desktop: None,
    };
    assert_eq!(take_seen(&mut app, ".#0"), [seen]);
}

fn point(x: i32, y: i32) -> Point {
    Point::new(x.ppx(), y.ppx())
}

#[test]
fn events_give_positions_in_window_and_on_desktop() {
    let mut app = observer_app();
    app.system_mut()
        .add_css("Window { padding: 3px 7px }")
        .unwrap();
    app.process_events().unwrap();
    let [window] = ids(&app, [".#0"]);
    let window_size = app.ui().geometry(window).unwrap().unwrap().size;

    // The position of the window is not known.
    let unplaced = expected_seen(&app, "mouse_input", 20.0);
    assert_eq!(unplaced.pos_in_window, Some(point(7, 3)));
    click(&mut app, ".#0.o");
    assert_eq!(
        take_seen(&mut app, ".#0.o"),
        std::slice::from_ref(&unplaced)
    );

    app.window_moved(window, Some(point(100, 200))).unwrap();
    let placed = |event| Seen {
        event,
        pos_on_desktop: Some(point(107, 203)),
        window_rect_on_desktop: Some(Rect::from_pos_size(point(100, 200), window_size)),
        ..unplaced.clone()
    };
    // An input event.
    click(&mut app, ".#0.o");
    assert_eq!(take_seen(&mut app, ".#0.o"), [placed("mouse_input")]);
    // An emitted event.
    click_at(&mut app, &path(".#0.o.b"));
    assert_eq!(take_seen(&mut app, ".#0.o"), [placed("triggered")]);
    // Timers: one for each press.
    advance_time(&mut app, Duration::from_secs(2));
    assert_eq!(
        take_seen(&mut app, ".#0.o"),
        [placed("tick"), placed("tick")]
    );

    // The window is where the OS has put it last.
    app.window_moved(window, Some(point(-10, 20))).unwrap();
    click(&mut app, ".#0.o");
    let seen = take_seen(&mut app, ".#0.o");
    assert_eq!(seen[0].pos_on_desktop, Some(point(-3, 23)));

    app.window_moved(window, None).unwrap();
    click(&mut app, ".#0.o");
    assert_eq!(take_seen(&mut app, ".#0.o"), [unplaced]);
}

#[test]
fn window_moved_sets_position_of_window() {
    let mut app = observer_app();
    let [window, observer] = ids(&app, [".#0", ".#0.o"]);
    let inner_position = |app: &App| {
        app.ui()
            .widget_at::<Window>(&path(".#0"))
            .unwrap()
            .inner_position()
    };
    assert_eq!(inner_position(&app), None);

    app.window_moved(window, Some(point(100, 200))).unwrap();
    assert_eq!(inner_position(&app), Some(point(100, 200)));
    app.window_moved(window, None).unwrap();
    assert_eq!(inner_position(&app), None);

    assert!(app.window_moved(observer, None).is_err());
    assert!(
        app.window_moved(WidgetId::from_u64(u64::MAX), None)
            .is_err()
    );
}

#[test]
fn cursor_position_on_desktop_follows_pointer() {
    let mut app = observer_app();
    let [window] = ids(&app, [".#0"]);
    let device = DeviceId::dummy();
    assert_eq!(app.system().cursor_pos_on_desktop(), None);

    // The position of the window is not known.
    app.cursor_moved(window, device, point(4, 5)).unwrap();
    assert_eq!(app.system().cursor_pos_on_desktop(), None);

    app.window_moved(window, Some(point(100, 200))).unwrap();
    app.cursor_moved(window, device, point(4, 5)).unwrap();
    assert_eq!(app.system().cursor_pos_on_desktop(), Some(point(104, 205)));
    app.cursor_moved(window, device, point(1, 0)).unwrap();
    assert_eq!(app.system().cursor_pos_on_desktop(), Some(point(101, 200)));

    // It's as of the last movement.
    app.cursor_left(window).unwrap();
    app.window_moved(window, Some(point(0, 0))).unwrap();
    assert_eq!(app.system().cursor_pos_on_desktop(), Some(point(101, 200)));
}

// Geometry in `build`.

/// What a `Gauge` reads in `build`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Reads {
    #[default]
    Nothing,
    Size,
    ContentRect,
    /// Size of the child `c`.
    ChildSize,
    /// Position and size of the child `c`.
    ChildRect,
    /// Size of a child that doesn't exist.
    MissingChild,
}

/// Builds a `Block` (`c`) and records what `build` has read from its geometry.
#[derive(Debug, Clone, Widget)]
struct Gauge {
    #[property(required, copy)]
    reads: Property<Reads>,
    /// Makes `build` fail when the widget has a geometry.
    fail: Property<bool>,
    /// Makes `c` wider than the widget by 10 pixels,
    /// so the widget is larger each time it's built.
    grow: Property<bool>,
    /// `build` cannot change the widget, so what it reads is stored outside of it.
    seen: Arc<Mutex<Vec<String>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Gauge {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let c = Key::from("c");
        let rect = |rect: Rect| {
            let (x, y) = (rect.left().to_i32(), rect.top().to_i32());
            format!(
                "{x},{y} {}x{}",
                rect.size_x().to_i32(),
                rect.size_y().to_i32()
            )
        };
        let size = |size: Size| format!("{}x{}", size.x().to_i32(), size.y().to_i32());
        let seen = match self.reads() {
            Reads::Nothing => Some("nothing".into()),
            Reads::Size => ctx.geometry().map(|geometry| size(geometry.size())),
            Reads::ContentRect => ctx.geometry().map(|geometry| rect(geometry.content_rect())),
            Reads::ChildSize => {
                let geometry = ctx.geometry();
                geometry.and_then(|geometry| geometry.child_size(&c).map(size))
            }
            Reads::ChildRect => {
                let geometry = ctx.geometry();
                geometry.and_then(|geometry| geometry.child_rect(&c).map(rect))
            }
            Reads::MissingChild => {
                let geometry = ctx.geometry();
                geometry.and_then(|geometry| geometry.child_size(&Key::from("missing")).map(size))
            }
        };
        self.seen
            .lock()
            .unwrap()
            .push(seen.unwrap_or("none".into()));

        let mut content = Block::new().with_class("c");
        if self.grow() {
            let width = ctx
                .geometry()
                .map_or(0, |geometry| geometry.size().x().to_i32());
            content = content.with_style(format!("width: {}px", width + 10));
        }
        if self.fail() && ctx.geometry().is_some() {
            anyhow::bail!("gauge is broken");
        }
        BuildOutput::new().with_child(content.with_key("c").arc())
    }
}

const GAUGE_CSS: &str = "
    Gauge { size-policy-x: expanding; size-policy-y: expanding }
    .c { width: 30px; height: 10px }
";

/// Creates an application with a `Gauge` (`.0.g`) in a window.
fn gauge_app(gauge: Gauge) -> App {
    let window = Window::new("window")
        .with_child(gauge.with_key("g").arc())
        .unwrap();
    test_app_builder(Proxy::new(window.arc()))
        .with_theme(Theme::empty())
        .with_css(GAUGE_CSS)
        .unwrap()
        .build()
        .unwrap()
}

/// What the `Gauge` has read in `build` since the previous call.
fn take_gauge(app: &App) -> Vec<String> {
    let gauge = app.ui().widget_at::<Gauge>(&path(".#0.g")).unwrap();
    mem::take(&mut *gauge.seen.lock().unwrap())
}

fn resize_gauge_window(app: &mut App, width: i32, height: i32) {
    let [window] = ids(app, [".#0"]);
    let size = Size::new(width.ppx(), height.ppx());
    app.resized(window, Some(size)).unwrap();
}

/// Adds a stylesheet and brings the application up to date.
fn add_gauge_css(app: &mut App, css: &str) {
    app.system_mut().add_css(css).unwrap();
    app.process_events().unwrap();
}

#[test]
fn widget_that_reads_its_size_is_built_again_when_the_size_changes() {
    let mut app = gauge_app(Gauge::new(Reads::Size));
    // There is no geometry until the layout is calculated.
    assert_eq!(take_gauge(&app), ["none", "30x10"]);

    app.process_events().unwrap();
    assert_eq!(take_gauge(&app), [] as [&str; 0]);

    resize_gauge_window(&mut app, 50, 40);
    assert_eq!(take_gauge(&app), ["50x40"]);

    resize_gauge_window(&mut app, 50, 40);
    assert_eq!(take_gauge(&app), [] as [&str; 0]);

    // The position of the child changes, the size of the widget doesn't.
    add_gauge_css(&mut app, "Gauge { padding: 5px }");
    assert_eq!(take_gauge(&app), [] as [&str; 0]);
}

#[test]
fn widget_that_does_not_read_geometry_is_not_built_again() {
    let mut app = gauge_app(Gauge::new(Reads::Nothing));
    assert_eq!(take_gauge(&app), ["nothing"]);
    assert_eq!(app.ui().widgets_with_stale_geometry(), []);

    let builds = log_builds(app.ui_mut());
    resize_gauge_window(&mut app, 50, 40);
    add_gauge_css(&mut app, "Gauge { padding: 5px }");
    assert_eq!(take_gauge(&app), [] as [&str; 0]);
    assert_eq!(builds.take(), []);
}

#[test]
fn only_widget_that_reads_geometry_is_built_again() {
    let mut app = gauge_app(Gauge::new(Reads::Size));
    let [gauge] = ids(&app, [".#0.g"]);
    let builds = log_builds(app.ui_mut());
    resize_gauge_window(&mut app, 50, 40);
    assert_eq!(builds.take(), [gauge]);
}

#[test]
fn widget_is_built_again_when_what_it_has_read_changes() {
    for (reads, initial, with_padding, resized) in [
        (
            Reads::ContentRect,
            "0,0 30x10",
            Some("5,5 30x10"),
            Some("5,5 50x30"),
        ),
        // The child only moves when the padding is added.
        (Reads::ChildSize, "30x10", None, None),
        (Reads::ChildRect, "0,0 30x10", Some("5,5 30x10"), None),
        (Reads::MissingChild, "none", None, None),
    ] {
        let mut app = gauge_app(Gauge::new(reads));
        // It's built again when it gets a geometry.
        assert_eq!(take_gauge(&app), ["none", initial], "{reads:?}");

        add_gauge_css(&mut app, "Gauge { padding: 5px }");
        let expected: Vec<&str> = with_padding.into_iter().collect();
        assert_eq!(take_gauge(&app), expected, "{reads:?}");

        resize_gauge_window(&mut app, 60, 40);
        let expected: Vec<&str> = resized.into_iter().collect();
        assert_eq!(take_gauge(&app), expected, "{reads:?}");
    }
}

#[test]
fn widget_is_built_again_when_window_scale_changes_its_size() {
    let mut app = gauge_app(Gauge::new(Reads::Size));
    take_gauge(&app);
    let [window] = ids(&app, [".#0"]);
    app.scale_factor_changed(window, 2.0).unwrap();
    assert_eq!(take_gauge(&app), ["60x20"]);
}

#[traced_test]
#[test]
fn failed_build_is_not_repeated_until_geometry_changes() {
    let mut app = gauge_app(Gauge::new(Reads::Size).with_fail(true));
    assert_eq!(take_gauge(&app), ["none", "30x10"]);
    assert!(logs_contain("gauge is broken"));
    // The widget keeps what it has built before.
    assert!(app.ui().find(&path(".#0.g.c")).is_some());

    app.process_events().unwrap();
    assert_eq!(take_gauge(&app), [] as [&str; 0]);

    let _ = app.resized(ids(&app, [".#0"])[0], Some(Size::new(50.ppx(), 40.ppx())));
    assert_eq!(take_gauge(&app), ["50x40"]);
}

#[traced_test]
#[test]
fn widget_whose_geometry_never_settles_is_not_built_forever() {
    let app = gauge_app(Gauge::new(Reads::Size).with_grow(true));
    let seen = take_gauge(&app);
    assert_eq!(seen.len(), MAX_LAYOUT_PASSES, "{seen:?}");
    assert_eq!(seen[..3], ["none", "10x10", "20x10"]);
    assert!(logs_contain("read a different geometry in `build`"));
}

#[test]
fn builder_sets_auto_repeat_timing() {
    let app = test_app(Closable::new(false, None)).unwrap();
    assert_eq!(app.system().auto_repeat_delay(), DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(
        app.system().auto_repeat_interval(),
        DEFAULT_AUTO_REPEAT_INTERVAL
    );

    let app = test_app_builder(Closable::new(false, None))
        .with_auto_repeat_delay(Duration::from_secs(2))
        .with_auto_repeat_interval(Duration::from_secs(1))
        .build()
        .unwrap();
    assert_eq!(app.system().auto_repeat_delay(), Duration::from_secs(2));
    assert_eq!(app.system().auto_repeat_interval(), Duration::from_secs(1));
}

#[test]
fn window_size_hints_follow_content() {
    let root = Proxy::new(
        Window::new("window")
            .with_child(Block::new().with_key("content").arc())
            .unwrap()
            .arc(),
    );
    let mut app = test_app_builder(root)
        .with_theme(Theme::empty())
        .with_css("Block { width: 60px; height: 20px }")
        .unwrap()
        .with_css("Block:min { width: 10px; height: 5px }")
        .unwrap()
        .build()
        .unwrap();
    let [window] = ids(&app, [".#0"]);
    assert_eq!(
        app.window_size_hints(window),
        Some(WindowSizeHints {
            min: Size::new(10.ppx(), 5.ppx()),
            preferred: Size::new(60.ppx(), 20.ppx()),
        })
    );
    // There are no OS windows without an event loop, so nothing is done.
    app.sync_native_sizes();
    assert_eq!(
        app.ui().geometry(window).unwrap().unwrap().size,
        Size::new(60.ppx(), 20.ppx())
    );
    // A widget that doesn't exist has no hints.
    let (ui, system) = app.ui_and_system_mut();
    ui.clear(system);
    assert_eq!(app.window_size_hints(window), None);
}

/// Builds a `Clicker` and a text that shows `loaded`. A click starts a thread
/// that reports a value to the widget.
#[derive(Debug, Clone, Default, Widget)]
struct Loader {
    loaded: Option<u32>,
    thread: Arc<Mutex<Option<thread::JoinHandle<()>>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Loader {
    fn start(&mut self, mut event: Event<'_, u32>) -> anyhow::Result<()> {
        let clicks = *event.data();
        let loaded = EventEmitter::new().with_handler(event.system(), Self::loaded);
        let thread = thread::spawn(move || loaded.emit(clicks * 10));
        *self.thread.lock().unwrap() = Some(thread);
        Ok(())
    }

    fn loaded(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.loaded = Some(event.into_data());
        Ok(())
    }
}

impl Build for Loader {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        BuildOutput::new()
            .with_child(
                Clicker::new(10)
                    .on_clicked(ctx, Self::start)
                    .with_key("clicker")
                    .arc(),
            )?
            .with_child(
                Text::new()
                    .with_text(format!("loaded={:?}", self.loaded))
                    .with_key("text")
                    .arc(),
            )
    }
}

#[test]
fn handler_registered_in_handler_receives_event_from_another_thread() {
    let mut app = test_app(Loader::new()).unwrap();
    assert_eq!(text(&app, ".text"), "loaded=None");
    click(&mut app, ".clicker.#0");

    let loader = app.ui().widget_at::<Loader>(&KeyPath::root()).unwrap();
    let thread = loader.thread.lock().unwrap().take().unwrap();
    thread.join().unwrap();
    // The event is handled when the click is processed, if the thread is fast enough,
    // or it is still in the queue of the application.
    app.process_events().unwrap();
    assert_eq!(text(&app, ".text"), "loaded=Some(10)");
}
