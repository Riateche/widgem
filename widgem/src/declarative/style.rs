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

mod convert;
pub mod declaration;
pub mod selector;
pub mod sheet;
pub mod values;
