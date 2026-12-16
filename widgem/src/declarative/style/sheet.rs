//! Stylesheets.

use {
    super::{
        declaration::{
            Declaration, ParsedProperty, VariableValue, Variables, parse_declaration_block,
            parse_inline,
        },
        selector::{PseudoClasses, Selector},
    },
    anyhow::{Result, anyhow},
    lightningcss::{
        printer::PrinterOptions,
        rules::CssRule,
        stylesheet::{ParserOptions, StyleSheet as CssStyleSheet},
        traits::ToCss,
    },
    std::{collections::HashSet, sync::Arc},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// A parsed stylesheet.
///
/// Values of properties that reference variables are not known at this point
/// because variables can be defined in another stylesheet. Add the stylesheet
/// to [`StyleSheets`] to get the final rules.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleSheet {
    rules: Vec<SheetRule>,
    /// Variables defined in `:root` rules, in order of appearance.
    variables: Vec<(String, VariableValue)>,
}

#[derive(Debug, Clone, PartialEq)]
struct SheetRule {
    selectors: Vec<Selector>,
    /// Properties of the rule, without variable definitions.
    properties: Vec<ParsedProperty>,
}

impl StyleSheet {
    /// Parses a stylesheet.
    ///
    /// Fails if `css` is not valid CSS. Valid but unsupported selectors, properties
    /// and values are skipped with a warning.
    pub fn parse(css: &str) -> Result<Self> {
        let sheet = CssStyleSheet::parse(css, ParserOptions::default())
            .map_err(|err| anyhow!("invalid CSS: {err}"))?;
        let mut rules = Vec::new();
        let mut variables = Vec::new();
        for rule in &sheet.rules.0 {
            let CssRule::Style(rule) = rule else {
                warn!("ignored unsupported CSS rule: {}", describe(rule));
                continue;
            };
            if !rule.rules.0.is_empty() {
                warn!(
                    "ignored nested CSS rules in `{}`",
                    describe(&rule.selectors)
                );
            }
            let mut selectors = Vec::new();
            for selector in &rule.selectors.0 {
                match Selector::new(selector) {
                    Ok(selector) => selectors.push(selector),
                    Err(err) => {
                        warn!("ignored CSS selector `{}`: {err:#}", describe(selector));
                    }
                }
            }
            let can_define_variables = selectors.iter().any(Selector::is_root);
            let mut properties = Vec::new();
            for property in parse_declaration_block(&rule.declarations) {
                if let ParsedProperty::Variable { name, value } = property {
                    if can_define_variables {
                        variables.push((name, value));
                    } else {
                        warn!(
                            "ignored CSS variable `{name}` in `{}`: \
                             variables can only be defined in `:root`",
                            describe(&rule.selectors)
                        );
                    }
                } else {
                    properties.push(property);
                }
            }
            if !selectors.is_empty() {
                rules.push(SheetRule {
                    selectors,
                    properties,
                });
            }
        }
        Ok(Self { rules, variables })
    }
}

/// Returns CSS representation of the value for messages.
fn describe(value: &impl ToCss) -> String {
    value
        .to_css_string(PrinterOptions::default())
        .unwrap_or_else(|_| "?".into())
}

/// A selector with the properties it sets.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub selector: Selector,
    /// Declarations of the rule in the order of appearance. A later declaration
    /// of the same property takes priority, unless an earlier one is important.
    pub declarations: Arc<[Declaration]>,
}

/// All stylesheets that are in effect, in order of increasing priority.
#[derive(Debug, Clone, Default)]
pub struct StyleSheets {
    sheets: Vec<Arc<StyleSheet>>,
    rules: Vec<Rule>,
    /// Variables defined by all stylesheets.
    variables: Variables,
    /// Classes that some selector requires from an ancestor of the element.
    ancestor_classes: HashSet<String>,
    /// Pseudo-classes of an ancestor of the element that some selector depends on.
    ancestor_pseudoclasses: PseudoClasses,
}

impl StyleSheets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a stylesheet that takes priority over all previously added stylesheets.
    ///
    /// Variables defined in the new stylesheet apply to all stylesheets.
    pub fn add(&mut self, sheet: Arc<StyleSheet>) {
        self.sheets.push(sheet);
        self.update_rules();
    }

    /// Rules of all stylesheets in order of appearance. Among rules with the same importance
    /// and specificity, a later rule takes priority.
    ///
    /// The rules don't reference variables: all variables are already substituted.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Returns `true` if some rule applies to an element depending on whether
    /// one of its ancestors has this class (e.g. `.class > Text`).
    pub fn has_ancestor_class(&self, class: &str) -> bool {
        self.ancestor_classes.contains(class)
    }

    /// Returns the pseudo-classes whose presence on an ancestor of an element is used
    /// by some rule to decide if it applies to the element (e.g. `Button:active > Layout`).
    pub fn ancestor_pseudoclasses(&self) -> PseudoClasses {
        self.ancestor_pseudoclasses
    }

    /// Parses an inline style of a widget (`name: value; name: value`),
    /// substituting variables defined by the stylesheets.
    ///
    /// Everything that is invalid or not supported is skipped with a warning.
    pub fn parse_inline(&self, css: &str) -> Vec<Declaration> {
        let properties = match parse_inline(css) {
            Ok(properties) => properties,
            Err(err) => {
                warn!("ignored inline style `{css}`: {err:#}");
                return Vec::new();
            }
        };
        // Created only if it's needed.
        let mut variables_lookup = None;
        let mut declarations = Vec::new();
        for property in properties {
            match property {
                ParsedProperty::Declarations(items) => declarations.extend(items),
                ParsedProperty::Deferred(deferred) => {
                    let lookup = variables_lookup.get_or_insert_with(|| self.variables.lookup());
                    match deferred.resolve(lookup) {
                        Ok(items) => declarations.extend(items),
                        Err(err) => {
                            warn!("ignored CSS property `{}`: {err:#}", deferred.name());
                        }
                    }
                }
                ParsedProperty::Variable { name, .. } => {
                    warn!(
                        "ignored CSS variable `{name}` in inline style: \
                         variables can only be defined in `:root`"
                    );
                }
            }
        }
        declarations
    }

    fn update_rules(&mut self) {
        self.variables = Variables::new();
        for sheet in &self.sheets {
            for (name, value) in &sheet.variables {
                self.variables.set(name, value.clone());
            }
        }
        let variables = self.variables.lookup();

        self.rules.clear();
        self.ancestor_classes.clear();
        self.ancestor_pseudoclasses = PseudoClasses::empty();
        for sheet in &self.sheets {
            for rule in &sheet.rules {
                let mut declarations = Vec::new();
                for property in &rule.properties {
                    match property {
                        ParsedProperty::Declarations(items) => {
                            declarations.extend(items.iter().cloned());
                        }
                        ParsedProperty::Deferred(deferred) => match deferred.resolve(&variables) {
                            Ok(items) => declarations.extend(items),
                            Err(err) => {
                                warn!("ignored CSS property `{}`: {err:#}", deferred.name());
                            }
                        },
                        ParsedProperty::Variable { .. } => {}
                    }
                }
                let declarations: Arc<[Declaration]> = declarations.into();
                for selector in &rule.selectors {
                    for class in selector.ancestor_classes() {
                        if !self.ancestor_classes.contains(class) {
                            self.ancestor_classes.insert(class.to_string());
                        }
                    }
                    self.ancestor_pseudoclasses |= selector.ancestor_pseudoclasses();
                    self.rules.push(Rule {
                        selector: selector.clone(),
                        declarations: Arc::clone(&declarations),
                    });
                }
            }
        }
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<StyleSheets>();
};
