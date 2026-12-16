use crate::declarative::{
    input::MouseEvents,
    property::Property,
    widget::{Render, Widget, WidgetCommon},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Atomic widget that displays a straight line.
#[derive(Debug, Clone, Default, Widget, Render)]
#[flags(atomic)]
pub struct Line {
    #[property(copy)]
    orientation: Property<Orientation>,
    mouse_events: MouseEvents,
    common: WidgetCommon,
}
