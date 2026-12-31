use std::fmt;

/// A value that identifies an item of a widget with multiple items, like a `RadioButton`
/// of a `RadioGroup` or an item of a `Dropdown`. It's implemented for every type
/// that has the required traits.
pub trait ItemValue: Clone + PartialEq + fmt::Debug + Send + Sync + 'static {}

impl<T: Clone + PartialEq + fmt::Debug + Send + Sync + 'static> ItemValue for T {}
