//! CSS-based styling.
//!
//! Stylesheets and inline styles are parsed with `lightningcss` and then converted to
//! declarations: one supported [property](declaration::Property) with
//! a [typed value](declaration::Value). A shorthand property like `padding` becomes
//! a separate declaration for each property it sets. Everything that is not supported is rejected
//! at this stage, so later stages only deal with valid, typed data.
//!
//! A [stylesheet](StyleSheet) is a list of rules: selectors with declarations.
//! All stylesheets that are in effect are combined, and variables are substituted:
//! they can only be defined in `:root` rules.
//!
//! Selectors are matched against widgets. A widget is identified by its
//! [tag](crate::widget::Widget::tag) (the name of its type), its classes,
//! which are stored in [`Style`] together with the individually set properties
//! and the inline style,
//! and its [pseudo-classes](PseudoClasses).
//!
//! The cascade chooses the value of each property of a widget among
//! the declarations of the matching rules and the inline style. The result is converted
//! to computed styles: the [inherited style](InheritedStyle)
//! that every widget has, the [item style](ItemStyle) and
//! the [common style](CommonStyle) used by the layout,
//! and a typed style for some widgets.
//!
//! An application starts with the stylesheets of a [`Theme`]. A stylesheet can have
//! a [resource origin](ResourceOrigin): the place where the files it references are located.

pub(crate) mod cascade;
pub(crate) mod computed;
mod convert;
pub mod declaration;
mod properties;
mod resource;
pub(crate) mod selector;
pub(crate) mod sheet;
#[cfg(test)]
mod test_utils;
mod theme;
pub mod values;

pub use {
    computed::{
        Border, CommonStyle, ComputedStyle, Gap, GridPlacement, ImageStyle, InheritedStyle,
        ItemStyle, Padding, StyleComputer, StyleInput, TextStyle, WidgetStyle,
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
