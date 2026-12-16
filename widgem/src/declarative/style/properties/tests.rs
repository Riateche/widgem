use super::*;

#[test]
fn default_is_empty() {
    let properties = StyleProperties::default();
    assert!(!properties.has_class("a"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn classes() {
    let mut properties = StyleProperties::default();
    properties.add_class("primary");
    properties.add_class(String::from("large"));
    properties.add_class("primary");
    assert!(properties.has_class("primary"));
    assert!(properties.has_class("large"));
    assert!(!properties.has_class("small"));
    assert!(!properties.has_class("Primary"));
    assert_eq!(properties.classes.len(), 2);
}

#[test]
fn inline_styles_are_joined() {
    let mut properties = StyleProperties::default();
    properties.add_style("width: 1px");
    assert_eq!(properties.inline(), "width: 1px");
    properties.add_style("height: 2px; width: 3px;");
    assert_eq!(properties.inline(), "width: 1px;height: 2px; width: 3px;");
}

#[test]
fn update_replaces_classes_and_inline_style() {
    let mut properties = StyleProperties::default();
    properties.add_class("old");
    properties.add_style("width: 1px");

    let mut new = StyleProperties::default();
    new.add_class("new");
    new.add_style("height: 2px");
    properties.update(&new);
    assert!(!properties.has_class("old"));
    assert!(properties.has_class("new"));
    assert_eq!(properties.inline(), "height: 2px");

    properties.update(&StyleProperties::default());
    assert!(!properties.has_class("new"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn debug_does_not_show_content() {
    let mut properties = StyleProperties::default();
    properties.add_class("secret");
    properties.add_style("width: 1px");
    assert_eq!(format!("{properties:?}"), "StyleProperties");
    assert_eq!(format!("{properties:#?}"), "StyleProperties");
    assert_eq!(
        format!("{:?}", StyleProperties::default()),
        "StyleProperties"
    );
}
