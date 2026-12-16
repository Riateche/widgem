//! CSS-based styling.
//!
//! Stylesheets and inline styles are parsed with `lightningcss` and then converted to
//! [declarations](declaration::Declaration): one supported property with
//! a [typed value](declaration::Value). A shorthand property like `padding` becomes
//! a separate declaration for each property it sets. Everything that is not supported is rejected
//! at this stage, so later stages only deal with valid, typed data.

mod convert;
pub mod declaration;
pub mod values;
