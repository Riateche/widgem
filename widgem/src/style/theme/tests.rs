use {
    super::*,
    crate::{pixmap::Pixmap, style::sheet::StyleSheets, types::PpxSuffix},
    tracing_test::traced_test,
};

#[test]
fn empty_theme_has_no_style_sheets() {
    assert!(Theme::empty().style_sheets().is_empty());
}

#[test]
fn default_theme_is_built_in() {
    assert_eq!(Theme::default(), Theme::built_in());
    assert_eq!(Theme::built_in().style_sheets().len(), 1);
    assert_ne!(Theme::default(), Theme::empty());
}

#[test]
fn built_in_theme_is_parsed_once() {
    let first = Theme::built_in();
    let second = Theme::built_in();
    assert!(Arc::ptr_eq(
        &first.style_sheets()[0],
        &second.style_sheets()[0]
    ));
}

#[test]
fn style_sheets_are_kept_in_order() {
    let first = Arc::new(StyleSheet::parse("Text { width: 1px }").unwrap());
    let second = Arc::new(StyleSheet::parse("Text { width: 2px }").unwrap());
    let theme = Theme::empty()
        .with_style_sheet(Arc::clone(&first))
        .with_style_sheet(Arc::clone(&second));
    assert_eq!(theme.style_sheets().len(), 2);
    assert!(Arc::ptr_eq(&theme.style_sheets()[0], &first));
    assert!(Arc::ptr_eq(&theme.style_sheets()[1], &second));
}

#[test]
fn built_in_theme_has_valid_icons() {
    let theme = Theme::built_in();
    let origin = theme.style_sheets()[0].origin().unwrap();
    let ResourceOrigin::Bundle(files) = &**origin else {
        panic!("expected a bundle, got {origin:?}");
    };
    assert_eq!(files.len(), 34);
    for (name, data) in files {
        let pixmap = Pixmap::from_svg(data, 1.0).unwrap();
        let is_indicator = name.starts_with("checkbox") || name.starts_with("radio_button");
        let max_size = if is_indicator { 14 } else { 8 };
        assert!(pixmap.size_x() <= max_size.ppx(), "{name}");
        assert!(pixmap.size_y() <= max_size.ppx(), "{name}");
    }
}

/// Everything in the theme file must be supported.
#[traced_test]
#[test]
fn built_in_theme_has_no_unsupported_content() {
    let css = include_str!("../../../themes/default/theme.css");
    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(StyleSheet::parse(css).unwrap()));
    assert!(sheets.rules().len() > 10);
    assert!(!logs_contain("ignored"));
}
