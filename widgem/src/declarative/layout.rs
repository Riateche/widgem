//! Layout: sizes and positions of widgets.
//!
//! The functions of the submodules don't deal with widgets: they work with sizes and
//! size hints, so they can be used and tested separately from the widget tree.
//! All sizes are in physical pixels.

use {
    crate::{
        declarative::{
            event::Event, key::Key, layout::track::AxisHint, style::WidgetStyle, system::System,
        },
        types::{Axis, PhysicalPixels, Rect, Size},
    },
    anyhow::Context,
    std::fmt::Debug,
};

pub mod align;
pub mod container;
pub mod grid;
pub mod solve;
pub mod track;

#[cfg(test)]
mod tests;

/// Widget extension trait of a widget that calculates its size hints.
///
/// The size of any other widget is determined by the widgets it contains: the size hints
/// follow from arranging them in a grid. A widget with this extension replaces them:
///
/// - A widget that has content of its own knows the size of it (e.g. `Text`
///   and `Image`). It usually doesn't build other widgets.
/// - A widget that contains other widgets can have other size hints than its grid
///   (e.g. `ScrollArea`, which can be smaller than its content).
///   The widgets are still arranged as usual.
///
/// `Widget::as_widget_with_size_hint` of the widget must return the widget.
/// `#[derive(Widget)]` does it if the struct has
/// the `#[provide_extensions(WidgetWithSizeHint)]` attribute.
pub trait WidgetWithSizeHint {
    /// Returns the sizes of the content of the widget, in physical pixels:
    /// the size that it prefers and the smallest size that it can have.
    /// A `Size` can be converted to the result if they are the same.
    ///
    /// If the width of the request is `None`, they are the sizes of the content when
    /// nothing restricts it. Otherwise, they are the sizes of the content when it has
    /// to fit into this width: content that can adapt to the width (e.g. a text that can
    /// be wrapped) usually becomes higher. The returned widths can be larger than
    /// the requested one if the content cannot be made that narrow.
    ///
    /// The content is what is inside the paddings and the border of the widget,
    /// which are added to the result.
    ///
    /// If the height of the request is specified (see `width_depends_on_height`),
    /// they are the sizes of the content when it has this height: only the widths
    /// of the result are used. The width and the height of a request are never
    /// specified together.
    ///
    /// If the widget has children, only the widths of the result are used if the width
    /// of the request is `None`, and only the heights are used otherwise. The size hints
    /// of the children and the result of the usual calculation are available
    /// from the request. If the widget has no children, the heights that are returned
    /// when the width of the request is `None` are also used for any width that
    /// the preferred width fits into.
    ///
    /// The result may only depend on the data of the widget and on the request:
    /// its style, its width, its height, the fonts and the images of its system, and what
    /// the request tells about the children. The layout stores the result and requests
    /// it again only when one of them changes. The method can be called more than once
    /// for the same request.
    ///
    /// The widget cannot be changed by this. If something has to be kept between calls
    /// (e.g. a shaped text), the widget stores it in a field with interior mutability.
    ///
    /// If an error is returned, it is logged as a warning, and the widget has
    /// the size hints of the usual calculation: without children, they are its paddings
    /// and its border.
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint>;

    /// Whether the content of the widget needs a different width when the height
    /// of the widget is smaller than its preferred height (e.g. a `ScrollArea` needs
    /// space for the vertical scroll bar when its content doesn't fit).
    /// The result must always be the same for a widget.
    ///
    /// The size hints of a widget are its width when nothing restricts it, its height
    /// for a width, and its width for a height. For most widgets the last one is always
    /// the same as the first one. It's different if this method returns `true`
    /// or if the widget contains a widget whose width depends on its height:
    ///
    /// - Such a widget is asked for its sizes with `SizeHintRequest::height` specified.
    ///   A widget that doesn't return `true` here and only uses
    ///   `SizeHintRequest::default_hint` doesn't have to check the height.
    /// - A height that is not smaller than the preferred height that the widget has
    ///   when it has its preferred width doesn't restrict the widget: the widget
    ///   is not asked, and its width is the one that it has when nothing restricts it.
    /// - A widget that contains this one arranges its items in two passes. First,
    ///   the items are arranged with the widths that they have when nothing restricts
    ///   them. Then the items are arranged again with the widths that they have for
    ///   the heights that they got in the first pass. So the widget gets the width
    ///   it asks for if the containing widget has the space for it.
    /// - The width that a containing widget has for a height is calculated
    ///   in the same way: its items are arranged as if it had that height
    ///   and its preferred width, and the widths that the items have for the heights
    ///   that they got are used. So the request reaches the widget that has
    ///   the space for it.
    ///
    /// The size hints that a widget has when nothing restricts it are not affected.
    fn width_depends_on_height(&self) -> bool {
        false
    }
}

/// Sizes of the content of a widget, in physical pixels.
/// See `WidgetWithSizeHint::size_hint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeHint {
    /// The smallest size that the content can have.
    pub min: Size,
    /// The size that the content prefers.
    pub preferred: Size,
}

impl From<Size> for SizeHint {
    /// The content prefers this size and cannot be smaller.
    fn from(size: Size) -> Self {
        Self {
            min: size,
            preferred: size,
        }
    }
}

/// Returns the stored size hint of a child along one axis: the horizontal one
/// if the width is `None`, the vertical one for this width otherwise.
/// Returns `None` if there is no child with this key.
pub(crate) type ChildHint<'a> =
    Box<dyn FnMut(&Key, Option<PhysicalPixels>) -> Option<AxisHint> + 'a>;

/// What a widget needs to calculate the size of its content.
/// See `WidgetWithSizeHint::size_hint`.
pub struct SizeHintRequest<'a> {
    system: &'a mut System,
    style: WidgetStyle<'a>,
    width: Option<PhysicalPixels>,
    height: Option<PhysicalPixels>,
    unrestricted_hint: SizeHint,
    // Hint calculated from the hints of the widget's children.
    default_hint: SizeHint,
    child_hint: Option<ChildHint<'a>>,
}

impl<'a> SizeHintRequest<'a> {
    pub(crate) fn new(
        system: &'a mut System,
        style: WidgetStyle<'a>,
        width: Option<PhysicalPixels>,
    ) -> Self {
        Self {
            system,
            style,
            width,
            height: None,
            unrestricted_hint: SizeHint::default(),
            default_hint: SizeHint::default(),
            child_hint: None,
        }
    }

    /// Makes the request ask for the widths of the content when it has the height
    /// `height`. `unrestricted_hint` is what the widget has when nothing restricts it
    /// (see `unrestricted_hint`). The width of the request must be `None`.
    pub(crate) fn with_height(
        mut self,
        height: PhysicalPixels,
        unrestricted_hint: SizeHint,
    ) -> Self {
        debug_assert!(self.width.is_none());
        self.height = Some(height);
        self.unrestricted_hint = unrestricted_hint;
        self
    }

    /// Adds what the layout knows about the children of the widget.
    /// See `grid_hint`, `child_width_hint` and `child_height_hint`.
    pub(crate) fn with_children(
        mut self,
        default_hint: SizeHint,
        child_hint: ChildHint<'a>,
    ) -> Self {
        self.default_hint = default_hint;
        self.child_hint = Some(child_hint);
        self
    }

    /// The sizes of the content that follow from arranging the children in a grid,
    /// as it's done for a widget without this extension. The gaps are included,
    /// the paddings and the border are not.
    ///
    /// Only the sizes along the requested axis are available: the widths if `width`
    /// is `None`, and the heights for this width otherwise. The rest is zero,
    /// and everything is zero for a widget without children. If `height` is specified,
    /// the widths are the ones that the grid has for this height
    /// (see `WidgetWithSizeHint::width_depends_on_height`).
    pub fn default_hint(&self) -> SizeHint {
        self.default_hint
    }

    /// Returns the horizontal size hint of the child with this key, with its paddings
    /// and its border. It's available whether or not the child is in the grid.
    ///
    /// Returns `None` if there is no such child. The hint of a hidden child is empty.
    pub fn child_width_hint(&mut self, key: &Key) -> Option<AxisHint> {
        self.child_hint.as_mut()?(key, None)
    }

    /// Returns the vertical size hint that the child with this key has when its width
    /// is `width`. See `child_width_hint`.
    pub fn child_height_hint(&mut self, key: &Key, width: PhysicalPixels) -> Option<AxisHint> {
        self.child_hint.as_mut()?(key, Some(width))
    }

    /// Global state of the application.
    pub fn system(&mut self) -> &mut System {
        self.system
    }

    /// Style of the widget.
    pub fn style(&self) -> WidgetStyle<'a> {
        self.style
    }

    /// The width that the content has to fit into. `None` if nothing restricts it.
    pub fn width(&self) -> Option<PhysicalPixels> {
        self.width
    }

    /// The height that the content has, if the widths of the content for a height
    /// are requested (see `WidgetWithSizeHint::width_depends_on_height`).
    /// `None` if nothing restricts the height.
    pub fn height(&self) -> Option<PhysicalPixels> {
        self.height
    }

    /// The widths of the content when nothing restricts it, without the paddings
    /// and the border: what the widget has returned for a request without a width
    /// and a height, or the widths of the grid if that has failed.
    /// The heights are zero.
    ///
    /// It's only available if `height` is specified. Otherwise, everything is zero.
    pub fn unrestricted_hint(&self) -> SizeHint {
        self.unrestricted_hint
    }
}

/// Widget extension trait of a widget that takes part in arranging the widgets it contains
/// or reacts to its own size being chosen.
///
/// The widgets are arranged in a grid, as usual, and the widget can change the resulting
/// positions and sizes and cut off parts of the widgets (see `arrange`).
/// It doesn't affect the size hints (see `WidgetWithSizeHint` for that).
///
/// A widget without children has nothing to arrange. It can still ask for a part
/// of its content to be shown (see `ArrangeContext::scroll_to_rect`).
///
/// `Widget::as_widget_with_layout` of the widget
/// must return the widget. `#[derive(Widget)]` does it if the struct has
/// the `#[provide_extensions(WidgetWithLayout)]` attribute.
pub trait WidgetWithLayout {
    /// Called after the layout has chosen the size of the widget and the positions
    /// and the sizes of its children, before they are applied to the children.
    /// The widget can change them with `ArrangeContext::set_rect`
    /// and restrict the part of a child that is shown with `ArrangeContext::set_clip`.
    ///
    /// The result may only depend on the data of the widget and on `ctx`. It's called again when
    /// the widget is modified, when its size, the part of it that is shown, its scale
    /// or its font size changes, and when its children have to be arranged again
    /// for another reason.
    ///
    /// The widget cannot be changed by this. Its event handlers get the resulting
    /// geometry from the event (see `Event::geometry`).
    ///
    /// If an error is returned, it is logged as a warning, and the changes
    /// made with `ArrangeContext::set_rect` and `ArrangeContext::set_clip`
    /// and the requests made with `ArrangeContext::scroll_to_rect` are discarded.
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()>;
}

/// A child of a widget that is being arranged. See `ArrangeContext`.
#[derive(Debug)]
pub(crate) struct ArrangedChild {
    pub key: Key,
    pub rect: Rect,
    pub preferred_size: Size,
    pub expanding_x: bool,
    pub expanding_y: bool,
    /// See `ArrangeContext::set_clip`.
    pub clip: Option<Rect>,
    /// See `ArrangeContext::set_mouse_area`.
    pub mouse_area: Option<Rect>,
}

/// A widget extension trait for widgets that show a part of their content
/// and can choose which part it is (e.g. `ScrollArea`).
///
/// To implement it, implement the trait for the widget and return the widget from
/// `Widget::as_widget_with_scroll_requests_mut`. `#[derive(Widget)]` does the latter
/// if the struct has the `#[provide_extensions(WidgetWithScrollRequests)]` attribute.
pub trait WidgetWithScrollRequests {
    /// Called when a widget inside this widget has asked to be shown
    /// (see `SystemContext::scroll_to_rect` and `ArrangeContext::scroll_to_rect`)
    /// or has received the keyboard focus from the Tab key or from an assistive technology.
    /// The data of the event is what should be shown, in the coordinates of this widget
    /// according to the current layout (see `Event::geometry`). It can be outside
    /// of this widget.
    ///
    /// The widget should change itself so that it shows as much of that rect
    /// as possible. After that the widgets that contain this widget get the same request,
    /// with the rect where the layout puts it then.
    ///
    /// If an error is returned, it is logged as a warning.
    fn scroll_to_rect(&mut self, event: Event<'_, Rect>) -> anyhow::Result<()>;
}

/// A request made by `WidgetWithLayout::arrange` to show a part of the widget.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArrangeScrollRequest {
    /// The part of the widget, in its coordinates.
    pub rect: Rect,
    /// See `ArrangeContext::scroll_to_rect_in_closest`.
    pub only_closest: bool,
}

/// What `WidgetWithLayout::arrange` has chosen for a child.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArrangedRect {
    pub rect: Rect,
    /// See `ArrangeContext::set_clip`.
    pub clip: Option<Rect>,
    /// See `ArrangeContext::set_mouse_area`.
    pub mouse_area: Option<Rect>,
}

/// Returns the preferred height that the child with the specified index
/// in `ArrangeContext::children` has when it has the specified width.
pub(crate) type HeightHintFn<'a> =
    dyn FnMut(&mut System, usize, PhysicalPixels) -> PhysicalPixels + 'a;

/// The size of a widget and the geometry of its children.
/// See `WidgetWithLayout::arrange`.
///
/// Only the children that take part in the layout are available: hidden widgets
/// and nested windows don't.
#[derive(derive_more::Debug)]
pub struct ArrangeContext<'a> {
    system: &'a mut System,
    size: Size,
    content_rect: Rect,
    style: WidgetStyle<'a>,
    children: Vec<ArrangedChild>,
    #[debug(skip)]
    height_hint: Box<HeightHintFn<'a>>,
    /// See `scroll_to_rect`.
    scroll_requests: Vec<ArrangeScrollRequest>,
}

impl<'a> ArrangeContext<'a> {
    pub(crate) fn new(
        system: &'a mut System,
        size: Size,
        content_rect: Rect,
        style: WidgetStyle<'a>,
        children: Vec<ArrangedChild>,
        height_hint: Box<HeightHintFn<'a>>,
    ) -> Self {
        Self {
            system,
            size,
            content_rect,
            style,
            children,
            height_hint,
            scroll_requests: Vec::new(),
        }
    }

    /// Global state of the application.
    pub fn system(&mut self) -> &mut System {
        self.system
    }

    /// Asks the widgets that contain the widget to show `rect`, a part of the widget
    /// in its coordinates, according to the size that the widget has now.
    /// It works like `SystemContext::scroll_to_rect`.
    ///
    /// `WidgetWithLayout::arrange` is called more often than something changes
    /// in the widget (e.g. when another part of it becomes shown), so the widget
    /// should only ask for it when it's needed: otherwise the user cannot choose
    /// what is shown.
    pub fn scroll_to_rect(&mut self, rect: Rect) {
        self.scroll_requests.push(ArrangeScrollRequest {
            rect,
            only_closest: false,
        });
    }

    /// Does the same as `scroll_to_rect`, but only the closest widget that handles
    /// such requests (see `WidgetWithScrollRequests`) is asked to show `rect`:
    /// the widgets that contain it stay as they are. This is for a change
    /// that the user has not made, which should not move the content that the user
    /// is looking at.
    pub fn scroll_to_rect_in_closest(&mut self, rect: Rect) {
        self.scroll_requests.push(ArrangeScrollRequest {
            rect,
            only_closest: true,
        });
    }

    /// Size of the widget.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The area of the widget inside its paddings and its border, in the coordinates
    /// of the widget: where the grid arranges the children. The paddings are the ones
    /// that are used when there is enough space.
    pub fn content_rect(&self) -> Rect {
        self.content_rect
    }

    /// Style of the widget.
    pub fn style(&self) -> WidgetStyle<'a> {
        self.style
    }

    fn index(&self, key: &Key) -> Option<usize> {
        self.children.iter().position(|child| child.key == *key)
    }

    fn child(&self, key: &Key) -> Option<&ArrangedChild> {
        self.children.iter().find(|child| child.key == *key)
    }

    fn child_mut(&mut self, key: &Key) -> anyhow::Result<&mut ArrangedChild> {
        let child = self.children.iter_mut().find(|child| child.key == *key);
        child.with_context(|| format!("no child with key {key:?} in the layout"))
    }

    /// Position and size of the child in the coordinates of the widget.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn rect(&self, key: &Key) -> Option<Rect> {
        Some(self.child(key)?.rect)
    }

    /// Preferred size of the child: the width that it has when nothing restricts it,
    /// and the height for the width that the child has in the grid.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn preferred_size(&self, key: &Key) -> Option<Size> {
        Some(self.child(key)?.preferred_size)
    }

    /// Preferred height of the child when it has the specified width.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn preferred_height(&mut self, key: &Key, width: PhysicalPixels) -> Option<PhysicalPixels> {
        let index = self.index(key)?;
        Some((self.height_hint)(self.system, index, width))
    }

    /// Whether the child takes extra space along the axis when it's available.
    ///
    /// Returns `None` if there is no such child or it doesn't take part in the layout.
    pub fn is_expanding(&self, key: &Key, axis: Axis) -> Option<bool> {
        let child = self.child(key)?;
        Some(match axis {
            Axis::X => child.expanding_x,
            Axis::Y => child.expanding_y,
        })
    }

    /// Changes the position and the size of the child. An empty rect makes it not shown.
    ///
    /// Returns an error if there is no such child or it doesn't take part in the layout.
    pub fn set_rect(&mut self, key: &Key, rect: Rect) -> anyhow::Result<()> {
        self.child_mut(key)?.rect = rect;
        Ok(())
    }

    /// Restricts the part of the child that is shown to `clip`, which is
    /// in the coordinates of the widget: the rest of the child and of the widgets
    /// it contains is not drawn and doesn't receive mouse events. `None` removes
    /// the restriction, so the child is only cut off by the boundary of the widget.
    ///
    /// Returns an error if there is no such child or it doesn't take part in the layout.
    pub fn set_clip(&mut self, key: &Key, clip: Option<Rect>) -> anyhow::Result<()> {
        self.child_mut(key)?.clip = clip;
        Ok(())
    }

    /// Makes the child receive the mouse events that happen in `area`, which is
    /// in the coordinates of the widget, in addition to the part of the child
    /// that is shown: e.g. in the paddings of the widget around the child.
    /// The position of the pointer in such an event is outside of the child.
    /// The part of `area` that is outside of the shown part of the widget
    /// is ignored. `None` removes the additional area.
    ///
    /// Returns an error if there is no such child or it doesn't take part in the layout.
    pub fn set_mouse_area(&mut self, key: &Key, area: Option<Rect>) -> anyhow::Result<()> {
        self.child_mut(key)?.mouse_area = area;
        Ok(())
    }

    /// Returns what `WidgetWithLayout::arrange` has chosen for each child
    /// and the requests made with `scroll_to_rect` and `scroll_to_rect_in_closest`.
    pub(crate) fn into_parts(
        self,
    ) -> (
        impl Iterator<Item = ArrangedRect>,
        Vec<ArrangeScrollRequest>,
    ) {
        let rects = self.children.into_iter().map(|child| ArrangedRect {
            rect: child.rect,
            clip: child.clip,
            mouse_area: child.mouse_area,
        });
        (rects, self.scroll_requests)
    }
}
