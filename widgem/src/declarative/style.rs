//! CSS-based styling.
//!
//! Stylesheets and inline styles are parsed with `lightningcss` and then converted to
//! [declarations](declaration::Declaration): one supported property with
//! a [typed value](declaration::Value). A shorthand property like `padding` becomes
//! a separate declaration for each property it sets. Everything that is not supported is rejected
//! at this stage, so later stages only deal with valid, typed data.
//!
//! A [stylesheet](sheet::StyleSheet) is a list of rules: [selectors](selector::Selector)
//! with declarations. [`StyleSheets`](sheet::StyleSheets) combines all stylesheets that are
//! in effect and substitutes variables, which can only be defined in `:root` rules.
//!
//! Selectors are matched against widgets. A widget is identified by its
//! [tag](crate::declarative::widget::Widget::tag) (the name of its type), its classes,
//! which are stored in [`Style`] together with the individually set properties
//! and the inline style,
//! and its [pseudo-classes](PseudoClasses).
//!
//! The [cascade](cascade::Cascade) chooses the value of each property of a widget among
//! the declarations of the matching rules and the inline style. The result is converted
//! to [computed styles](computed): the [inherited style](computed::InheritedStyle)
//! that every widget has, the [item style](computed::ItemStyle) and
//! the [container style](computed::ContainerStyle) used by the layout,
//! and a typed style for some atomic widgets.
//!
//! An application starts with the stylesheets of a [`Theme`]. A stylesheet can have
//! a [resource origin](ResourceOrigin): the place where the files it references are located.

pub mod cascade;
pub mod computed;
mod convert;
pub mod declaration;
pub mod properties;
pub mod resource;
pub mod selector;
pub mod sheet;
#[cfg(test)]
mod test_utils;
pub mod theme;
pub mod values;

pub use {
    computed::{
        ComputedStyle, ContainerStyle, ImageStyle, InheritedStyle, ItemStyle, StyleChange,
        StyleComputer, StyleInput, TextStyle,
    },
    properties::{
        GridRange, Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle,
        WidgetWithStyle,
    },
    resource::{ResourceOrigin, StyleUrl},
    selector::PseudoClasses,
    sheet::StyleSheet,
    theme::Theme,
    values::{Em, EmSuffix},
};
