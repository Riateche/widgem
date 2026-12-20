//! Layout algorithms.
//!
//! The functions of this module don't deal with widgets: they work with sizes and
//! size hints, so they can be used and tested separately from the widget tree.
//! All sizes are in physical pixels.

pub mod align;
pub mod container;
pub mod grid;
pub mod solve;
pub mod track;
