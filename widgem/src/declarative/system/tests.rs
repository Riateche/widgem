use super::*;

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
