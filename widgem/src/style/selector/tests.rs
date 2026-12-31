use {
    super::*,
    crate::style::sheet::{StyleSheet, StyleSheets},
    std::sync::Arc,
    tracing_test::traced_test,
};

/// Parses a selector list. Unsupported selectors are omitted.
fn selectors(css: &str) -> Vec<Selector> {
    let mut sheets = StyleSheets::new();
    sheets.add(Arc::new(StyleSheet::parse(&format!("{css} {{}}")).unwrap()));
    sheets
        .rules()
        .iter()
        .map(|rule| rule.selector.clone())
        .collect()
}

/// Parses a single supported selector.
fn selector(css: &str) -> Selector {
    let selectors = selectors(css);
    assert_eq!(selectors.len(), 1, "{css}: {selectors:?}");
    selectors.into_iter().next().unwrap()
}

#[derive(Debug, Clone, Copy)]
struct Item {
    tag: &'static str,
    classes: &'static [&'static str],
    pseudo_classes: PseudoClasses,
}

/// An element in a chain of elements. The first item is the root.
#[derive(Debug, Clone, Copy)]
struct Chain<'a> {
    items: &'a [Item],
}

impl Element for Chain<'_> {
    fn tag(&self) -> &str {
        self.items.last().unwrap().tag
    }

    fn classes(&self) -> impl Iterator<Item = &str> {
        self.items.last().unwrap().classes.iter().copied()
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        self.items.last().unwrap().pseudo_classes
    }

    fn parent(&self) -> Option<Self> {
        let items = &self.items[..self.items.len() - 1];
        if items.is_empty() {
            None
        } else {
            Some(Self { items })
        }
    }
}

fn tag(tag: &'static str) -> Item {
    Item {
        tag,
        classes: &[],
        pseudo_classes: PseudoClasses::empty(),
    }
}

fn with_classes(tag: &'static str, classes: &'static [&'static str]) -> Item {
    Item {
        tag,
        classes,
        pseudo_classes: PseudoClasses::empty(),
    }
}

fn with_states(tag: &'static str, pseudo_classes: PseudoClasses) -> Item {
    Item {
        tag,
        classes: &[],
        pseudo_classes,
    }
}

/// Checks if the selector matches the last element of the chain.
fn matches(css: &str, items: &[Item]) -> bool {
    selector(css).matches(&Chain { items })
}

#[test]
fn tag_name() {
    assert!(matches("Button", &[tag("Button")]));
    assert!(!matches("Button", &[tag("Text")]));
    assert!(!matches("Button", &[tag("Button"), tag("Text")]));
}

#[test]
fn tag_name_is_case_sensitive() {
    assert!(!matches("button", &[tag("Button")]));
    assert!(!matches("BUTTON", &[tag("Button")]));
    assert!(matches("TextInput", &[tag("TextInput")]));
    assert!(!matches("Textinput", &[tag("TextInput")]));
}

#[test]
fn universal() {
    assert!(matches("*", &[tag("Button")]));
    assert!(matches("*", &[tag("Window"), tag("Text")]));
    assert!(matches("Window > *", &[tag("Window"), tag("Text")]));
}

#[test]
fn class() {
    let primary = with_classes("Button", &["primary"]);
    let primary_large = with_classes("Button", &["large", "primary"]);
    assert!(matches(".primary", &[primary]));
    assert!(matches(".primary", &[primary_large]));
    assert!(!matches(".primary", &[tag("Button")]));
    assert!(matches("Button.primary", &[primary]));
    assert!(!matches("Text.primary", &[primary]));
    assert!(matches(".primary.large", &[primary_large]));
    assert!(!matches(".primary.large", &[primary]));
}

#[test]
fn root() {
    assert!(matches(":root", &[tag("Window")]));
    assert!(!matches(":root", &[tag("Window"), tag("Text")]));
    assert!(matches("Window:root", &[tag("Window")]));
    assert!(!matches("Text:root", &[tag("Window")]));
    assert!(matches(":root > Text", &[tag("Window"), tag("Text")]));
    assert!(!matches(
        ":root > Text",
        &[tag("Window"), tag("Layout"), tag("Text")]
    ));
}

#[test]
fn states() {
    let hovered = with_states("Button", PseudoClasses::HOVER);
    let hovered_active = with_states("Button", PseudoClasses::HOVER | PseudoClasses::ACTIVE);
    assert!(matches("Button:hover", &[hovered]));
    assert!(matches("Button:hover", &[hovered_active]));
    assert!(!matches("Button:hover", &[tag("Button")]));
    assert!(matches(":hover:active", &[hovered_active]));
    assert!(!matches(":hover:active", &[hovered]));
    assert!(matches(
        ":focus",
        &[with_states("TextInput", PseudoClasses::FOCUS)]
    ));
    assert!(!matches(":focus", &[hovered]));
    assert!(matches(
        ":disabled",
        &[with_states("Button", PseudoClasses::DISABLED)]
    ));
    assert!(!matches(":disabled", &[hovered]));
    assert!(matches("Button", &[hovered]));
}

#[test]
fn current() {
    let current = with_states("MenuAction", PseudoClasses::CURRENT);
    let hovered = with_states("MenuAction", PseudoClasses::HOVER);
    assert!(matches("MenuAction:current", &[current]));
    assert!(matches(":current", &[current]));
    assert!(!matches("MenuAction:current", &[hovered]));
    assert!(!matches("MenuAction:current", &[tag("MenuAction")]));
    assert!(matches(
        "MenuAction:current > Text",
        &[current, tag("Text")]
    ));
    assert!(!matches(
        "MenuAction:current > Text",
        &[hovered, tag("Text")]
    ));
}

#[test]
fn selected() {
    let selected = with_states("Item", PseudoClasses::SELECTED);
    let checked = with_states("Item", PseudoClasses::CHECKED);
    let both = with_states("Item", PseudoClasses::SELECTED | PseudoClasses::CURRENT);
    assert!(matches("Item:selected", &[selected]));
    assert!(matches(":selected", &[selected]));
    assert!(!matches("Item:selected", &[checked]));
    assert!(!matches("Item:selected", &[tag("Item")]));
    assert!(matches("Item:selected:current", &[both]));
    assert!(!matches("Item:selected:current", &[selected]));
    assert!(matches("Item:selected > Text", &[selected, tag("Text")]));
    assert!(!matches("Item:selected > Text", &[checked, tag("Text")]));
}

#[test]
fn checked() {
    let checked = with_states("Checkbox", PseudoClasses::CHECKED);
    let active = with_states("Checkbox", PseudoClasses::ACTIVE);
    let both = with_states("Checkbox", PseudoClasses::CHECKED | PseudoClasses::ACTIVE);
    assert!(matches("Checkbox:checked", &[checked]));
    assert!(matches(":checked", &[checked]));
    assert!(!matches("Checkbox:checked", &[active]));
    assert!(!matches("Checkbox:checked", &[tag("Checkbox")]));
    assert!(matches("Checkbox:checked:active", &[both]));
    assert!(!matches("Checkbox:checked:active", &[checked]));
    assert!(matches(
        "Checkbox:checked > Image",
        &[checked, tag("Image")]
    ));
    assert!(!matches(
        "Checkbox:checked > Image",
        &[active, tag("Image")]
    ));
}

#[test]
fn enabled_is_the_opposite_of_disabled() {
    let disabled = with_states("Button", PseudoClasses::DISABLED | PseudoClasses::HOVER);
    let hovered = with_states("Button", PseudoClasses::HOVER);
    assert!(matches(":enabled", &[tag("Button")]));
    assert!(matches("Button:enabled:hover", &[hovered]));
    assert!(!matches(":enabled", &[disabled]));
    assert!(!matches("Button:enabled:hover", &[disabled]));
    assert!(matches(":disabled:hover", &[disabled]));
    // Nothing is both enabled and disabled.
    assert!(!matches(":enabled:disabled", &[disabled]));
    assert!(!matches(":enabled:disabled", &[hovered]));
    // The condition applies to the element it is written on.
    assert!(matches(
        "Layout:enabled > Button",
        &[tag("Layout"), disabled]
    ));
    assert!(!matches("Button:enabled > Text", &[disabled, tag("Text")]));
}

#[test]
fn descendant() {
    assert!(matches("Window Text", &[tag("Window"), tag("Text")]));
    assert!(matches(
        "Window Text",
        &[tag("Window"), tag("Layout"), tag("Button"), tag("Text")]
    ));
    assert!(!matches("Window Text", &[tag("Text")]));
    assert!(!matches("Window Text", &[tag("Layout"), tag("Text")]));
    assert!(!matches("Window Text", &[tag("Text"), tag("Window")]));
    // An element is not its own descendant.
    assert!(!matches("Text Text", &[tag("Window"), tag("Text")]));
    assert!(matches("Text Text", &[tag("Text"), tag("Text")]));
}

#[test]
fn child() {
    assert!(matches("Button > Text", &[tag("Button"), tag("Text")]));
    assert!(matches(
        "Button > Text",
        &[tag("Window"), tag("Button"), tag("Text")]
    ));
    assert!(!matches(
        "Button > Text",
        &[tag("Button"), tag("Layout"), tag("Text")]
    ));
    assert!(!matches("Button > Text", &[tag("Text")]));
}

#[test]
fn ancestor_classes_and_states() {
    let active = with_states("Button", PseudoClasses::ACTIVE);
    assert!(matches("Button:active > Layout", &[active, tag("Layout")]));
    assert!(!matches(
        "Button:active > Layout",
        &[tag("Button"), tag("Layout")]
    ));
    assert!(matches(
        ".dark Text",
        &[
            with_classes("Window", &["dark"]),
            tag("Layout"),
            tag("Text")
        ]
    ));
    assert!(!matches(
        ".dark Text",
        &[tag("Window"), tag("Layout"), tag("Text")]
    ));
}

#[test]
fn mixed_combinators() {
    let chain = [tag("Window"), tag("Layout"), tag("Button"), tag("Text")];
    assert!(matches("Window Button > Text", &chain));
    assert!(matches("Window > Layout Text", &chain));
    assert!(matches("Window > Layout > Button > Text", &chain));
    assert!(matches("Window Layout Button Text", &chain));
    assert!(!matches("Window > Button > Text", &chain));
    assert!(!matches("Layout > Window Text", &chain));
    assert!(!matches("Window Layout > Text", &chain));
}

#[test]
fn descendant_combinator_tries_all_ancestors() {
    // The nearest `Layout` ancestor of `Text` is not a child of `Form`,
    // but the next one is.
    let chain = [
        tag("Form"),
        tag("Layout"),
        tag("Button"),
        tag("Layout"),
        tag("Text"),
    ];
    assert!(matches("Form > Layout Text", &chain));
    assert!(matches("Form > Layout Layout > Text", &chain));
    assert!(!matches("Form > Layout > Text", &chain));

    let nearest_is_wrong = [
        with_classes("Layout", &["a"]),
        tag("Button"),
        tag("Layout"),
        tag("Text"),
    ];
    assert!(matches("Layout.a Text", &nearest_is_wrong));
    assert!(matches(".a > Button Layout > Text", &nearest_is_wrong));
}

#[test]
fn selector_list() {
    let list = selectors("Button, Text.big, Window > Layout");
    assert_eq!(list.len(), 3);
    assert!(list[0].matches(&Chain {
        items: &[tag("Button")]
    }));
    assert!(list[1].matches(&Chain {
        items: &[with_classes("Text", &["big"])]
    }));
    assert!(list[2].matches(&Chain {
        items: &[tag("Window"), tag("Layout")]
    }));
    assert!(!list[2].matches(&Chain {
        items: &[tag("Button")]
    }));
}

#[test]
fn min() {
    let plain = selector("TextInput");
    assert!(!plain.is_min());
    let min = selector("TextInput:min");
    assert!(min.is_min());
    assert!(!min.is_selection());
    // `:min` doesn't affect matching.
    assert!(min.matches(&Chain {
        items: &[tag("TextInput")]
    }));
    assert!(!min.matches(&Chain {
        items: &[tag("Button")]
    }));

    let nested = selector("Button.big > Layout:min");
    assert!(nested.is_min());
    assert!(nested.matches(&Chain {
        items: &[with_classes("Button", &["big"]), tag("Layout")]
    }));

    let root_min = selector(":root:min");
    assert!(root_min.is_min());
    assert!(root_min.matches(&Chain {
        items: &[tag("Window")]
    }));
    assert!(!root_min.matches(&Chain {
        items: &[tag("Window"), tag("Layout")]
    }));
}

#[test]
fn selection() {
    assert!(!selector("TextInput").is_selection());

    let input = selector("TextInput::selection");
    assert!(input.is_selection());
    assert!(!input.is_min());
    assert!(input.matches(&Chain {
        items: &[tag("TextInput")]
    }));
    assert!(!input.matches(&Chain {
        items: &[tag("Text")]
    }));

    let nested = selector("Window .dark > TextInput:focus::selection");
    assert!(nested.is_selection());
    let focused = with_states("TextInput", PseudoClasses::FOCUS);
    assert!(nested.matches(&Chain {
        items: &[tag("Window"), with_classes("Layout", &["dark"]), focused]
    }));
    assert!(!nested.matches(&Chain {
        items: &[tag("Window"), tag("Layout"), focused]
    }));

    let universal = selector("*::selection");
    assert!(universal.is_selection());
    assert!(universal.matches(&Chain {
        items: &[tag("Window"), tag("Text")]
    }));
}

#[test]
fn selection_without_element_applies_to_root() {
    let default = selector("::selection");
    assert!(default.is_selection());
    assert!(default.matches(&Chain {
        items: &[tag("Window")]
    }));
    assert!(!default.matches(&Chain {
        items: &[tag("Window"), tag("Text")]
    }));
    assert_eq!(default, {
        let mut root = selector(":root::selection");
        root.specificity = default.specificity;
        root
    });
}

#[test]
fn ancestor_dependencies() {
    let classes = |css| -> Vec<String> {
        selector(css)
            .ancestor_classes()
            .map(str::to_string)
            .collect()
    };
    let pseudoclasses = |css| selector(css).ancestor_pseudoclasses();

    assert_eq!(classes("Button.a:active"), [] as [&str; 0]);
    assert_eq!(
        pseudoclasses("Button.a:active:disabled"),
        PseudoClasses::empty()
    );
    assert_eq!(
        pseudoclasses("Window Button:enabled"),
        PseudoClasses::empty()
    );

    assert_eq!(classes(".a.b > Layout .c Text.d"), ["c", "a", "b"]);
    assert_eq!(
        pseudoclasses("Button:active > Layout Text:hover"),
        PseudoClasses::ACTIVE
    );
    assert_eq!(
        pseudoclasses(":focus Button:enabled > Text"),
        PseudoClasses::FOCUS | PseudoClasses::DISABLED
    );
    assert_eq!(
        pseudoclasses(".a:hover Text::selection"),
        PseudoClasses::HOVER
    );
    assert_eq!(classes(".a:hover Text:min"), ["a"]);
}

#[test]
fn specificity() {
    let specificity = |css| selector(css).specificity();
    assert!(specificity("*") < specificity("Button"));
    assert!(specificity("Button") < specificity("Window Button"));
    assert!(specificity("Window Button") < specificity(".primary"));
    assert!(specificity(".primary") < specificity("Button.primary"));
    assert!(specificity("Button.primary") < specificity(".primary.large"));
    assert_eq!(specificity(".primary"), specificity(":hover"));
    assert_eq!(specificity(".primary"), specificity(":root"));
    assert_eq!(specificity("Button:min"), specificity("Button.primary"));
    assert_eq!(specificity("Window > Button"), specificity("Window Button"));
}

#[test]
fn is_root() {
    assert!(selector(":root").is_root());
    for css in [
        "*",
        "Window",
        "Window:root",
        ":root.dark",
        ":root:hover",
        ":root:min",
        ":root::selection",
        "::selection",
        ":root > Text",
        ":root Text",
    ] {
        assert!(!selector(css).is_root(), "{css}");
    }
}

#[test]
#[traced_test]
fn unsupported_selectors_are_ignored() {
    assert_eq!(selectors("Button + Text"), []);
    assert!(logs_contain(
        "ignored CSS selector `Button + Text`: unsupported combinator"
    ));
    assert_eq!(selectors("Button:first-child"), []);
    assert!(logs_contain("ignored CSS selector `Button:first-child`"));

    for css in [
        "Button ~ Text",
        "#id",
        "Button[disabled]",
        "Button:not(.a)",
        "Button:is(.a, .b)",
        "Button:indeterminate",
        "Button:focus-within",
        "Button:unknown",
        "Button::before",
        "Button:min > Text",
        "Button:min Text",
    ] {
        assert_eq!(selectors(css), [], "{css}");
    }
}

#[test]
#[traced_test]
fn unsupported_selector_does_not_affect_others_in_list() {
    let list = selectors("Button + Text, Text, #id");
    assert_eq!(list, [selector("Text")]);
}

#[test]
fn index_key_is_taken_from_the_subject() {
    assert_eq!(selector("Text").index_key(), IndexKey::Tag("Text"));
    assert_eq!(selector("Text.a:active").index_key(), IndexKey::Tag("Text"));
    assert_eq!(selector(".a.b").index_key(), IndexKey::Class("a"));
    assert_eq!(selector("Layout > .b").index_key(), IndexKey::Class("b"));
    assert_eq!(selector(".a Text:min").index_key(), IndexKey::Tag("Text"));
    assert_eq!(selector("*").index_key(), IndexKey::Any);
    assert_eq!(selector(":root").index_key(), IndexKey::Any);
    assert_eq!(selector("Layout > :disabled").index_key(), IndexKey::Any);
    assert_eq!(selector("::selection").index_key(), IndexKey::Any);
}
