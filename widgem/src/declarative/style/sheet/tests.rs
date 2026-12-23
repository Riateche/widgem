use {
    super::*,
    crate::{
        declarative::style::{
            declaration::{Property, Value},
            resource::StyleUrl,
            selector::{Element, PseudoClasses},
            test_utils::{Chain, items},
            values::Length,
        },
        types::LpxSuffix,
    },
    tracing_test::traced_test,
};

fn sheets(sources: &[&str]) -> StyleSheets {
    let mut sheets = StyleSheets::new();
    for css in sources {
        sheets.add(Arc::new(StyleSheet::parse(css).unwrap()));
    }
    sheets
}

/// An element without a parent.
struct Root(&'static str);

impl Element for Root {
    fn tag(&self) -> &str {
        self.0
    }

    fn classes(&self) -> impl Iterator<Item = &str> {
        [].into_iter()
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        PseudoClasses::empty()
    }

    fn parent(&self) -> Option<Self> {
        None
    }
}

/// Returns declarations of all rules that match a root element with the given tag,
/// in order of appearance.
fn declarations(sheets: &StyleSheets, tag: &'static str) -> Vec<(Property, Value)> {
    sheets
        .rules()
        .iter()
        .filter(|rule| rule.selector.matches(&Root(tag)))
        .flat_map(|rule| rule.declarations.iter())
        .map(|declaration| (declaration.property, declaration.value.clone()))
        .collect()
}

fn px(value: f32) -> Value {
    Value::Length(Length::Px(value.lpx()))
}

#[test]
#[traced_test]
fn inline_style() {
    let sheets = sheets(&[":root { --size: 5px }", ":root { --other: 7px }"]);
    let parse = |css| -> Vec<(Property, Value)> {
        sheets
            .parse_inline(css)
            .into_iter()
            .map(|declaration| (declaration.property, declaration.value))
            .collect()
    };
    assert_eq!(parse(""), []);
    assert_eq!(
        parse("width: 1px; height: 2px"),
        [(Property::Width, px(1.0)), (Property::Height, px(2.0))]
    );
    assert_eq!(
        parse("width: var(--size); height: var(--other); top: var(--unknown, 3px)"),
        [
            (Property::Width, px(5.0)),
            (Property::Height, px(7.0)),
            (Property::Top, px(3.0))
        ]
    );
    assert_eq!(
        parse("gap: var(--size)"),
        [(Property::RowGap, px(5.0)), (Property::ColumnGap, px(5.0))]
    );

    // Unsupported parts are skipped.
    assert_eq!(
        parse("width: var(--unknown); height: 2px; --local: 1px; float: left"),
        [(Property::Height, px(2.0))]
    );
    assert!(logs_contain("ignored CSS property `width`"));
    assert!(logs_contain(
        "ignored CSS variable `--local` in inline style: variables can only be defined in `:root`"
    ));
    assert!(logs_contain("ignored CSS property `float`"));
}

#[test]
fn inline_style_keeps_important() {
    let declarations = StyleSheets::new().parse_inline("width: 1px !important; height: 2px");
    let important: Vec<(Property, bool)> = declarations
        .iter()
        .map(|declaration| (declaration.property, declaration.important))
        .collect();
    assert_eq!(
        important,
        [(Property::Height, false), (Property::Width, true)]
    );
}

#[test]
fn ancestor_dependencies() {
    let empty = StyleSheets::new();
    assert!(!empty.has_ancestor_class("a"));
    assert_eq!(empty.ancestor_pseudoclasses(), PseudoClasses::empty());

    let mut sheets = sheets(&[
        ".a > Text { width: 1px } \
        Text.b:hover {} \
        Layout.c .d {}",
        "Button:active > Layout {}",
    ]);
    assert!(sheets.has_ancestor_class("a"));
    assert!(sheets.has_ancestor_class("c"));
    assert!(!sheets.has_ancestor_class("b"));
    assert!(!sheets.has_ancestor_class("d"));
    assert_eq!(sheets.ancestor_pseudoclasses(), PseudoClasses::ACTIVE);

    sheets.add(Arc::new(
        StyleSheet::parse(".e:enabled Text, .f {}").unwrap(),
    ));
    assert!(sheets.has_ancestor_class("a"));
    assert!(sheets.has_ancestor_class("e"));
    assert!(!sheets.has_ancestor_class("f"));
    assert_eq!(
        sheets.ancestor_pseudoclasses(),
        PseudoClasses::ACTIVE | PseudoClasses::DISABLED
    );
}

#[test]
fn empty() {
    assert_eq!(StyleSheets::new().rules(), []);
    assert_eq!(sheets(&[""]).rules(), []);
    assert_eq!(sheets(&["/* comment */"]).rules(), []);
}

#[test]
fn rules_keep_order() {
    let sheets =
        sheets(&["Button { width: 1px } Text { width: 2px } Button { height: 3px; width: 4px }"]);
    assert_eq!(sheets.rules().len(), 3);
    assert_eq!(
        declarations(&sheets, "Button"),
        [
            (Property::Width, px(1.0)),
            (Property::Height, px(3.0)),
            (Property::Width, px(4.0)),
        ]
    );
    assert_eq!(declarations(&sheets, "Text"), [(Property::Width, px(2.0))]);
    assert_eq!(declarations(&sheets, "Image"), []);
}

#[test]
fn selector_list_shares_declarations() {
    let sheets = sheets(&["Button, Text { padding: 1px }"]);
    let rules = sheets.rules();
    assert_eq!(rules.len(), 2);
    assert!(rules[0].selector.matches(&Root("Button")));
    assert!(rules[1].selector.matches(&Root("Text")));
    assert_eq!(rules[0].declarations.len(), 4);
    assert!(Arc::ptr_eq(&rules[0].declarations, &rules[1].declarations));
}

#[test]
fn important_is_preserved() {
    let sheets = sheets(&["Button { width: 1px !important; height: 2px }"]);
    let flags: Vec<_> = sheets.rules()[0]
        .declarations
        .iter()
        .map(|declaration| (declaration.property, declaration.important))
        .collect();
    assert_eq!(flags, [(Property::Height, false), (Property::Width, true)]);
}

#[test]
fn later_sheets_follow_earlier_sheets() {
    let sheets = sheets(&["Button { width: 1px }", "Button { width: 2px }"]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Width, px(1.0)), (Property::Width, px(2.0))]
    );
}

#[test]
fn rule_without_declarations_is_kept() {
    let sheets = sheets(&["Button {}"]);
    assert_eq!(sheets.rules().len(), 1);
    assert!(sheets.rules()[0].declarations.is_empty());
}

#[test]
fn invalid_css_is_an_error() {
    let err = StyleSheet::parse("Button { width: 1px").err();
    // Unclosed blocks are valid CSS.
    assert!(err.is_none());
    let err = StyleSheet::parse("Button } width: 1px {").unwrap_err();
    assert!(err.to_string().contains("invalid CSS"), "{err}");
    assert!(StyleSheet::parse("{ width: 1px }").is_err());
    assert!(StyleSheet::parse("Button > { width: 1px }").is_err());
}

#[test]
fn variables() {
    let sheets = sheets(&[":root { --size: 5px; --gap: 2px; width: var(--size) } \
         Button { height: var(--size); gap: var(--gap) var(--size) }"]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [
            (Property::Width, px(5.0)),
            (Property::Height, px(5.0)),
            (Property::RowGap, px(2.0)),
            (Property::ColumnGap, px(5.0)),
        ]
    );
}

#[test]
fn variable_can_be_defined_after_use() {
    let sheets = sheets(&["Button { width: var(--size) } :root { --size: 5px }"]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Width, px(5.0))]
    );
}

#[test]
fn last_definition_of_variable_is_used() {
    let sheets = sheets(&[
        ":root { --size: 1px } Button { width: var(--size) } :root { --size: 2px; --size: 3px }",
    ]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Width, px(3.0))]
    );
}

#[test]
fn variables_are_shared_between_sheets() {
    let mut sheets = sheets(&[
        ":root { --size: 1px; --other: 7px } Button { width: var(--size); height: var(--other) }",
    ]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Width, px(1.0)), (Property::Height, px(7.0))]
    );

    // A new sheet redefines a variable that is used by the first sheet
    // and uses a variable defined in the first sheet.
    sheets.add(Arc::new(
        StyleSheet::parse(":root { --size: 2px } Button { left: var(--other) }").unwrap(),
    ));
    assert_eq!(
        declarations(&sheets, "Button"),
        [
            (Property::Width, px(2.0)),
            (Property::Height, px(7.0)),
            (Property::Left, px(7.0)),
        ]
    );
}

#[test]
fn variable_in_selector_list_with_root() {
    let sheets = sheets(&[":root, Button { --size: 5px } Text { width: var(--size) }"]);
    assert_eq!(declarations(&sheets, "Text"), [(Property::Width, px(5.0))]);
}

#[test]
#[traced_test]
fn variable_outside_root_is_ignored() {
    let sheets = sheets(&[
        "Button { --size: 5px; height: 1px } Window:root { --size: 6px } \
         Text { width: var(--size, 9px) }",
    ]);
    assert_eq!(declarations(&sheets, "Text"), [(Property::Width, px(9.0))]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Height, px(1.0))]
    );
    assert!(logs_contain(
        "ignored CSS variable `--size` in `Button`: variables can only be defined in `:root`"
    ));
}

#[test]
#[traced_test]
fn undefined_variable_is_ignored() {
    let mut sheets = sheets(&["Button { width: var(--size); height: 1px }"]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Height, px(1.0))]
    );
    assert!(logs_contain(
        "ignored CSS property `width`: undefined variable"
    ));

    // The property starts working when the variable is defined.
    sheets.add(Arc::new(
        StyleSheet::parse(":root { --size: 2px }").unwrap(),
    ));
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Width, px(2.0)), (Property::Height, px(1.0))]
    );
}

#[test]
#[traced_test]
fn unsupported_rules_are_ignored() {
    let sheets = sheets(&["@media (min-width: 100px) { Button { width: 1px } } \
         Button { height: 2px; Text { width: 3px } } \
         Button + Text { width: 4px } \
         Text { float: left; width: 5px }"]);
    assert_eq!(
        declarations(&sheets, "Button"),
        [(Property::Height, px(2.0))]
    );
    assert_eq!(declarations(&sheets, "Text"), [(Property::Width, px(5.0))]);
    assert_eq!(sheets.rules().len(), 2);
    assert!(logs_contain("ignored unsupported CSS rule"));
    assert!(logs_contain("ignored nested CSS rules in `Button`"));
    assert!(logs_contain("ignored CSS selector `Button + Text`"));
    assert!(logs_contain("ignored CSS property `float`"));
}

/// Returns the values of `content` of all rules.
fn urls(sheets: &StyleSheets) -> Vec<StyleUrl> {
    let mut urls = Vec::new();
    for rule in sheets.rules() {
        for declaration in rule.declarations.iter() {
            if let Value::Url(url) = &declaration.value {
                urls.push(url.clone());
            }
        }
    }
    urls
}

#[test]
fn parsed_sheet_has_no_origin() {
    let sheet = StyleSheet::parse("Image { content: url('a.svg') }").unwrap();
    assert!(sheet.origin().is_none());
    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(sheet));
    assert_eq!(urls(&sheets), [StyleUrl::new("a.svg")]);
}

#[test]
fn urls_get_the_origin_of_their_sheet() {
    let bundle = || ResourceOrigin::bundle([("a.svg", &b"<svg/>"[..])]);
    let with_origin = StyleSheet::parse(
        ":root { --icon: url('a.svg') }
         Image { content: url('a.svg') }
         Image.b { content: var(--icon) }",
    )
    .unwrap()
    .with_origin(bundle());
    assert_eq!(**with_origin.origin().unwrap(), bundle());
    let without_origin = StyleSheet::parse("Image.c { content: url('a.svg') }").unwrap();

    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(with_origin));
    sheets.add(Arc::new(without_origin));
    let urls = urls(&sheets);
    assert_eq!(urls.len(), 3);
    assert_eq!(&*urls[0].load().unwrap(), b"<svg/>");
    assert_eq!(&*urls[1].load().unwrap(), b"<svg/>");
    assert!(urls[2].load().is_err());
}

#[test]
fn inline_url_has_no_origin() {
    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(
        StyleSheet::parse("")
            .unwrap()
            .with_origin(ResourceOrigin::bundle([])),
    ));
    let declarations = sheets.parse_inline("content: url('a.svg')");
    assert_eq!(declarations[0].value, Value::Url(StyleUrl::new("a.svg")));
}

#[test]
fn sheet_from_file_loads_resources_from_its_directory() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes/default");
    let sheet = StyleSheet::from_file(dir.join("theme.css")).unwrap();
    assert_eq!(
        **sheet.origin().unwrap(),
        ResourceOrigin::Directory(dir.clone())
    );
    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(sheet));
    let urls = urls(&sheets);
    assert!(!urls.is_empty());
    for url in urls {
        assert!(url.load().unwrap().starts_with(b"<"), "{url:?}");
    }

    let err = StyleSheet::from_file(dir.join("missing.css")).unwrap_err();
    assert!(err.to_string().contains("missing.css"), "{err}");
}

/// Returns the widths set by the rules that match the last item of `chain`, in order.
fn matching_widths(sheets: &StyleSheets, chain: &str) -> Vec<f32> {
    let items = items(chain);
    let rules = sheets.matching_rules(&Chain { items: &items });
    let mut widths = Vec::new();
    for rule in rules {
        for declaration in rule.declarations.iter() {
            if let Value::Length(Length::Px(width)) = declaration.value {
                widths.push(width.to_f32());
            }
        }
    }
    widths
}

#[test]
fn matching_rules_are_in_order_of_appearance() {
    let sheets = sheets(&[
        "* { width: 1px }
         Text { width: 2px }
         .a { width: 3px }
         Image { width: 4px }
         Text.a { width: 5px }
         .b.a { width: 6px }
         :root { width: 7px }
         Layout > Text { width: 8px }",
        ".a { width: 9px }
         Text { width: 10px }",
    ]);
    assert_eq!(sheets.rules().len(), 10);
    assert_eq!(matching_widths(&sheets, "Text"), [1.0, 2.0, 7.0, 10.0]);
    assert_eq!(
        matching_widths(&sheets, "Layout Text.a"),
        [1.0, 2.0, 3.0, 5.0, 8.0, 9.0, 10.0]
    );
    assert_eq!(
        matching_widths(&sheets, "Layout Image.a.b"),
        [1.0, 3.0, 4.0, 6.0, 9.0]
    );
    assert_eq!(matching_widths(&sheets, "Layout Button.b"), [1.0]);
    assert_eq!(matching_widths(&sheets, "Layout"), [1.0, 7.0]);
}

#[test]
fn rule_matches_once_if_class_is_repeated() {
    let sheets = sheets(&[".a { width: 1px }"]);
    assert_eq!(matching_widths(&sheets, "Text.a.a"), [1.0]);
}

#[test]
fn matching_rules_follow_added_sheets() {
    let mut sheets = sheets(&["Text { width: 1px }"]);
    assert_eq!(matching_widths(&sheets, "Text"), [1.0]);
    sheets.add(Arc::new(StyleSheet::parse(".a { width: 2px }").unwrap()));
    assert_eq!(matching_widths(&sheets, "Text.a"), [1.0, 2.0]);
    assert!(matching_widths(&sheets, "Image").is_empty());
}
