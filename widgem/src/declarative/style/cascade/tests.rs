use {
    super::*,
    crate::{
        declarative::style::{
            test_utils::{Chain, inline, items, sheets},
            values::Length,
        },
        types::LpxSuffix,
    },
};

/// Values of a property for a widget.
#[derive(Debug, PartialEq)]
struct Values {
    normal: Option<Value>,
    min: Option<Value>,
    selection: Option<Value>,
}

/// Returns the values of `property` for the last widget of `chain`
/// (see `test_utils::items`).
fn values(sources: &[&str], chain: &str, inline_css: &str, property: Property) -> Values {
    let sheets = sheets(sources);
    let items = items(chain);
    let inline = inline(inline_css);
    let cascade = Cascade::new(&sheets, &Chain { items: &items }, &inline);
    Values {
        normal: cascade.value(property).cloned(),
        min: cascade.min_value(property).cloned(),
        selection: cascade.selection_value(property).cloned(),
    }
}

/// Returns the normal value of `width` in pixels.
fn width(sources: &[&str], chain: &str, inline_css: &str) -> Option<f32> {
    match values(sources, chain, inline_css, Property::Width).normal {
        Some(Value::Length(Length::Px(value))) => Some(value.to_f32()),
        Some(other) => panic!("unexpected value: {other:?}"),
        None => None,
    }
}

fn px(value: f32) -> Option<Value> {
    Some(Value::Length(Length::Px(value.lpx())))
}

#[test]
fn property_that_is_not_set_has_no_value() {
    let none = Values {
        normal: None,
        min: None,
        selection: None,
    };
    assert_eq!(values(&[], "Text", "", Property::Width), none);
    assert_eq!(
        values(&["Text { height: 1px }"], "Text", "", Property::Width),
        none
    );
    assert_eq!(
        values(&["Image { width: 1px }"], "Text", "", Property::Width),
        none
    );
}

#[test]
fn matching_rule_sets_value() {
    assert_eq!(width(&["Text { width: 1px }"], "Text", ""), Some(1.0));
    assert_eq!(
        width(&["Image { width: 2px } Text { width: 1px }"], "Text", ""),
        Some(1.0)
    );
}

#[test]
fn later_rule_wins() {
    assert_eq!(
        width(&["Text { width: 1px } Text { width: 2px }"], "Text", ""),
        Some(2.0)
    );
    assert_eq!(
        width(&["Text { width: 1px } * { height: 3px }"], "Text", ""),
        Some(1.0)
    );
}

#[test]
fn later_sheet_wins() {
    assert_eq!(
        width(&["Text { width: 1px }", "Text { width: 2px }"], "Text", ""),
        Some(2.0)
    );
    assert_eq!(
        width(&["Text { width: 2px }", "Text { width: 1px }"], "Text", ""),
        Some(1.0)
    );
}

#[test]
fn later_declaration_in_rule_wins() {
    assert_eq!(
        width(&["Text { width: 1px; width: 2px }"], "Text", ""),
        Some(2.0)
    );
}

#[test]
fn higher_specificity_wins() {
    assert_eq!(
        width(&[".a { width: 1px } Text { width: 2px }"], "Text.a", ""),
        Some(1.0)
    );
    assert_eq!(
        width(
            &["Window Text { width: 1px } Text { width: 2px }"],
            "Window Text",
            ""
        ),
        Some(1.0)
    );
    // Specificity is more important than the order of stylesheets.
    assert_eq!(
        width(
            &["Text.a { width: 1px }", ".a { width: 2px }"],
            "Text.a",
            ""
        ),
        Some(1.0)
    );
}

#[test]
fn specificity_of_matching_selector_in_list_is_used() {
    // `Text.a` doesn't match, so the first rule only has the specificity of `Text`.
    assert_eq!(
        width(
            &["Text.a, Text { width: 1px } Text { width: 2px }"],
            "Text",
            ""
        ),
        Some(2.0)
    );
    assert_eq!(
        width(
            &["Text.a, Text { width: 1px } Text { width: 2px }"],
            "Text.a",
            ""
        ),
        Some(1.0)
    );
}

#[test]
fn important_wins_over_specificity_and_order() {
    assert_eq!(
        width(
            &["Text { width: 1px !important } Text.a { width: 2px }"],
            "Text.a",
            ""
        ),
        Some(1.0)
    );
    assert_eq!(
        width(&["Text { width: 1px !important; width: 2px }"], "Text", ""),
        Some(1.0)
    );
    assert_eq!(
        width(
            &["Text { width: 1px !important }", "Text { width: 2px }"],
            "Text",
            ""
        ),
        Some(1.0)
    );
}

#[test]
fn important_declarations_are_compared_as_usual() {
    assert_eq!(
        width(
            &["Text.a { width: 1px !important } Text { width: 2px !important }"],
            "Text.a",
            ""
        ),
        Some(1.0)
    );
    assert_eq!(
        width(
            &["Text { width: 1px !important } Text { width: 2px !important }"],
            "Text",
            ""
        ),
        Some(2.0)
    );
}

#[test]
fn inline_style_wins_over_stylesheets() {
    assert_eq!(
        width(
            &["Window Text.a.b { width: 1px }"],
            "Window Text.a.b",
            "width: 2px"
        ),
        Some(2.0)
    );
    assert_eq!(width(&[], "Text", "width: 2px"), Some(2.0));
    assert_eq!(width(&[], "Text", "width: 2px; width: 3px"), Some(3.0));
}

#[test]
fn important_and_inline_style() {
    assert_eq!(
        width(&["Text { width: 1px !important }"], "Text", "width: 2px"),
        Some(1.0)
    );
    assert_eq!(
        width(
            &["Text.a { width: 1px !important }"],
            "Text.a",
            "width: 2px !important"
        ),
        Some(2.0)
    );
    assert_eq!(
        width(&[], "Text", "width: 2px !important; width: 3px"),
        Some(2.0)
    );
}

#[test]
fn properties_are_independent() {
    let sources = ["Layout { padding: 1px } * { padding-left: 2px; height: 5px }"];
    let value = |property| values(&sources, "Layout.a", "padding-top: 3px", property).normal;
    assert_eq!(value(Property::PaddingTop), px(3.0));
    assert_eq!(value(Property::PaddingRight), px(1.0));
    assert_eq!(value(Property::PaddingBottom), px(1.0));
    assert_eq!(value(Property::PaddingLeft), px(1.0));
    assert_eq!(value(Property::Height), px(5.0));
    assert_eq!(value(Property::Width), None);
}

#[test]
fn unset_removes_value() {
    assert_eq!(
        width(
            &["Text { width: 1px } Text.a { width: unset }"],
            "Text.a",
            ""
        ),
        None
    );
    assert_eq!(
        width(&["Text { width: 1px } Text.a { width: unset }"], "Text", ""),
        Some(1.0)
    );
    assert_eq!(
        width(&["Text { width: 1px }"], "Text", "width: unset"),
        None
    );
    // `unset` participates in the cascade like any other value.
    assert_eq!(
        width(
            &["Text.a { width: 1px } Text { width: unset }"],
            "Text.a",
            ""
        ),
        Some(1.0)
    );
    assert_eq!(width(&["Text { width: 1px }"], "Text", "width: auto"), None);
}

#[test]
fn selectors_use_ancestors_and_pseudoclasses() {
    let sources = ["Button > Layout { width: 1px } Button:active > Layout { width: 2px }"];
    assert_eq!(width(&sources, "Window Button Layout", ""), Some(1.0));
    assert_eq!(
        width(&sources, "Window Button:active Layout", ""),
        Some(2.0)
    );
    assert_eq!(width(&sources, "Window Layout", ""), None);
    assert_eq!(width(&sources, "Button:active Layout Layout", ""), None);
}

#[test]
fn min_rules_only_affect_min_values() {
    assert_eq!(
        values(
            &["Layout { width: 5px } Layout:min { width: 1px }"],
            "Layout",
            "",
            Property::Width
        ),
        Values {
            normal: px(5.0),
            min: px(1.0),
            selection: None
        }
    );
    assert_eq!(
        values(
            &["Layout:min { width: 1px }"],
            "Layout",
            "",
            Property::Width
        ),
        Values {
            normal: None,
            min: px(1.0),
            selection: None
        }
    );
}

#[test]
fn min_values_fall_back_to_normal_values() {
    assert_eq!(
        values(
            &["Layout { width: 5px } Layout:min { height: 1px }"],
            "Layout",
            "",
            Property::Width
        ),
        Values {
            normal: px(5.0),
            min: px(5.0),
            selection: None
        }
    );
    assert_eq!(
        values(&[], "Layout", "width: 5px", Property::Width),
        Values {
            normal: px(5.0),
            min: px(5.0),
            selection: None
        }
    );
}

#[test]
fn min_is_a_pseudoclass_in_the_cascade() {
    let min = |sources: &[&str], chain, inline_css| {
        values(sources, chain, inline_css, Property::Width).min
    };
    // `:min` adds specificity, so the order doesn't matter here.
    assert_eq!(
        min(
            &["Layout:min { width: 1px } Layout { width: 5px }"],
            "Layout",
            ""
        ),
        px(1.0)
    );
    // A more specific rule without `:min` wins.
    assert_eq!(
        min(
            &["Layout:min { width: 1px } Layout.a.b { width: 5px }"],
            "Layout.a.b",
            ""
        ),
        px(5.0)
    );
    assert_eq!(
        min(&["Layout:min { width: 1px }"], "Layout", "width: 5px"),
        px(5.0)
    );
    assert_eq!(
        min(
            &["Layout:min { width: 1px !important }"],
            "Layout",
            "width: 5px"
        ),
        px(1.0)
    );
    assert_eq!(
        min(
            &["Layout { width: 5px } Layout:min { width: unset }"],
            "Layout",
            ""
        ),
        None
    );
    assert_eq!(
        min(&["Button > Layout:min { width: 1px }"], "Button Layout", ""),
        px(1.0)
    );
    assert_eq!(
        min(&["Button > Layout:min { width: 1px }"], "Window Layout", ""),
        None
    );
}

#[test]
fn selection_rules_only_affect_selection_values() {
    let color = |sources: &[&str], chain| values(sources, chain, "", Property::Color);
    let sources = ["Text { color: #ff0000 } Text::selection { color: #00ff00 }"];
    let red = Some(Value::Color(tiny_skia::Color::from_rgba8(255, 0, 0, 255)));
    let green = Some(Value::Color(tiny_skia::Color::from_rgba8(0, 255, 0, 255)));
    let blue = Some(Value::Color(tiny_skia::Color::from_rgba8(0, 0, 255, 255)));
    assert_eq!(
        color(&sources, "Text"),
        Values {
            normal: red.clone(),
            min: red.clone(),
            selection: green.clone()
        }
    );
    assert_eq!(
        color(&sources, "Image"),
        Values {
            normal: None,
            min: None,
            selection: None
        }
    );
    // The inline style doesn't apply to the selection.
    assert_eq!(
        values(
            &["Text::selection { color: #00ff00 }"],
            "Text",
            "color: #0000ff",
            Property::Color
        ),
        Values {
            normal: blue.clone(),
            min: blue.clone(),
            selection: green.clone()
        }
    );
    // Selection rules are compared with each other as usual.
    assert_eq!(
        color(
            &["Text.a::selection { color: #00ff00 } Text::selection { color: #0000ff }"],
            "Text.a"
        )
        .selection,
        green
    );
    // `::selection` without an element only applies to the root.
    assert_eq!(
        color(&["::selection { color: #00ff00 }"], "Window").selection,
        green
    );
    assert_eq!(
        color(&["::selection { color: #00ff00 }"], "Window Text").selection,
        None
    );
}
