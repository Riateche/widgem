//! Helpers for tests of the style system.

use {
    super::{
        declaration::{Declaration, ParsedProperty, parse_inline},
        selector::{Element, PseudoClasses},
        sheet::{StyleSheet, StyleSheets},
    },
    std::sync::Arc,
};

/// Creates stylesheets from CSS sources, in order of increasing priority.
pub(super) fn sheets(sources: &[&str]) -> StyleSheets {
    let mut sheets = StyleSheets::new();
    for css in sources {
        sheets.add(Arc::new(StyleSheet::parse(css).unwrap()));
    }
    sheets
}

/// Parses an inline style that doesn't reference variables.
pub(super) fn inline(css: &str) -> Vec<Declaration> {
    parse_inline(css)
        .unwrap()
        .into_iter()
        .flat_map(|property| match property {
            ParsedProperty::Declarations(declarations) => declarations,
            other => panic!("unexpected property: {other:?}"),
        })
        .collect()
}

/// Description of a widget for selector matching.
#[derive(Debug, Clone)]
pub(super) struct Item {
    tag: String,
    classes: Vec<String>,
    pseudoclasses: PseudoClasses,
}

/// Creates items from a description like `Window Button.primary:active Layout`:
/// widgets from the root to the widget of interest, each one written as a compound selector
/// that lists the tag, the classes and the pseudo-classes of the widget.
pub(super) fn items(description: &str) -> Vec<Item> {
    description
        .split_whitespace()
        .map(|item| {
            let mut parts = item.split(':');
            let mut names = parts.next().unwrap().split('.');
            let tag = names.next().unwrap().to_string();
            let classes = names.map(str::to_string).collect();
            let mut pseudoclasses = PseudoClasses::empty();
            for name in parts {
                pseudoclasses |= match name {
                    "hover" => PseudoClasses::HOVER,
                    "focus" => PseudoClasses::FOCUS,
                    "active" => PseudoClasses::ACTIVE,
                    "disabled" => PseudoClasses::DISABLED,
                    "current" => PseudoClasses::CURRENT,
                    "checked" => PseudoClasses::CHECKED,
                    "selected" => PseudoClasses::SELECTED,
                    _ => panic!("unknown pseudo-class: {name}"),
                };
            }
            Item {
                tag,
                classes,
                pseudoclasses,
            }
        })
        .collect()
}

/// The last of `items` as an element. The first item is the root.
#[derive(Debug, Clone, Copy)]
pub(super) struct Chain<'a> {
    pub items: &'a [Item],
}

impl Chain<'_> {
    fn item(&self) -> &Item {
        self.items.last().expect("chain must not be empty")
    }
}

impl Element for Chain<'_> {
    fn tag(&self) -> &str {
        &self.item().tag
    }

    fn classes(&self) -> impl Iterator<Item = &str> {
        self.item().classes.iter().map(|class| &**class)
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        self.item().pseudoclasses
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
