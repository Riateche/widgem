//! Choosing the value of each property of an element among all declarations that apply to it.

use {
    super::{
        declaration::{Declaration, Property, Value},
        selector::Element,
        sheet::Rule,
    },
    std::collections::HashMap,
};

#[cfg(test)]
mod tests;

/// Priority of a declaration. A declaration with a greater priority wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Priority {
    important: bool,
    /// Inline style takes priority over stylesheets.
    is_inline: bool,
    specificity: u32,
    /// Position among all declarations: a later declaration takes priority.
    order: usize,
}

/// Winning declarations of one kind.
#[derive(Debug, Default)]
struct Slots<'a>(HashMap<Property, (Priority, &'a Value)>);

impl<'a> Slots<'a> {
    fn add(&mut self, priority: Priority, declaration: &'a Declaration) {
        let new = (priority, &declaration.value);
        match self.0.get_mut(&declaration.property) {
            Some(current) => {
                if priority >= current.0 {
                    *current = new;
                }
            }
            None => {
                self.0.insert(declaration.property, new);
            }
        }
    }

    fn get(&self, property: Property) -> Option<&'a Value> {
        let (_, value) = self.0.get(&property)?;
        if let Value::Unset = value {
            None
        } else {
            Some(value)
        }
    }
}

/// Values of the properties of an element, as specified by stylesheets and the inline style.
///
/// For each property, the winning declaration is chosen by, in order: `!important`,
/// origin (the inline style takes priority over stylesheets), specificity of the selector,
/// and position (a later declaration takes priority).
///
/// There are three sets of values:
/// - normal values: rules without `:min` and `::selection` and the inline style;
/// - values for calculating the minimal size: the same and rules with `:min`
///   (`:min` works like any other pseudo-class that the element has in this case);
/// - values for the selected text: rules with `::selection`.
///
/// Inheritance and initial values are not handled here: a property that is not set
/// or is `unset` has no value.
#[derive(Debug)]
pub struct Cascade<'a> {
    normal: Slots<'a>,
    min: Slots<'a>,
    selection: Slots<'a>,
}

impl<'a> Cascade<'a> {
    /// Collects the declarations that apply to `element`.
    ///
    /// `rules` are rules of all stylesheets in order of increasing priority
    /// (see `StyleSheets::rules`). `inline` are declarations of the inline style of the element.
    pub fn new(rules: &'a [Rule], element: &impl Element, inline: &'a [Declaration]) -> Self {
        let mut cascade = Self {
            normal: Slots::default(),
            min: Slots::default(),
            selection: Slots::default(),
        };
        let mut order = 0;
        for rule in rules {
            if !rule.selector.matches(element) {
                continue;
            }
            for declaration in &*rule.declarations {
                let priority = Priority {
                    important: declaration.important,
                    is_inline: false,
                    specificity: rule.selector.specificity(),
                    order,
                };
                order += 1;
                if rule.selector.is_selection() {
                    cascade.selection.add(priority, declaration);
                } else {
                    cascade.min.add(priority, declaration);
                    if !rule.selector.is_min() {
                        cascade.normal.add(priority, declaration);
                    }
                }
            }
        }
        for declaration in inline {
            let priority = Priority {
                important: declaration.important,
                is_inline: true,
                specificity: 0,
                order,
            };
            order += 1;
            cascade.normal.add(priority, declaration);
            cascade.min.add(priority, declaration);
        }
        cascade
    }

    /// Returns the value of the property, or `None` if it's not set.
    pub fn value(&self, property: Property) -> Option<&'a Value> {
        self.normal.get(property)
    }

    /// Returns the value of the property that is used for calculating
    /// the minimal size of the element, or `None` if it's not set.
    pub fn min_value(&self, property: Property) -> Option<&'a Value> {
        self.min.get(property)
    }

    /// Returns the value of the property for the selected text inside the element,
    /// or `None` if it's not set.
    pub fn selection_value(&self, property: Property) -> Option<&'a Value> {
        self.selection.get(property)
    }
}
