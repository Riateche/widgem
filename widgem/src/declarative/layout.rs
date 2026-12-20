//! Layout: sizes and positions of widgets.
//!
//! The functions of the submodules don't deal with widgets: they work with sizes and
//! size hints, so they can be used and tested separately from the widget tree.
//! All sizes are in physical pixels.

use crate::{
    declarative::{style::InheritedStyle, system::System},
    types::{PhysicalPixels, Size},
};

pub mod align;
pub mod container;
pub mod grid;
pub mod solve;
pub mod track;

#[cfg(test)]
mod tests;

/// Widget extension trait of a widget that has content of its own
/// and knows the size of it (e.g. `Text` and `Image`).
///
/// The layout uses it only for a widget that cannot contain other widgets:
/// an atomic widget without `children`. The size of any other widget is determined
/// by the widgets it contains. A widget that cannot contain other widgets
/// and doesn't implement this trait has no size of its own.
///
/// `Widget::as_widget_with_size_hint` of the widget must return the widget.
/// `#[derive(Widget)]` does it if the struct has
/// the `#[extensions(WidgetWithSizeHint)]` attribute.
pub trait WidgetWithSizeHint {
    /// Returns the size that the content of the widget takes, in physical pixels.
    ///
    /// If `width` is `None`, it is the size of the content when nothing restricts it.
    /// Otherwise, it is the size of the content when it has to fit into this width:
    /// content that can adapt to the width (e.g. a text that can be wrapped) usually
    /// becomes higher. The returned width can be larger than `width`
    /// if the content cannot be made that narrow.
    ///
    /// `style` is the inherited style of the widget. The result may only depend
    /// on the data of the widget, on `style`, on `width` and on the fonts of `system`:
    /// the layout stores the result and requests it again only when one of them changes.
    fn size_hint(
        &mut self,
        system: &mut System,
        style: &InheritedStyle,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size>;
}
