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
/// There are two kinds of such widgets:
///
/// - A widget that has content of its own and knows the size of it (e.g. `Text`
///   and `Image`). It cannot contain other widgets: the widgets it builds
///   are not arranged. This is the default.
/// - A widget that contains other widgets (`is_container` returns `true`) and replaces
///   the size hints that follow from arranging them in a grid (e.g. `ScrollArea`,
///   which can be smaller than its content). The widgets are still arranged as usual.
///
/// The size of any other widget is determined by the widgets it contains.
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
    /// For a widget that contains other widgets, the content is what is inside
    /// its paddings and its border, which are added to the result. Only the widths
    /// of the result are used if the width of the request is `None`, and only
    /// the heights are used otherwise. The size hints of the children
    /// and the result of the usual calculation are available from the request.
    ///
    /// The result may only depend on the data of the widget and on the request:
    /// its style, its width, the fonts and the images of its system, and what
    /// the request tells about the children. The layout stores the result and requests
    /// it again only when one of them changes. The method can be called more than once
    /// for the same request.
    ///
    /// The widget cannot be changed by this. If something has to be kept between calls
    /// (e.g. a shaped text), the widget stores it in a field with interior mutability.
    ///
    /// If an error is returned, it is logged as a warning. The content has no size then,
    /// and a widget that contains other widgets has the size hints
    /// of the usual calculation.
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint>;

    /// Whether the widget contains other widgets: the widgets it builds are arranged,
    /// and `size_hint` replaces the size hints that follow from them.
    /// The result must always be the same for a widget.
    fn is_container(&self) -> bool {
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
            default_hint: SizeHint::default(),
            child_hint: None,
        }
    }

    /// Makes it a request to a widget that contains other widgets.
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
    /// and everything is zero for a widget that doesn't contain other widgets.
    pub fn default_hint(&self) -> SizeHint {
        self.default_hint
    }

    /// Returns the horizontal size hint of the child with this key, with its paddings
    /// and its border. It's available whether or not the child is in the grid.
    ///
    /// Returns `None` if there is no such child and for a widget that doesn't contain
    /// other widgets. The hint of a hidden child is empty.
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
}

/// Widget extension trait of a widget that takes part in arranging the widgets it contains
/// or reacts to its own size being chosen.
///
/// The widgets are arranged in a grid, as usual, and the widget can change the resulting
/// positions and sizes and cut off parts of the widgets (see `arrange`).
/// It doesn't affect the size hints (see `WidgetWithSizeHint` for that).
/// It can ask for more width when its height is restricted (see `extra_width`).
///
/// A widget that has content of its own (see `WidgetWithSizeHint`) doesn't contain
/// other widgets, so it has nothing to arrange. It can still ask for a part of its content
/// to be shown (see `ArrangeContext::scroll_to_rect`).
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

    /// Whether the widget prefers a different width depending on its height
    /// (see `extra_width`). The result must always be the same for a widget.
    fn width_depends_on_height(&self) -> bool {
        false
    }

    /// Returns the width that the widget needs in addition to its preferred width
    /// when it has the height that the widget that contains it is going to give it.
    /// It's only called if `width_depends_on_height` returns `true`.
    ///
    /// The size hints of a widget don't depend on its height. This is for a widget
    /// that needs more space when its height is restricted (e.g. a `ScrollArea`
    /// needs space for the vertical scroll bar when its content doesn't fit). The widget
    /// that contains this one arranges its items, asks each of them for the extra width
    /// for the height that the item gets, and arranges the items again with the preferred
    /// widths increased by the results. So the extra width is only available
    /// if the containing widget has the space for it, and it doesn't affect the size hints
    /// of the containing widget. The extra width is not asked for if the width
    /// of the widget is set by the stylesheet.
    ///
    /// `ctx` describes the widget and its children as they are arranged when
    /// the widget has the size that it gets without the extra width (`ArrangeContext::size`).
    /// Changes made through `ctx` are discarded.
    ///
    /// The result may only depend on the data of the widget and on `ctx`.
    fn extra_width(&self, _ctx: &mut ArrangeContext<'_>) -> PhysicalPixels {
        PhysicalPixels::ZERO
    }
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
/// and nested windows don't. A widget that has content of its own has no children here.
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
    scroll_requests: Vec<Rect>,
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
        self.scroll_requests.push(rect);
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

    /// Preferred size of the child. The height is for the width that the child has in the grid.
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
    /// and the rects passed to `scroll_to_rect`.
    pub(crate) fn into_parts(self) -> (impl Iterator<Item = ArrangedRect>, Vec<Rect>) {
        let rects = self.children.into_iter().map(|child| ArrangedRect {
            rect: child.rect,
            clip: child.clip,
            mouse_area: child.mouse_area,
        });
        (rects, self.scroll_requests)
    }
}
