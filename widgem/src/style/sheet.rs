//! Stylesheets.

use {
    super::{
        declaration::{
            Declaration, ParsedProperty, Value, VariableValue, Variables, parse_declaration_block,
            parse_inline,
        },
        resource::ResourceOrigin,
        selector::{Element, IndexKey, PseudoClasses, Selector},
    },
    anyhow::{Context, Result, anyhow},
    lightningcss::{
        printer::PrinterOptions,
        rules::CssRule,
        stylesheet::{ParserOptions, StyleSheet as CssStyleSheet},
        traits::ToCss,
    },
    std::{
        collections::{HashMap, HashSet},
        path::Path,
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// A parsed stylesheet.
///
/// Values of properties that reference variables are not known at this point
/// because variables can be defined in another stylesheet. The final rules
/// are known when the stylesheet is added to an application.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleSheet {
    rules: Vec<SheetRule>,
    /// Variables defined in `:root` rules, in order of appearance.
    variables: Vec<(String, VariableValue)>,
    /// The place where the files referenced by the stylesheet are located.
    origin: Option<Arc<ResourceOrigin>>,
}

#[derive(Debug, Clone, PartialEq)]
struct SheetRule {
    selectors: Vec<Selector>,
    /// Properties of the rule, without variable definitions.
    properties: Vec<ParsedProperty>,
}

impl StyleSheet {
    /// Reads and parses a stylesheet file. Files referenced by the stylesheet
    /// are loaded from the directory of the file. See `parse`.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let css = fs_err::read_to_string(path)?;
        let dir = path.parent().unwrap_or(Path::new("")).to_owned();
        let sheet = Self::parse(&css).with_context(|| format!("in {}", path.display()))?;
        Ok(sheet.with_origin(ResourceOrigin::Directory(dir)))
    }

    /// Sets the place where the files referenced by the stylesheet (`content: url(..)`)
    /// are located. Without an origin, they cannot be loaded.
    pub fn with_origin(mut self, origin: ResourceOrigin) -> Self {
        self.origin = Some(Arc::new(origin));
        self
    }

    /// The place where the files referenced by the stylesheet are located.
    pub fn origin(&self) -> Option<&Arc<ResourceOrigin>> {
        self.origin.as_ref()
    }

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
        Ok(Self {
            rules,
            variables,
            origin: None,
        })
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
pub(crate) struct Rule {
    pub selector: Selector,
    /// Declarations of the rule in the order of appearance. A later declaration
    /// of the same property takes priority, unless an earlier one is important.
    pub declarations: Arc<[Declaration]>,
}

/// Positions of rules in `StyleSheets::rules`, grouped by a condition that the rule
/// requires from the element. Allows to skip most rules that cannot match an element.
#[derive(Debug, Clone, Default)]
struct RuleIndex {
    by_tag: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    /// Rules that have neither a tag nor a class condition on the element.
    other: Vec<usize>,
}

impl RuleIndex {
    fn add(&mut self, selector: &Selector, position: usize) {
        let positions = match selector.index_key() {
            IndexKey::Tag(tag) => self.by_tag.entry(tag.to_string()).or_default(),
            IndexKey::Class(class) => self.by_class.entry(class.to_string()).or_default(),
            IndexKey::Any => &mut self.other,
        };
        positions.push(position);
    }

    /// Returns positions of the rules that can match the element, in increasing order.
    fn candidates(&self, element: &impl Element) -> Vec<usize> {
        let mut positions = self.other.clone();
        if let Some(by_tag) = self.by_tag.get(element.tag()) {
            positions.extend(by_tag);
        }
        for class in element.classes() {
            if let Some(by_class) = self.by_class.get(class) {
                positions.extend(by_class);
            }
        }
        positions.sort_unstable();
        // The element can have the same class more than once.
        positions.dedup();
        positions
    }
}

/// All stylesheets that are in effect, in order of increasing priority.
#[derive(Debug, Clone, Default)]
pub(crate) struct StyleSheets {
    sheets: Vec<Arc<StyleSheet>>,
    rules: Vec<Rule>,
    index: RuleIndex,
    /// Variables defined by all stylesheets.
    variables: Variables,
    /// Classes that some selector requires from an ancestor of the element.
    ancestor_classes: HashSet<String>,
    /// Pseudo-classes of an ancestor of the element that some selector depends on.
    ancestor_pseudoclasses: PseudoClasses,
}

impl StyleSheets {
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds a stylesheet that takes priority over all previously added stylesheets.
    ///
    /// Variables defined in the new stylesheet apply to all stylesheets.
    pub(crate) fn add(&mut self, sheet: Arc<StyleSheet>) {
        self.sheets.push(sheet);
        self.update_rules();
    }

    /// Rules of all stylesheets in order of appearance. Among rules with the same importance
    /// and specificity, a later rule takes priority.
    ///
    /// The rules don't reference variables: all variables are already substituted.
    #[cfg(test)]
    pub(crate) fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Returns the rules whose selectors match the element, in the same order as in `rules`.
    pub(super) fn matching_rules(&self, element: &impl Element) -> Vec<&Rule> {
        let candidates = self.index.candidates(element);
        let mut matching = Vec::new();
        for position in candidates {
            let rule = &self.rules[position];
            if rule.selector.matches(element) {
                matching.push(rule);
            }
        }
        matching
    }

    /// Returns `true` if some rule applies to an element depending on whether
    /// one of its ancestors has this class (e.g. `.class > Text`).
    pub(crate) fn has_ancestor_class(&self, class: &str) -> bool {
        self.ancestor_classes.contains(class)
    }

    /// Returns the pseudo-classes whose presence on an ancestor of an element is used
    /// by some rule to decide if it applies to the element (e.g. `Button:active > Layout`).
    pub(crate) fn ancestor_pseudoclasses(&self) -> PseudoClasses {
        self.ancestor_pseudoclasses
    }

    /// Parses an inline style of a widget (`name: value; name: value`),
    /// substituting variables defined by the stylesheets.
    ///
    /// Everything that is invalid or not supported is skipped with a warning.
    pub(crate) fn parse_inline(&self, css: &str) -> Vec<Declaration> {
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
        self.index = RuleIndex::default();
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
                if let Some(origin) = &sheet.origin {
                    for declaration in &mut declarations {
                        if let Value::Url(url) = &mut declaration.value {
                            *url = url.clone().with_origin(Arc::clone(origin));
                        }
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
                    self.index.add(selector, self.rules.len());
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
