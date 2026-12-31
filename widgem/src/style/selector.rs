//! CSS selectors and matching them against elements.

use {
    anyhow::{Result, bail},
    bitflags::bitflags,
    lightningcss::selector::{
        Combinator as CssCombinator, Component, PseudoClass as CssPseudoClass, PseudoElement,
        Selector as CssSelector,
    },
};

#[cfg(test)]
mod tests;

bitflags! {
    /// Pseudo-classes: dynamic states of an element that can be used in selectors.
    ///
    /// `:active`, `:checked` and `:selected` are reported by the widget
    /// (see `Widget::pseudoclasses`).
    /// `:current` is assigned by the parent of the widget (see `WidgetCommon::set_current`).
    /// The other ones are determined by the system.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct PseudoClasses: u8 {
        /// `:hover`
        const HOVER = 1;
        /// `:focus`
        const FOCUS = 1 << 1;
        /// `:active`
        const ACTIVE = 1 << 2;
        /// `:disabled`
        const DISABLED = 1 << 3;
        /// `:current`
        const CURRENT = 1 << 4;
        /// `:checked`
        const CHECKED = 1 << 5;
        /// `:selected`
        const SELECTED = 1 << 6;
    }
}

/// Something that selectors can be matched against.
pub(crate) trait Element: Sized {
    /// Name that is matched by the tag name selector.
    fn tag(&self) -> &str;
    /// All classes of the element.
    fn classes(&self) -> impl Iterator<Item = &str>;
    fn has_class(&self, class: &str) -> bool {
        self.classes().any(|item| item == class)
    }
    fn pseudoclasses(&self) -> PseudoClasses;
    /// Returns `None` for the root element.
    fn parent(&self) -> Option<Self>;
}

/// Conditions on a single element (e.g. `Button.primary:hover`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Compound {
    tag: Option<String>,
    classes: Vec<String>,
    /// Pseudo-classes that the element must have.
    pseudoclasses: PseudoClasses,
    /// Pseudo-classes that the element must not have (`:enabled` excludes `:disabled`).
    excluded: PseudoClasses,
    /// `:root`
    root: bool,
}

impl Compound {
    fn matches(&self, element: &impl Element) -> bool {
        if let Some(tag) = &self.tag {
            if element.tag() != tag {
                return false;
            }
        }
        if !self.classes.iter().all(|class| element.has_class(class)) {
            return false;
        }
        let pseudoclasses = element.pseudoclasses();
        if !pseudoclasses.contains(self.pseudoclasses) || pseudoclasses.intersects(self.excluded) {
            return false;
        }
        if self.root && element.parent().is_some() {
            return false;
        }
        true
    }
}

/// A condition of a selector on the element itself that is cheap to look up.
/// A selector cannot match an element that does not satisfy it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IndexKey<'a> {
    /// The element must have this tag.
    Tag(&'a str),
    /// The element must have this class.
    Class(&'a str),
    /// There is no such condition.
    Any,
}

/// Relation between an element and its ancestor in a selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    /// `A B`
    Descendant,
    /// `A > B`
    Child,
}

/// A single selector (one item of a selector list).
///
/// Supported syntax: tag name, `*`, `.class`, `:root`, `:hover`, `:focus`, `:active`,
/// `:checked`, `:selected`, `:current`, `:enabled`, `:disabled`, `:min`, `::selection`,
/// descendant combinator and child combinator (`>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selector {
    /// Conditions on the element itself.
    subject: Compound,
    /// Conditions on ancestors of the element, starting from the nearest one.
    /// The combinator connects the ancestor with the next element to the right.
    ancestors: Vec<(Combinator, Compound)>,
    is_min: bool,
    is_selection: bool,
    specificity: u32,
}

impl Selector {
    /// Converts a parsed selector. Fails if the selector uses unsupported syntax.
    pub(super) fn new(selector: &CssSelector<'_>) -> Result<Self> {
        // Compounds from right to left, each with the combinator on its left side.
        let mut parts = Vec::new();
        let mut iter = selector.iter();
        loop {
            let mut part = Part::default();
            for component in &mut iter {
                part.add(component)?;
            }
            let combinator = iter.next_sequence();
            parts.push((part, combinator));
            if combinator.is_none() {
                break;
            }
        }

        // `A::selection` is represented as `A`, a special combinator and `::selection`.
        if parts.len() > 1 && parts[0].1 == Some(CssCombinator::PseudoElement) {
            let (pseudo_element, _) = parts.remove(0);
            if !pseudo_element.is_only_selection() {
                bail!("unsupported use of pseudo-element");
            }
            parts[0].0.is_selection = true;
        }

        let mut parts = parts.into_iter();
        let (mut subject, mut next_combinator) = parts.next().expect("at least one part is added");
        let mut ancestors = Vec::new();
        for (part, combinator) in parts {
            if part.is_min {
                bail!(":min is only supported for the last element of the selector");
            }
            if part.is_selection {
                bail!("::selection is only supported at the end of the selector");
            }
            let relation = match next_combinator {
                Some(CssCombinator::Descendant) => Combinator::Descendant,
                Some(CssCombinator::Child) => Combinator::Child,
                _ => bail!("unsupported combinator"),
            };
            ancestors.push((relation, part.compound));
            next_combinator = combinator;
        }

        // `::selection` without an element sets the default selection style.
        if subject.is_only_selection() && ancestors.is_empty() {
            subject.compound.root = true;
        }

        Ok(Self {
            subject: subject.compound,
            ancestors,
            is_min: subject.is_min,
            is_selection: subject.is_selection,
            specificity: selector.specificity(),
        })
    }

    /// Checks if the selector applies to the element.
    ///
    /// `:min` and `::selection` are not checked here because they don't describe the element:
    /// they choose which of the element's styles the rule contributes to.
    /// See [`is_min`](Self::is_min) and [`is_selection`](Self::is_selection).
    pub(super) fn matches<E: Element>(&self, element: &E) -> bool {
        self.subject.matches(element) && self.ancestors_match(0, element)
    }

    /// Checks conditions on ancestors starting from `self.ancestors[index]`,
    /// assuming that `element` satisfies the previous condition.
    fn ancestors_match<E: Element>(&self, index: usize, element: &E) -> bool {
        let Some((combinator, compound)) = self.ancestors.get(index) else {
            return true;
        };
        let mut next = element.parent();
        while let Some(ancestor) = next {
            if compound.matches(&ancestor) && self.ancestors_match(index + 1, &ancestor) {
                return true;
            }
            match combinator {
                Combinator::Child => return false,
                Combinator::Descendant => next = ancestor.parent(),
            }
        }
        false
    }

    /// Whether the selector has the `:min` pseudo-class, i.e. it only applies
    /// when the minimal size of the element is calculated.
    pub(super) fn is_min(&self) -> bool {
        self.is_min
    }

    /// Whether the selector has the `::selection` pseudo-element, i.e. it applies
    /// to the selected text inside the element.
    pub(super) fn is_selection(&self) -> bool {
        self.is_selection
    }

    /// Selectors with higher specificity take priority.
    pub(super) fn specificity(&self) -> u32 {
        self.specificity
    }

    /// Returns a condition that elements matching the selector always satisfy.
    pub(super) fn index_key(&self) -> IndexKey<'_> {
        if let Some(tag) = &self.subject.tag {
            IndexKey::Tag(tag)
        } else if let Some(class) = self.subject.classes.first() {
            IndexKey::Class(class)
        } else {
            IndexKey::Any
        }
    }

    /// Classes that the selector requires from ancestors of the element.
    pub(super) fn ancestor_classes(&self) -> impl Iterator<Item = &str> {
        self.ancestors
            .iter()
            .flat_map(|(_, compound)| &compound.classes)
            .map(String::as_str)
    }

    /// Pseudo-classes of ancestors of the element that the selector depends on.
    pub(super) fn ancestor_pseudoclasses(&self) -> PseudoClasses {
        self.ancestors
            .iter()
            .fold(PseudoClasses::empty(), |all, (_, compound)| {
                all | compound.pseudoclasses | compound.excluded
            })
    }

    /// Whether the selector is exactly `:root`.
    pub(super) fn is_root(&self) -> bool {
        let root = Compound {
            root: true,
            ..Compound::default()
        };
        self.subject == root && self.ancestors.is_empty() && !self.is_min && !self.is_selection
    }
}

/// A compound selector as written in CSS, including the parts that don't describe the element.
#[derive(Debug, Default)]
struct Part {
    compound: Compound,
    is_universal: bool,
    is_min: bool,
    is_selection: bool,
}

impl Part {
    fn add(&mut self, component: &Component<'_>) -> Result<()> {
        match component {
            Component::ExplicitUniversalType => self.is_universal = true,
            // Not `lower_name`: tag names are case-sensitive.
            Component::LocalName(name) => self.compound.tag = Some(name.name.0.to_string()),
            Component::Class(class) => self.compound.classes.push(class.0.to_string()),
            Component::Root => self.compound.root = true,
            Component::NonTSPseudoClass(class) => match class {
                CssPseudoClass::Hover => self.compound.pseudoclasses |= PseudoClasses::HOVER,
                CssPseudoClass::Focus => self.compound.pseudoclasses |= PseudoClasses::FOCUS,
                CssPseudoClass::Active => self.compound.pseudoclasses |= PseudoClasses::ACTIVE,
                CssPseudoClass::Disabled => self.compound.pseudoclasses |= PseudoClasses::DISABLED,
                CssPseudoClass::Current => self.compound.pseudoclasses |= PseudoClasses::CURRENT,
                CssPseudoClass::Checked => self.compound.pseudoclasses |= PseudoClasses::CHECKED,
                CssPseudoClass::Enabled => self.compound.excluded |= PseudoClasses::DISABLED,
                CssPseudoClass::Custom { name } => {
                    if name.as_ref() == "min" {
                        self.is_min = true;
                    } else if name.as_ref() == "selected" {
                        self.compound.pseudoclasses |= PseudoClasses::SELECTED;
                    } else {
                        bail!("unsupported pseudo-class: {name}");
                    }
                }
                _ => bail!("unsupported pseudo-class"),
            },
            Component::PseudoElement(element) => {
                if let PseudoElement::Selection(_) = element {
                    self.is_selection = true;
                } else {
                    bail!("unsupported pseudo-element");
                }
            }
            _ => bail!("unsupported selector syntax"),
        }
        Ok(())
    }

    /// Whether the part is `::selection` and nothing else.
    fn is_only_selection(&self) -> bool {
        self.is_selection
            && !self.is_universal
            && !self.is_min
            && self.compound == Compound::default()
    }
}
