//! Layout: sizes and positions of widgets.
//!
//! The functions of the submodules don't deal with widgets: they work with sizes and
//! size hints, so they can be used and tested separately from the widget tree.
//! All sizes are in physical pixels.

use {
    crate::{
        declarative::{key::Key, style::InheritedStyle, system::System},
        types::{PhysicalPixels, Rect, Size},
    },
    anyhow::Context,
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
/// A widget that implements this trait cannot contain other widgets: the widgets
/// it builds are not arranged. The size of any other widget is determined
/// by the widgets it contains.
///
/// `Widget::as_widget_with_size_hint` of the widget must return the widget.
/// `#[derive(Widget)]` does it if the struct has
/// the `#[provide_extensions(WidgetWithSizeHint)]` attribute.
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

/// Widget extension trait of a widget that takes part in arranging the widgets it contains.
///
/// The widgets are arranged in a grid, as usual, and the widget can change the resulting
/// positions and sizes (see `arrange`). It doesn't affect the size hints. It's also the way
/// for a widget to learn its own size and the geometry of its children.
///
/// It has no effect on a widget that has content of its own (see `WidgetWithSizeHint`):
/// such a widget doesn't contain other widgets.
///
/// `Widget::as_widget_with_layout` and `Widget::as_widget_with_layout_mut` of the widget
/// must return the widget. `#[derive(Widget)]` does it if the struct has
/// the `#[provide_extensions(WidgetWithLayout)]` attribute.
pub trait WidgetWithLayout {
    /// Called after the layout has chosen the positions and the sizes of the children
    /// and before they are applied. The widget can change them with `ArrangeContext::set_rect`.
    ///
    /// The result may only depend on the data of the widget and on `ctx`. It's called again when
    /// the widget is modified, when its size, its scale or its font size changes,
    /// and when its children have to be arranged again for another reason.
    ///
    /// The widget can store the geometry to use it in its event handlers. However,
    /// the output of `build` must not depend on what is stored: changes made
    /// by this function don't cause the widget to be built again.
    ///
    /// If an error is returned, it is logged as a warning, and the changes
    /// made with `ArrangeContext::set_rect` are discarded.
    fn arrange(&mut self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()>;
}

/// A child of a widget that is being arranged. See `ArrangeContext`.
#[derive(Debug)]
pub(crate) struct ArrangedChild {
    pub key: Key,
    pub rect: Rect,
    pub preferred_size: Size,
}

/// The size of a widget and the geometry of its children.
/// See `WidgetWithLayout::arrange`.
///
/// Only the children that take part in the layout are available: hidden widgets
/// and nested windows don't.
#[derive(Debug)]
pub struct ArrangeContext<'a> {
    size: Size,
    style: &'a InheritedStyle,
    children: Vec<ArrangedChild>,
}

impl<'a> ArrangeContext<'a> {
    pub(crate) fn new(size: Size, style: &'a InheritedStyle, children: Vec<ArrangedChild>) -> Self {
        Self {
            size,
            style,
            children,
        }
    }

    /// Size of the widget.
    pub fn size(&self) -> Size {
        self.size
    }

    /// Inherited style of the widget.
    pub fn style(&self) -> &'a InheritedStyle {
        self.style
    }

    fn child(&self, key: &Key) -> Option<&ArrangedChild> {
        self.children.iter().find(|child| child.key == *key)
    }

    /// Position and size of the child in the coordinates of the widget.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn rect(&self, key: &Key) -> Option<Rect> {
        Some(self.child(key)?.rect)
    }

    /// Preferred size of the child. The height is for the width that the child has in the grid.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn preferred_size(&self, key: &Key) -> Option<Size> {
        Some(self.child(key)?.preferred_size)
    }

    /// Changes the position and the size of the child. An empty rect makes it not shown.
    ///
    /// Returns an error if there is no such child or it doesn't take part in the layout.
    pub fn set_rect(&mut self, key: &Key, rect: Rect) -> anyhow::Result<()> {
        let child = self.children.iter_mut().find(|child| child.key == *key);
        child
            .with_context(|| format!("no child with key {key:?} in the layout"))?
            .rect = rect;
        Ok(())
    }

    pub(crate) fn into_rects(self) -> impl Iterator<Item = Rect> {
        self.children.into_iter().map(|child| child.rect)
    }
}
