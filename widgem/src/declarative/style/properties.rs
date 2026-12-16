//! Style-related data of a widget.

use {
    crate::declarative::widget::UpdateFlags,
    std::{
        borrow::Cow,
        fmt::{self, Debug},
    },
};

#[cfg(test)]
mod tests;

/// CSS classes and inline style of a widget.
///
/// Widgets that can be styled store this in a field, return it from
/// `Widget::style_properties` and get the `with_class` and `with_style` builder methods
/// from `style_properties_methods!`. `#[derive(Widget)]` does the last two
/// for a field of this type.
///
/// The content can be set but cannot be read by the widget. A change of the content
/// affects the calculated style of the widget and its descendants, but it doesn't cause
/// the widget to be rendered again, so the output of `render` must not depend on it.
#[derive(Clone, Default)]
pub struct StyleProperties {
    classes: Vec<Cow<'static, str>>,
    /// Inline CSS declarations. Empty if not set.
    inline: String,
}

impl StyleProperties {
    /// Adds a CSS class.
    pub fn add_class(&mut self, class: impl Into<Cow<'static, str>>) {
        let class = class.into();
        if !self.classes.contains(&class) {
            self.classes.push(class);
        }
    }

    /// Adds CSS declarations (`name: value; name: value`) that apply to this widget,
    /// like the `style` attribute in HTML. They take priority over previously added
    /// declarations and over stylesheets.
    pub fn add_style(&mut self, css: &str) {
        if !self.inline.is_empty() {
            self.inline.push(';');
        }
        self.inline.push_str(css);
    }

    /// Replaces the classes and the inline style with the ones from `new`.
    /// Returns `UpdateFlags::style_modified` if the content was modified.
    ///
    /// To be called from `Widget::update`, which must include the result in its own result.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        if self.classes == new.classes && self.inline == new.inline {
            return UpdateFlags::empty();
        }
        self.classes.clone_from(&new.classes);
        self.inline.clone_from(&new.inline);
        UpdateFlags::style_modified
    }

    pub(crate) fn classes(&self) -> &[Cow<'static, str>] {
        &self.classes
    }

    pub(crate) fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    /// Returns the classes that only one of `self` and `other` has.
    pub(crate) fn changed_classes<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a str> {
        let only_in = |first: &'a Self, second: &'a Self| {
            first
                .classes
                .iter()
                .map(|class| &**class)
                .filter(|class| !second.has_class(class))
        };
        only_in(self, other).chain(only_in(other, self))
    }

    /// Returns `true` if the inline CSS declarations are the same.
    pub(crate) fn has_same_inline(&self, other: &Self) -> bool {
        self.inline == other.inline
    }

    /// Returns the inline CSS declarations. Empty if not set.
    pub(crate) fn inline(&self) -> &str {
        &self.inline
    }
}

/// Doesn't show the content: it's not available to the widget.
impl Debug for StyleProperties {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StyleProperties")
    }
}

/// Defines the builder methods that set the style of a widget.
///
/// Must be used inside an `impl` block of a widget.
/// The argument is the name of the widget's field of type `StyleProperties`.
#[doc(hidden)]
#[macro_export]
macro_rules! style_properties_methods {
    ($field:ident) => {
        /// Adds a CSS class.
        pub fn with_class(
            mut self,
            class: impl ::core::convert::Into<::std::borrow::Cow<'static, str>>,
        ) -> Self {
            self.$field.add_class(class);
            self
        }

        /// Adds CSS declarations (`name: value; name: value`) that apply to this widget,
        /// like the `style` attribute in HTML. They take priority over previously added
        /// declarations and over stylesheets.
        pub fn with_style(mut self, css: impl ::core::convert::AsRef<str>) -> Self {
            self.$field.add_style(css.as_ref());
            self
        }
    };
}
#[doc(hidden)]
pub use style_properties_methods;
