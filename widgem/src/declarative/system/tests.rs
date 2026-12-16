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
