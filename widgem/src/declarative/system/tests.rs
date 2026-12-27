use {super::*, crate::types::PpxSuffix};

#[test]
fn new_system_has_no_style_sheets() {
    let mut system = System::new();
    assert!(system.style_sheets().rules().is_empty());
    assert!(!system.take_style_sheets_changed());
}

#[test]
fn add_css_appends_a_sheet() {
    let mut system = System::new();
    system.add_css("Text { width: 1px }").unwrap();
    system
        .add_css(
            "Text { height: 2px }
             Image { width: 3px }",
        )
        .unwrap();
    assert_eq!(system.style_sheets().rules().len(), 3);
}

#[test]
fn invalid_css_adds_nothing() {
    let mut system = System::new();
    assert!(system.add_css("Text > { width: 1px }").is_err());
    assert!(system.style_sheets().rules().is_empty());
    assert!(!system.take_style_sheets_changed());
}

#[test]
fn change_is_reported_once() {
    let mut system = System::new();
    system.add_css("Text { width: 1px }").unwrap();
    assert!(system.take_style_sheets_changed());
    assert!(!system.take_style_sheets_changed());

    system.add_style_sheet(Arc::new(StyleSheet::parse("").unwrap()));
    assert!(system.take_style_sheets_changed());
}

#[test]
fn new_system_has_no_fonts() {
    let mut system = System::new();
    assert_eq!(system.font_system_mut().db().len(), 0);
    assert_eq!(system.font_system_mut().locale(), DEFAULT_LOCALE);
}

#[test]
fn set_font_system_replaces_fonts() {
    let mut db = fontdb::Database::new();
    db.load_font_file(crate::declarative::test_widgets::test_font_path())
        .unwrap();
    let mut system =
        System::new_with_font_system(FontSystem::new_with_locale_and_db("en-US".into(), db));
    assert_eq!(system.font_system_mut().db().len(), 1);
    let (font_system, _swash_cache) = system.font_system_and_swash_cache_mut();
    assert_eq!(font_system.db().len(), 1);
}

#[test]
fn first_exit_status_is_kept() {
    let mut system = System::new();
    assert_eq!(system.exit_status(), None);
    system.exit(3);
    assert_eq!(system.exit_status(), Some(3));
    system.exit(5);
    assert_eq!(system.exit_status(), Some(3));
}

#[test]
fn window_scale_without_event_loop() {
    let mut system = System::new();
    assert!(!system.has_event_loop());
    assert_eq!(system.fixed_scale(), None);
    assert_eq!(system.guess_window_scale(), 1.0);

    system.set_fixed_scale(Some(1.5));
    assert_eq!(system.fixed_scale(), Some(1.5));
    assert_eq!(system.guess_window_scale(), 1.5);
}

#[test]
fn window_is_not_created_without_event_loop() {
    let system = System::new();
    let window = system.create_window(WindowAttributes::default()).unwrap();
    assert!(window.is_none());
}

#[test]
fn clipboard_is_empty_at_first() {
    let mut system = System::new();
    let error = system.clipboard_text().unwrap_err();
    assert_eq!(error.to_string(), "the clipboard is empty");
}

#[test]
fn clipboard_keeps_last_text() {
    let mut system = System::new();
    system.set_clipboard_text("first").unwrap();
    assert_eq!(system.clipboard_text().unwrap(), "first");
    // Reading does not take the text away.
    assert_eq!(system.clipboard_text().unwrap(), "first");
    system.set_clipboard_text("second\nline").unwrap();
    assert_eq!(system.clipboard_text().unwrap(), "second\nline");
    system.set_clipboard_text("").unwrap();
    assert_eq!(system.clipboard_text().unwrap(), "");
}

#[test]
fn clipboard_of_tests_is_not_shared() {
    // Tests don't use the clipboard of the OS: each system has its own text.
    let mut first = System::new();
    let mut second = System::new();
    first.set_clipboard_text("text").unwrap();
    assert!(second.clipboard_text().is_err());
    assert_eq!(first.clipboard_text().unwrap(), "text");
    assert!(
        format!("{first:?}")
            .contains(r#"clipboard: Memory { text: Some("text"), primary_selection: None }"#)
    );
    assert!(
        format!("{second:?}").contains("clipboard: Memory { text: None, primary_selection: None }")
    );
}

#[test]
fn primary_selection_is_empty_at_first() {
    let mut system = System::new();
    // The replacement of the clipboard that tests use has it on all platforms.
    assert!(system.supports_primary_selection());
    let error = system.primary_selection_text().unwrap_err();
    assert_eq!(error.to_string(), "the primary selection is empty");
}

#[test]
fn primary_selection_keeps_last_text() {
    let mut system = System::new();
    system.set_primary_selection_text("first").unwrap();
    assert_eq!(system.primary_selection_text().unwrap(), "first");
    assert_eq!(system.primary_selection_text().unwrap(), "first");
    system.set_primary_selection_text("second\nline").unwrap();
    assert_eq!(system.primary_selection_text().unwrap(), "second\nline");
    assert!(
        format!("{system:?}").contains(
            r#"clipboard: Memory { text: None, primary_selection: Some("second\nline") }"#
        )
    );
}

#[test]
fn primary_selection_and_clipboard_are_independent() {
    let mut system = System::new();
    system.set_primary_selection_text("selected").unwrap();
    assert!(system.clipboard_text().is_err());
    system.set_clipboard_text("copied").unwrap();
    assert_eq!(system.primary_selection_text().unwrap(), "selected");
    assert_eq!(system.clipboard_text().unwrap(), "copied");
}

#[test]
fn clipboard_is_available_to_event_handlers() {
    use crate::declarative::event::Event;

    let mut system = System::new();
    let mut event = Event::new((), &mut system, WidgetId::for_tests(0));
    event.system().set_clipboard_text("copied").unwrap();
    assert_eq!(event.system().clipboard_text().unwrap(), "copied");
}

#[test]
fn scroll_requests_are_taken_in_order() {
    let mut system = System::new();
    assert!(!system.has_scroll_requests());
    assert_eq!(system.take_scroll_requests(), []);

    let rect = Rect::from_xywh(1.ppx(), 2.ppx(), 3.ppx(), 4.ppx());
    let (first, second) = (WidgetId::for_tests(1), WidgetId::for_tests(2));
    SystemContext::new(&mut system, first).scroll_to_rect(rect);
    system.request_scroll(ScrollRequest {
        widget: second,
        rect: None,
        only_closest: false,
    });
    assert!(system.has_scroll_requests());
    assert_eq!(
        system.take_scroll_requests(),
        [
            ScrollRequest {
                widget: first,
                rect: Some(rect),
                only_closest: false,
            },
            ScrollRequest {
                widget: second,
                rect: None,
                only_closest: false,
            },
        ]
    );
    assert!(!system.has_scroll_requests());
}

#[test]
fn auto_repeat_timing_has_defaults() {
    let mut system = System::new();
    assert_eq!(system.auto_repeat_delay(), DEFAULT_AUTO_REPEAT_DELAY);
    assert_eq!(system.auto_repeat_interval(), DEFAULT_AUTO_REPEAT_INTERVAL);

    system.set_auto_repeat_delay(Duration::from_secs(2));
    system.set_auto_repeat_interval(Duration::from_secs(1));
    assert_eq!(system.auto_repeat_delay(), Duration::from_secs(2));
    assert_eq!(system.auto_repeat_interval(), Duration::from_secs(1));
}

#[test]
fn no_monitors_without_event_loop() {
    let system = System::new();
    assert!(system.available_monitors().is_empty());
}
