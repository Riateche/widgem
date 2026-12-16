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
fn changed_classes() {
    let with_classes = |classes: &[&'static str]| {
        let mut properties = StyleProperties::default();
        for class in classes {
            properties.add_class(*class);
        }
        properties
    };
    let changed = |first: &[&'static str], second: &[&'static str]| -> Vec<String> {
        let first = with_classes(first);
        let second = with_classes(second);
        first.changed_classes(&second).map(str::to_string).collect()
    };
    assert_eq!(changed(&[], &[]), [] as [&str; 0]);
    assert_eq!(changed(&["a", "b"], &["b", "a"]), [] as [&str; 0]);
    assert_eq!(changed(&["a", "b"], &["b"]), ["a"]);
    assert_eq!(changed(&["b"], &["a", "b"]), ["a"]);
    assert_eq!(changed(&["a", "b"], &["b", "c", "d"]), ["a", "c", "d"]);
}

#[test]
fn same_inline() {
    let mut first = StyleProperties::default();
    let mut second = StyleProperties::default();
    assert!(first.has_same_inline(&second));
    first.add_style("width: 1px");
    assert!(!first.has_same_inline(&second));
    second.add_style("width: 1px");
    second.add_class("a");
    assert!(first.has_same_inline(&second));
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
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert!(!properties.has_class("old"));
    assert!(properties.has_class("new"));
    assert_eq!(properties.inline(), "height: 2px");

    assert_eq!(properties.update(&new), UpdateFlags::empty());
    assert!(properties.has_class("new"));

    assert_eq!(
        properties.update(&StyleProperties::default()),
        UpdateFlags::style_modified
    );
    assert!(!properties.has_class("new"));
    assert_eq!(properties.inline(), "");
    assert_eq!(
        properties.update(&StyleProperties::default()),
        UpdateFlags::empty()
    );
}

#[test]
fn update_reports_change_of_each_part() {
    let mut properties = StyleProperties::default();
    let mut new = StyleProperties::default();
    new.add_class("a");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    new.add_style("width: 1px");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.update(&new), UpdateFlags::empty());
    new.add_class("b");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.update(&new), UpdateFlags::empty());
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
