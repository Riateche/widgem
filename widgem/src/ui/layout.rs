//! Layout of the widgets of a tree.
//!
//! Each `Window` is the root of a separate layout. A widget that can contain other
//! widgets arranges them in a grid (see `crate::layout`):
//!
//! - A widget contains the widgets it builds.
//! - A widget can have content of its own or replace the size hints that follow
//!   from the widgets it contains (see `WidgetWithSizeHint`).
//! - A hidden widget and a nested `Window` are not included.
//! - An empty widget (its preferred size is zero along both axes, and it's not expanding)
//!   is not in the grid: it doesn't occupy a cell, and there is no gap next to it.
//!   For example, it's an `Image` without an image.
//! - A widget with `position: absolute` is not in the grid: it's placed
//!   at its `left` and `top` with its preferred size.
//! - A widget can change how the widgets it contains are arranged and cut off
//!   parts of them (see `WidgetWithLayout`).
//! - A widget can ask for a part of it to be shown when its size is chosen
//!   (see `ArrangeContext::scroll_to_rect`).
//!
//! A widget has three kinds of size hints (see `SizeHintKind`): its width when nothing
//! restricts it, its height for a width, and its width for a height. The last one
//! is different from the first one only for a widget whose width depends on its height
//! (see `WidgetWithSizeHint::width_depends_on_height`) and for a widget that contains
//! such a widget in its grid. The same rules apply to every widget:
//!
//! - A height that is not smaller than the preferred height that the content
//!   of the widget has when the widget has its preferred width doesn't restrict
//!   the widget: its width for this height is its width when nothing restricts it.
//! - The width of a widget for a smaller height follows from arranging its items
//!   as if the widget had this height and its preferred width: it's calculated from
//!   the widths that the items have for the heights that they get.
//! - The items of a widget are arranged in two passes. In the first pass, the items
//!   have the widths that they have when nothing restricts them. In the second pass,
//!   they have the widths that they have for the heights of the first pass.
//!   The result of the second pass is used.
//!
//! So the geometry only depends on the size of the window and on the size hints.

#[cfg(test)]
use {crate::key::KeyPath, std::fmt::Write};
use {
    crate::{
        key::Key,
        layout::{
            ArrangeContext, ArrangeScrollRequest, ArrangedChild, ArrangedRect, SizeHint,
            SizeHintRequest, WidgetWithLayout,
            align::{absolute_rect, clip_rect, rects},
            container::{Grid, axis_options, content_rect, item_hint},
            grid::{Placement, place_items},
            solve::axis_totals,
            track::AxisHint,
        },
        style::{
            CommonStyle, ItemStyle,
            computed::GridPlacement,
            values::{Alignment, GridAutoFlow, Position},
        },
        system::{ScrollRequest, System},
        tree::{Change, Tree, WidgetId},
        types::{Axis, PhysicalPixels, Point, Rect, Size},
        ui::style::{LayoutImpact, StyleUpdate, Styles},
        widget::UpdateFlags,
    },
    anyhow::bail,
    std::{
        cmp::Reverse,
        collections::{BinaryHeap, HashMap},
        fmt, mem,
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Size and position of a widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Geometry {
    pub size: Size,
    /// Position of the top left corner of the widget relative to the top left corner
    /// of its parent. Zero for a `Window`.
    pub origin: Point,
    /// The part of the widget that is shown in the window, in the same coordinates
    /// as `origin`: what remains of the rect of the widget after it's cut off
    /// by all its ancestors and by what its parent has chosen to show
    /// (see `ArrangeContext::set_clip`). An empty rect at zero position
    /// if no part is shown.
    pub clip: Rect,
    /// The part of the parent where the widget receives mouse events in addition
    /// to `clip`, in the same coordinates, if the parent has chosen one
    /// (see `ArrangeContext::set_mouse_area`).
    pub mouse_area: Option<Rect>,
}

impl Geometry {
    /// Position and size of the widget in the coordinates of its parent.
    pub(crate) fn rect(&self) -> Rect {
        Rect::from_pos_size(self.origin, self.size)
    }

    /// The part of the widget that is shown in the window, in the coordinates
    /// of the widget. An empty rect at zero position if no part is shown.
    pub(super) fn visible_area(&self) -> Rect {
        if self.clip.is_empty() {
            Rect::default()
        } else {
            self.clip.translate(-self.origin)
        }
    }
}

/// Size hints of a widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SizeHints {
    /// The size that the layout doesn't go below.
    pub min: Size,
    /// The size that is used when there is enough space.
    pub preferred: Size,
    /// Whether the widget takes extra horizontal space when it's available.
    pub expanding_x: bool,
    /// Whether the widget takes extra vertical space when it's available.
    pub expanding_y: bool,
}

/// Number of widths for which the height hints of a widget are stored.
const HEIGHT_HINT_COUNT: usize = 4;

type Hook = Box<dyn FnMut(WidgetId) + Send>;
type SizeHintHook = Box<dyn FnMut(WidgetId, SizeHintKind) + Send>;

/// A kind of size hint of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SizeHintKind {
    /// The horizontal size hint when nothing restricts the widget.
    Width,
    /// The vertical size hint of the widget that has the specified width.
    HeightForWidth(PhysicalPixels),
    /// The horizontal size hint of the widget that has the specified height.
    WidthForHeight(PhysicalPixels),
}

/// Layout of all widgets of a tree.
#[derive(Default)]
pub(super) struct Layout {
    /// Layout-related state of each widget of the tree.
    entries: HashMap<WidgetId, LayoutEntry>,
    /// Widgets whose layout may be out of date.
    queue: LayoutQueue,
    /// Whether the geometry of a widget has changed since the last
    /// `take_geometry_changed`.
    geometry_changed: bool,
    /// See `Ui::on_size_hint`.
    on_size_hint: Option<SizeHintHook>,
    /// See `Ui::on_layout`.
    on_layout: Option<Hook>,
}

impl fmt::Debug for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Layout")
            .field("entries", &self.entries)
            .field("queue", &self.queue)
            .field("geometry_changed", &self.geometry_changed)
            .field("on_size_hint", &self.on_size_hint.is_some())
            .field("on_layout", &self.on_layout.is_some())
            .finish()
    }
}

/// What the layout borrows for the time of a calculation, besides its own state.
pub(super) struct LayoutContext<'a> {
    /// The widgets are only asked for the sizes of their content:
    /// the tree is not changed.
    pub tree: &'a Tree,
    pub styles: &'a Styles,
    pub system: &'a mut System,
}

/// Layout-related state of a widget.
#[derive(Debug, Default)]
struct LayoutEntry {
    /// Whether the widget calculates its size hints (see `WidgetWithSizeHint`).
    has_size_hint_extension: bool,
    /// Whether the widget takes part in arranging the widgets it contains
    /// or reacts to its size being chosen (see `WidgetWithLayout`).
    has_layout_extension: bool,
    /// Size of the window set by `Ui::set_window_size`. Only for a `Window`.
    requested_size: Option<Size>,
    /// Horizontal size hint.
    width: Option<WidthHint>,
    /// Vertical size hints for different widths. The oldest one is the first.
    heights: Vec<HeightHint>,
    /// Horizontal size hints for different heights. The oldest one is the first.
    /// Only the hints that are different from `width` are stored: the ones
    /// of a widget whose width depends on its height, for the heights that restrict it.
    widths_for_height: Vec<(PhysicalPixels, AxisHint)>,
    /// Whether a size hint has been removed from `heights` or from `widths_for_height`
    /// to make room for another one. Hints of other widgets can depend on a removed hint.
    evicted: bool,
    /// Items of the widget. `None` until its hints are calculated.
    grid: Option<Arc<GridItems>>,
    /// Whether the widget is in `LayoutQueue::hints`.
    hints_queued: bool,
    /// Whether the widget is in `LayoutQueue::arrange`.
    arrange_queued: bool,
    geometry: Option<Geometry>,
}

/// Widgets whose layout may be out of date.
#[derive(Debug, Default)]
struct LayoutQueue {
    /// Widgets whose size hints may be out of date. Can contain widgets
    /// that no longer exist.
    hints: Vec<WidgetId>,
    /// Widgets that may have to arrange the widgets they contain again.
    /// Can contain widgets that no longer exist.
    arrange: Vec<WidgetId>,
    /// Whether everything has to be calculated again.
    invalid: bool,
}

impl LayoutQueue {
    /// Requests the size hints of a widget to be calculated again.
    /// `entry` is the state of that widget.
    fn add_hints(&mut self, id: WidgetId, entry: &mut LayoutEntry) {
        if !entry.hints_queued {
            entry.hints_queued = true;
            self.hints.push(id);
        }
    }

    /// Requests a widget to arrange the widgets it contains again.
    /// `entry` is the state of that widget.
    fn add_arrange(&mut self, id: WidgetId, entry: &mut LayoutEntry) {
        if !entry.arrange_queued {
            entry.arrange_queued = true;
            self.arrange.push(id);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WidthHint {
    hint: AxisHint,
    /// Sizes of the content of the widget when nothing restricts it, if the widget
    /// calculates them and has no children (see `WidgetWithSizeHint`).
    content: Option<SizeHint>,
    /// Widths of the content of the widget, without its paddings and its border,
    /// when nothing restricts it. The heights are zero.
    content_widths: SizeHint,
    /// Whether the horizontal size hint for a height can be different from `hint`:
    /// the width of the widget or of an item of its grid depends on its height
    /// (see `WidgetWithSizeHint::width_depends_on_height`).
    depends_on_height: bool,
}

/// A vertical size hint of a widget.
#[derive(Debug, Clone, Copy)]
struct HeightHint {
    /// The width of the widget that the hint is for.
    width: PhysicalPixels,
    hint: AxisHint,
    /// The preferred height of the content with the paddings and the border,
    /// before the style of the widget replaces it (see `item_hint`).
    content_preferred: PhysicalPixels,
}

/// Widgets that a widget contains, in the order of the layout.
#[derive(Debug)]
struct GridItems {
    /// Widgets in the grid.
    items: Vec<WidgetId>,
    /// Cells of `items`.
    placement: Placement,
    /// The largest widths of the borders of `items` (see `Grid::max_item_border`).
    max_item_border: Size,
    /// Vertical positions of `items` in their cells (`align-self`).
    align_self: Vec<Alignment>,
    /// Empty widgets. They are not in the grid.
    empty: Vec<WidgetId>,
    /// Widgets with `position: absolute`.
    absolute: Vec<WidgetId>,
}

/// A size hint that is needed.
#[derive(Debug, Clone, Copy)]
enum Request {
    /// Horizontal size hint of a widget.
    Width(WidgetId),
    /// Vertical size hint of a widget that has the specified width.
    Height(WidgetId, PhysicalPixels),
    /// Horizontal size hint of a widget that has the specified height.
    WidthForHeight(WidgetId, PhysicalPixels),
}

/// Styles of a widget that the layout uses.
struct LayoutStyles<'a> {
    item: &'a ItemStyle,
    common: &'a CommonStyle,
}

#[cfg(test)]
fn format_rect(rect: Rect) -> String {
    format!(
        "{},{} {}x{}",
        rect.left().to_i32(),
        rect.top().to_i32(),
        rect.size_x().to_i32(),
        rect.size_y().to_i32()
    )
}

/// Returns the styles of a widget that takes part in the layout:
/// it exists, its style is calculated and it's not hidden.
fn layout_styles(styles: &Styles, id: WidgetId) -> Option<LayoutStyles<'_>> {
    if styles.inherited(id).ok()?.is_hidden {
        return None;
    }
    Some(LayoutStyles {
        item: styles.item(id).ok()?,
        common: styles.common(id).ok()?,
    })
}

/// Returns the space that the paddings and the border of a container take along `axis`
/// in its minimal size and in its preferred size.
fn paddings(container: &CommonStyle, axis: Axis) -> (PhysicalPixels, PhysicalPixels) {
    axis_totals(&[], &axis_options(container, axis, PhysicalPixels::ZERO))
}

/// Returns the width of the content of a container that has the width `width`.
fn content_width(container: &CommonStyle, width: PhysicalPixels) -> PhysicalPixels {
    content_rect(container, Size::new(width, PhysicalPixels::ZERO)).size_x()
}

/// Returns the height of the content of a container that has the height `height`.
fn content_height(container: &CommonStyle, height: PhysicalPixels) -> PhysicalPixels {
    content_rect(container, Size::new(PhysicalPixels::ZERO, height)).size_y()
}

/// A widget that is being arranged by the widget that contains it.
struct ArrangedItem {
    id: WidgetId,
    rect: Rect,
    preferred_size: Size,
    expanding_x: bool,
    expanding_y: bool,
    /// The part of the parent where the widget is shown, if the parent restricts it
    /// (see `ArrangeContext::set_clip`).
    clip: Option<Rect>,
    /// See `ArrangeContext::set_mouse_area`.
    mouse_area: Option<Rect>,
}

impl Layout {
    /// Lets the widget `id`, which has the size `size`, change the rects of the widgets
    /// that it contains and cut off parts of them (see `WidgetWithLayout::arrange`).
    /// `items` is empty for a widget without children.
    ///
    /// The requests to show a part of the widget that it makes are stored in the system
    /// (see `ArrangeContext::scroll_to_rect`).
    fn adjust_rects(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        size: Size,
        items: &mut [ArrangedItem],
    ) {
        let result = self.with_arrange_context(cx, id, size, items, |widget, ctx| {
            if let Err(error) = widget.arrange(ctx) {
                warn!(%id, "failed to arrange the children of a widget: {error:#}");
                return false;
            }
            true
        });
        let Some((true, rects, scroll_requests)) = result else {
            return;
        };
        for (item, arranged) in items.iter_mut().zip(rects) {
            item.rect = arranged.rect;
            item.clip = arranged.clip;
            item.mouse_area = arranged.mouse_area;
        }
        for request in scroll_requests {
            cx.system.request_scroll(ScrollRequest {
                widget: id,
                rect: Some(request.rect),
                only_closest: request.only_closest,
            });
        }
    }

    /// Calls `action` with the layout extension of the widget `id` and with the context
    /// that describes the widget of the size `size` that contains `items`
    /// (see `WidgetWithLayout`).
    ///
    /// Returns the result of `action`, what has been chosen for each of `items`
    /// through the context, and the rects that the widget has asked to show.
    /// Returns `None` if the widget has no layout extension or no style.
    fn with_arrange_context<R>(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        size: Size,
        items: &[ArrangedItem],
        action: impl FnOnce(&dyn WidgetWithLayout, &mut ArrangeContext<'_>) -> R,
    ) -> Option<(R, Vec<ArrangedRect>, Vec<ArrangeScrollRequest>)> {
        let (tree, styles) = (cx.tree, cx.styles);
        let system = &mut *cx.system;
        let style = styles.widget_style(id)?;
        let mut children = Vec::with_capacity(items.len());
        for item in items {
            // Every item is a child of the widget, so it has a key.
            let key = tree.get(item.id).and_then(|node| node.key())?;
            children.push(ArrangedChild {
                key: key.clone(),
                rect: item.rect,
                preferred_size: item.preferred_size,
                expanding_x: item.expanding_x,
                expanding_y: item.expanding_y,
                clip: item.clip,
                mouse_area: item.mouse_area,
            });
        }
        let widget = tree.get(id)?.widget().as_widget_with_layout()?;
        let content_rect = content_rect(style.common(), size);
        let ids: Vec<WidgetId> = items.iter().map(|item| item.id).collect();
        // The hints calculated here are stored like any other hints, so the widget
        // arranges its items again when they change.
        let height_hint = move |system: &mut System, index: usize, width: PhysicalPixels| {
            let Some(item) = ids.get(index) else {
                return PhysicalPixels::ZERO;
            };
            let mut cx = LayoutContext {
                tree,
                styles,
                system,
            };
            self.height_hint(&mut cx, *item, width).preferred
        };
        let mut ctx = ArrangeContext::new(
            system,
            size,
            content_rect,
            style,
            children,
            Box::new(height_hint),
        );
        let result = action(widget, &mut ctx);
        let (rects, scroll_requests) = ctx.into_parts();
        Some((result, rects.collect(), scroll_requests))
    }

    /// Returns whether the widget `id` declares that its width depends on its height
    /// (see `WidgetWithSizeHint::width_depends_on_height`).
    fn declares_width_for_height(&self, tree: &Tree, id: WidgetId) -> bool {
        let has_extension = self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.has_size_hint_extension);
        if !has_extension {
            return false;
        }
        let widget = tree
            .get(id)
            .and_then(|node| node.widget().as_widget_with_size_hint());
        widget.is_some_and(|widget| widget.width_depends_on_height())
    }

    /// Returns the sizes of the content of the widget `id` as the widget calculates
    /// them (see `WidgetWithSizeHint`), without its paddings and its border. Returns
    /// `None` if the widget doesn't do it or fails.
    ///
    /// `kind` is the hint that is needed: it contains the width of the widget that
    /// the content has to fit into or the height that the widget has, if any.
    /// `default` is the size hint of this kind that follows from the grid of the widget.
    ///
    /// If the widget asks for hints of its children that have to be calculated first,
    /// the requests for them are returned, and the widget is asked again later.
    fn content_hint(
        &self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        common: &CommonStyle,
        kind: SizeHintKind,
        default: AxisHint,
    ) -> Result<Option<SizeHint>, Vec<Request>> {
        let has_extension = self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.has_size_hint_extension);
        if !has_extension {
            return Ok(None);
        }
        let styles = cx.styles;
        let (Some(node), Some(style)) = (cx.tree.get(id), styles.widget_style(id)) else {
            return Ok(None);
        };
        let Some(widget) = node.widget().as_widget_with_size_hint() else {
            return Ok(None);
        };
        let zero = PhysicalPixels::ZERO;
        let (axis, width) = match kind {
            SizeHintKind::Width | SizeHintKind::WidthForHeight(_) => (Axis::X, None),
            SizeHintKind::HeightForWidth(width) => (Axis::Y, Some(width)),
        };
        let along_axis = |size: PhysicalPixels| match axis {
            Axis::X => Size::new(size, zero),
            Axis::Y => Size::new(zero, size),
        };
        let (min_padding, padding) = paddings(common, axis);
        let grid = SizeHint {
            min: along_axis(default.min - min_padding),
            preferred: along_axis(default.preferred - padding),
        };
        let content_width = width.map(|width| content_width(common, width));
        let mut missing = Vec::new();
        let child_hint = |key: &Key, width: Option<PhysicalPixels>| {
            let child = node.child(key)?;
            let (hint, request) = match width {
                None => (self.stored_width_hint(styles, child), Request::Width(child)),
                Some(width) => (
                    self.stored_height_hint(styles, child, width),
                    Request::Height(child, width),
                ),
            };
            if hint.is_none() {
                // The result of the widget is not used.
                missing.push(request);
            }
            Some(hint.unwrap_or_default())
        };
        let mut request = SizeHintRequest::new(cx.system, style, content_width)
            .with_children(grid, Box::new(child_hint));
        if let SizeHintKind::WidthForHeight(height) = kind {
            let unrestricted = self.entries.get(&id).and_then(|entry| entry.width);
            let unrestricted = unrestricted.map(|width| width.content_widths);
            request = request.with_height(
                content_height(common, height),
                unrestricted.unwrap_or_default(),
            );
        }
        let result = widget.size_hint(&mut request);
        drop(request);
        if !missing.is_empty() {
            return Err(missing);
        }
        match result {
            Ok(hint) => Ok(Some(hint)),
            Err(error) => {
                warn!(%id, "failed to calculate size hint: {error:#}");
                Ok(None)
            }
        }
    }

    /// See `Ui::on_size_hint`.
    #[cfg(test)]
    pub(super) fn on_size_hint(
        &mut self,
        hook: impl FnMut(WidgetId, SizeHintKind) + Send + 'static,
    ) {
        self.on_size_hint = Some(Box::new(hook));
    }

    /// See `Ui::on_layout`.
    #[cfg(test)]
    pub(super) fn on_layout(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.on_layout = Some(Box::new(hook));
    }

    /// Brings the state of the widgets up to date with what has happened in the tree.
    pub(super) fn apply_changes(&mut self, changes: &[Change]) {
        for change in changes {
            match change {
                Change::Added {
                    id,
                    has_size_hint_extension: has_size_hint,
                    has_layout_extension: has_layout,
                    ..
                } => {
                    // The widget joins the layout when its style is calculated
                    // (see `styles_updated`).
                    let entry = LayoutEntry {
                        has_size_hint_extension: *has_size_hint,
                        has_layout_extension: *has_layout,
                        ..LayoutEntry::default()
                    };
                    self.entries.insert(*id, entry);
                }
                Change::Modified { id, flags } => {
                    if let Some(entry) = self.entries.get_mut(id) {
                        if flags.contains(UpdateFlags::data_modified) {
                            if entry.has_size_hint_extension {
                                // The size of the content could have changed.
                                self.queue.add_hints(*id, entry);
                            }
                            if entry.has_layout_extension {
                                // The result of `WidgetWithLayout::arrange`
                                // could have changed.
                                self.queue.add_arrange(*id, entry);
                            }
                        }
                    }
                }
                Change::Removed { id, parent, .. } => {
                    self.entries.remove(id);
                    if let Some(parent) = parent {
                        self.mark_items_dirty(*parent);
                    }
                }
                Change::Moved { parent, .. } => {
                    // The widgets are placed in the grid in their order.
                    self.mark_items_dirty(*parent);
                }
            }
        }
    }

    /// Reacts to the results of a calculation of the styles (see `Styles::update`).
    pub(super) fn styles_updated(&mut self, tree: &Tree, checked: &[StyleUpdate]) {
        for checked in checked {
            let id = checked.id;
            match checked.layout_impact {
                LayoutImpact::None => {}
                LayoutImpact::Content => {
                    if let Some(entry) = self.entries.get_mut(&id) {
                        if entry.has_size_hint_extension {
                            self.queue.add_hints(id, entry);
                        }
                        if entry.has_layout_extension {
                            self.queue.add_arrange(id, entry);
                        }
                    }
                }
                LayoutImpact::Structure => self.mark_structure_dirty(tree, id),
            }
            if checked.is_hidden {
                // A hidden widget is not in the layout.
                self.clear_geometry(id);
            }
        }
    }

    /// Returns the stored horizontal size hint of a widget, or `None` if it has to be
    /// calculated. A widget that doesn't take part in the layout has an empty hint.
    fn stored_width_hint(&self, styles: &Styles, id: WidgetId) -> Option<AxisHint> {
        if layout_styles(styles, id).is_none() {
            return Some(AxisHint::default());
        }
        let width = self.entries.get(&id)?.width?;
        Some(width.hint)
    }

    /// Returns the stored vertical size hint of a widget for the specified width,
    /// or `None` if it has to be calculated. A widget that doesn't take part
    /// in the layout has an empty hint.
    fn stored_height_hint(
        &self,
        styles: &Styles,
        id: WidgetId,
        width: PhysicalPixels,
    ) -> Option<AxisHint> {
        if layout_styles(styles, id).is_none() {
            return Some(AxisHint::default());
        }
        Some(self.stored_height(id, width)?.hint)
    }

    /// Returns the stored vertical size hint of a widget for the specified width,
    /// or `None` if it has to be calculated.
    fn stored_height(&self, id: WidgetId, width: PhysicalPixels) -> Option<HeightHint> {
        let heights = &self.entries.get(&id)?.heights;
        heights.iter().find(|hint| hint.width == width).copied()
    }

    /// Returns the stored horizontal size hint of a widget for the specified height,
    /// or `None` if it has to be calculated. A widget that doesn't take part
    /// in the layout has an empty hint.
    fn stored_width_for_height_hint(
        &self,
        styles: &Styles,
        id: WidgetId,
        height: PhysicalPixels,
    ) -> Option<AxisHint> {
        if layout_styles(styles, id).is_none() {
            return Some(AxisHint::default());
        }
        let entry = self.entries.get(&id)?;
        let width = entry.width?;
        if !width.depends_on_height {
            return Some(width.hint);
        }
        // The height that the content prefers is not replaced by the style here:
        // a smaller height that is set by the stylesheet restricts the widget.
        let unrestricted = self.stored_height(id, width.hint.preferred)?;
        if height >= unrestricted.content_preferred {
            return Some(width.hint);
        }
        entry
            .widths_for_height
            .iter()
            .find(|(hint_height, _)| *hint_height == height)
            .map(|(_, hint)| *hint)
    }

    /// Returns whether the horizontal size hint of a widget for a height can be
    /// different from the one that it has when nothing restricts it.
    /// The horizontal size hint of the widget must be calculated already.
    fn depends_on_height(&self, styles: &Styles, id: WidgetId) -> bool {
        if layout_styles(styles, id).is_none() {
            return false;
        }
        let width = self.entries.get(&id).and_then(|entry| entry.width);
        width.is_some_and(|width| width.depends_on_height)
    }

    /// Returns the stored horizontal size hints of the widgets,
    /// or requests for the hints that have to be calculated.
    fn stored_width_hints(
        &self,
        styles: &Styles,
        items: &[WidgetId],
    ) -> Result<Vec<AxisHint>, Vec<Request>> {
        let mut widths = Vec::with_capacity(items.len());
        let mut missing = Vec::new();
        for item in items {
            match self.stored_width_hint(styles, *item) {
                Some(hint) => widths.push(hint),
                None => missing.push(Request::Width(*item)),
            }
        }
        if missing.is_empty() {
            Ok(widths)
        } else {
            Err(missing)
        }
    }

    /// Returns whether a widget is empty: its preferred size is zero along both axes,
    /// and it's not expanding.
    ///
    /// If this is not known yet, returns the request for the hint that has to be calculated.
    fn is_empty(&self, styles: &Styles, id: WidgetId) -> Result<bool, Request> {
        let Some(width) = self.stored_width_hint(styles, id) else {
            return Err(Request::Width(id));
        };
        if !width.is_empty() {
            return Ok(false);
        }
        let zero = PhysicalPixels::ZERO;
        match self.stored_height_hint(styles, id, zero) {
            Some(height) => Ok(height.is_empty()),
            None => Err(Request::Height(id, zero)),
        }
    }

    /// Collects the widgets that the specified widget contains and places them in the grid,
    /// or returns requests for the hints that have to be calculated first.
    fn grid_items(
        &self,
        tree: &Tree,
        styles: &Styles,
        id: WidgetId,
        flow: GridAutoFlow,
    ) -> Result<GridItems, Vec<Request>> {
        let mut items = Vec::new();
        let mut empty = Vec::new();
        let mut absolute = Vec::new();
        let mut missing = Vec::new();
        let mut placements: Vec<GridPlacement> = Vec::new();
        let mut align_self = Vec::new();
        let mut max_item_border = Size::default();
        let children = tree.get(id).map(|node| node.children().values());
        for child in children.into_iter().flatten().copied() {
            if tree.is_window(child) {
                // A window is the root of its own layout.
                continue;
            }
            let Some(child_styles) = layout_styles(styles, child) else {
                continue;
            };
            if child_styles.item.position == Position::Absolute {
                absolute.push(child);
                continue;
            }
            match self.is_empty(styles, child) {
                Ok(true) => empty.push(child),
                Ok(false) => {
                    items.push(child);
                    placements.push(child_styles.item.grid);
                    align_self.push(child_styles.item.align_self);
                    let width = &child_styles.common.border.width;
                    max_item_border = Size::new(
                        max_item_border.x().max(width.left).max(width.right),
                        max_item_border.y().max(width.top).max(width.bottom),
                    );
                }
                Err(request) => missing.push(request),
            }
        }
        if !missing.is_empty() {
            return Err(missing);
        }
        Ok(GridItems {
            items,
            placement: place_items(flow, &placements),
            max_item_border,
            align_self,
            empty,
            absolute,
        })
    }

    /// Calculates and stores the horizontal size hint of a widget.
    ///
    /// If hints of other widgets are needed first, nothing is done, and they are returned.
    fn calculate_width_hint(&mut self, cx: &mut LayoutContext<'_>, id: WidgetId) -> Vec<Request> {
        if self.stored_width_hint(cx.styles, id).is_some() {
            return Vec::new();
        }
        let Some(styles) = layout_styles(cx.styles, id) else {
            return Vec::new();
        };
        let container = styles.common;
        let Some(entry) = self.entries.get(&id) else {
            return Vec::new();
        };
        let grid = if let Some(grid) = &entry.grid {
            Arc::clone(grid)
        } else {
            let grid = match self.grid_items(cx.tree, cx.styles, id, container.flow) {
                Ok(grid) => Arc::new(grid),
                Err(missing) => return missing,
            };
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.grid = Some(Arc::clone(&grid));
            }
            grid
        };
        let widths = match self.stored_width_hints(cx.styles, &grid.items) {
            Ok(widths) => widths,
            Err(missing) => return missing,
        };
        let depends_on_height = self.declares_width_for_height(cx.tree, id)
            || grid
                .items
                .iter()
                .any(|item| self.depends_on_height(cx.styles, *item));
        let grid = Grid {
            style: container,
            placement: &grid.placement,
            max_item_border: grid.max_item_border,
            align_self: &grid.align_self,
        };
        let mut hint = grid.hint(Axis::X, &widths);
        let content = match self.content_hint(cx, id, container, SizeHintKind::Width, hint) {
            Ok(content) => content,
            Err(missing) => return missing,
        };
        let (min_padding, padding) = paddings(container, Axis::X);
        if let Some(content) = content {
            hint.min = content.min.x() + min_padding;
            hint.preferred = content.preferred.x() + padding;
        }
        let zero = PhysicalPixels::ZERO;
        let content_widths = SizeHint {
            min: Size::new(hint.min - min_padding, zero),
            preferred: Size::new(hint.preferred - padding, zero),
        };
        // A widget with children is only asked for its sizes along one axis.
        let has_children = cx
            .tree
            .get(id)
            .is_some_and(|node| !node.children().is_empty());
        let content = content.filter(|_| !has_children);
        let item = styles.item;
        let hint = item_hint(hint, item.width, item.min_width, item.size_policy_x);
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.width = Some(WidthHint {
                hint,
                content,
                content_widths,
                depends_on_height,
            });
        }
        if let Some(hook) = &mut self.on_size_hint {
            hook(id, SizeHintKind::Width);
        }
        Vec::new()
    }

    /// Calculates and stores the horizontal size hint of a widget for the specified
    /// height, if it's different from the hint that the widget has when nothing
    /// restricts it.
    ///
    /// If other hints are needed first, nothing is done, and they are returned.
    fn calculate_width_for_height_hint(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        height: PhysicalPixels,
    ) -> Vec<Request> {
        if self
            .stored_width_for_height_hint(cx.styles, id, height)
            .is_some()
        {
            return Vec::new();
        }
        let Some(styles) = layout_styles(cx.styles, id) else {
            return Vec::new();
        };
        let common = styles.common;
        let Some(entry) = self.entries.get(&id) else {
            return Vec::new();
        };
        let Some(width_hint) = entry.width else {
            return vec![Request::Width(id)];
        };
        let preferred_width = width_hint.hint.preferred;
        if self.stored_height(id, preferred_width).is_none() {
            // It's needed to know whether the height restricts the widget.
            return vec![Request::Height(id, preferred_width)];
        }
        let Some(grid) = &entry.grid else {
            return Vec::new();
        };
        let widths = match self.stored_width_hints(cx.styles, &grid.items) {
            Ok(widths) => widths,
            Err(missing) => return missing,
        };
        let items = &grid.items;
        let grid = Grid {
            style: common,
            placement: &grid.placement,
            max_item_border: grid.max_item_border,
            align_self: &grid.align_self,
        };
        // The first pass of arranging the items of the widget that has this height
        // (see `grid_arrangement`).
        let horizontal = grid.extents(Axis::X, preferred_width, &widths);
        let mut heights = Vec::with_capacity(items.len());
        let mut missing = Vec::new();
        for (item, extent) in items.iter().zip(horizontal) {
            match self.stored_height_hint(cx.styles, *item, extent.size) {
                Some(hint) => heights.push(hint),
                None => missing.push(Request::Height(*item, extent.size)),
            }
        }
        if !missing.is_empty() {
            return missing;
        }
        let vertical = grid.extents(Axis::Y, height, &heights);
        let mut restricted_widths = Vec::with_capacity(items.len());
        for (item, extent) in items.iter().zip(vertical) {
            match self.stored_width_for_height_hint(cx.styles, *item, extent.size) {
                Some(hint) => restricted_widths.push(hint),
                None => missing.push(Request::WidthForHeight(*item, extent.size)),
            }
        }
        if !missing.is_empty() {
            return missing;
        }
        let mut hint = grid.hint(Axis::X, &restricted_widths);
        let kind = SizeHintKind::WidthForHeight(height);
        let content = match self.content_hint(cx, id, common, kind, hint) {
            Ok(content) => content,
            Err(missing) => return missing,
        };
        if let Some(content) = content {
            let (min_padding, padding) = paddings(common, Axis::X);
            hint.min = content.min.x() + min_padding;
            hint.preferred = content.preferred.x() + padding;
        }
        let item = styles.item;
        let hint = item_hint(hint, item.width, item.min_width, item.size_policy_x);
        if let Some(entry) = self.entries.get_mut(&id) {
            let widths = &mut entry.widths_for_height;
            if widths.len() >= HEIGHT_HINT_COUNT {
                widths.remove(0);
                entry.evicted = true;
            }
            widths.push((height, hint));
        }
        if let Some(hook) = &mut self.on_size_hint {
            hook(id, kind);
        }
        Vec::new()
    }

    /// Calculates and stores the vertical size hint of a widget for the specified width.
    ///
    /// If other hints are needed first, nothing is done, and they are returned.
    fn calculate_height_hint(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        width: PhysicalPixels,
    ) -> Vec<Request> {
        if self.stored_height_hint(cx.styles, id, width).is_some() {
            return Vec::new();
        }
        let Some(styles) = layout_styles(cx.styles, id) else {
            return Vec::new();
        };
        let common = styles.common;
        let Some(entry) = self.entries.get(&id) else {
            return Vec::new();
        };
        let Some(width_hint) = entry.width else {
            return vec![Request::Width(id)];
        };
        let Some(grid) = &entry.grid else {
            return Vec::new();
        };
        let widths = match self.stored_width_hints(cx.styles, &grid.items) {
            Ok(widths) => widths,
            Err(missing) => return missing,
        };
        let items = &grid.items;
        let grid = Grid {
            style: common,
            placement: &grid.placement,
            max_item_border: grid.max_item_border,
            align_self: &grid.align_self,
        };
        let extents = grid.extents(Axis::X, width, &widths);
        let mut heights = Vec::with_capacity(items.len());
        let mut missing = Vec::new();
        for (item, extent) in items.iter().zip(extents) {
            match self.stored_height_hint(cx.styles, *item, extent.size) {
                Some(hint) => heights.push(hint),
                None => missing.push(Request::Height(*item, extent.size)),
            }
        }
        if !missing.is_empty() {
            return missing;
        }
        let mut hint = grid.hint(Axis::Y, &heights);
        // The content of a widget without children that fits into the width
        // doesn't have to adapt to it.
        let unrestricted = width_hint
            .content
            .filter(|content| content_width(common, width) >= content.preferred.x());
        let content = match unrestricted {
            Some(content) => Some(content),
            None => {
                match self.content_hint(cx, id, common, SizeHintKind::HeightForWidth(width), hint) {
                    Ok(content) => content,
                    Err(missing) => return missing,
                }
            }
        };
        if let Some(content) = content {
            let (min_padding, padding) = paddings(common, Axis::Y);
            hint.min = content.min.y() + min_padding;
            hint.preferred = content.preferred.y() + padding;
        }
        let item = styles.item;
        let content_preferred = hint.preferred;
        let hint = item_hint(hint, item.height, item.min_height, item.size_policy_y);
        if let Some(entry) = self.entries.get_mut(&id) {
            let heights = &mut entry.heights;
            if heights.len() >= HEIGHT_HINT_COUNT {
                heights.remove(0);
                entry.evicted = true;
            }
            heights.push(HeightHint {
                width,
                hint,
                content_preferred,
            });
        }
        if let Some(hook) = &mut self.on_size_hint {
            hook(id, SizeHintKind::HeightForWidth(width));
        }
        Vec::new()
    }

    /// Calculates and stores the requested hint and all the hints it depends on.
    fn ensure_hint(&mut self, cx: &mut LayoutContext<'_>, request: Request) {
        // A hint depends on the hints of the widgets that the widget contains.
        // The requests are kept in a stack, so the depth of the tree
        // is not limited by the size of the call stack.
        let mut stack = vec![request];
        while let Some(request) = stack.last().copied() {
            let missing = match request {
                Request::Width(id) => self.calculate_width_hint(cx, id),
                Request::Height(id, width) => self.calculate_height_hint(cx, id, width),
                Request::WidthForHeight(id, height) => {
                    self.calculate_width_for_height_hint(cx, id, height)
                }
            };
            if missing.is_empty() {
                stack.pop();
            } else {
                stack.extend(missing);
            }
        }
    }

    fn width_hint(&mut self, cx: &mut LayoutContext<'_>, id: WidgetId) -> AxisHint {
        self.ensure_hint(cx, Request::Width(id));
        self.stored_width_hint(cx.styles, id).unwrap_or_default()
    }

    fn height_hint(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        width: PhysicalPixels,
    ) -> AxisHint {
        self.ensure_hint(cx, Request::Height(id, width));
        self.stored_height_hint(cx.styles, id, width)
            .unwrap_or_default()
    }

    fn width_for_height_hint(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        height: PhysicalPixels,
    ) -> AxisHint {
        self.ensure_hint(cx, Request::WidthForHeight(id, height));
        self.stored_width_for_height_hint(cx.styles, id, height)
            .unwrap_or_default()
    }

    /// Returns the preferred size of a widget.
    fn preferred_size(&mut self, cx: &mut LayoutContext<'_>, id: WidgetId) -> Size {
        let width = self.width_hint(cx, id).preferred;
        let height = self.height_hint(cx, id, width).preferred;
        Size::new(width, height)
    }

    /// Requests the size hints of a widget to be calculated again.
    fn mark_hints_dirty(&mut self, id: WidgetId) {
        if let Some(entry) = self.entries.get_mut(&id) {
            self.queue.add_hints(id, entry);
        }
    }

    /// Requests a widget to arrange the widgets it contains again.
    fn mark_arrange_dirty(&mut self, id: WidgetId) {
        if let Some(entry) = self.entries.get_mut(&id) {
            self.queue.add_arrange(id, entry);
        }
    }

    /// Reports that the set of widgets that a widget contains, their cells
    /// or the style of the widget as a container could have changed.
    fn mark_items_dirty(&mut self, id: WidgetId) {
        if let Some(entry) = self.entries.get_mut(&id) {
            self.queue.add_hints(id, entry);
            self.queue.add_arrange(id, entry);
        }
    }

    /// Reports that a widget could have changed in a way that affects both the widget
    /// and the widget that contains it: it's shown or hidden, or its styles
    /// that the layout uses have changed.
    fn mark_structure_dirty(&mut self, tree: &Tree, id: WidgetId) {
        self.mark_items_dirty(id);
        let Some(node) = tree.get(id) else {
            return;
        };
        if !node.is_window() {
            if let Some(parent) = node.parent() {
                self.mark_items_dirty(parent);
            }
        }
    }

    /// Removes the geometry of a widget that is no longer in the layout.
    fn clear_geometry(&mut self, id: WidgetId) {
        if let Some(entry) = self.entries.get_mut(&id) {
            if entry.geometry.take().is_some() {
                self.geometry_changed = true;
            }
        }
    }

    /// Sets the geometry of a widget. If the widget has to arrange the widgets
    /// it contains again, it is added to the queue.
    fn set_geometry(
        &mut self,
        id: WidgetId,
        rect: Rect,
        visible_area: Rect,
        mouse_area: Option<Rect>,
    ) {
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        let geometry = Geometry {
            size: rect.size(),
            origin: rect.top_left(),
            clip: clip_rect(rect, visible_area),
            mouse_area,
        };
        let old_geometry = entry.geometry.replace(geometry);
        if old_geometry != Some(geometry) {
            self.geometry_changed = true;
        }
        // Nothing changes inside a widget that is only moved, as long as
        // the same part of it is shown.
        let is_same_inside = old_geometry.is_some_and(|old| {
            old.size == geometry.size && old.visible_area() == geometry.visible_area()
        });
        if !is_same_inside {
            self.queue.add_arrange(id, entry);
        }
    }

    /// Calculates the geometry of the widgets that the specified widget contains.
    /// The geometry of the widget itself must be calculated already.
    ///
    /// A widget without children is only told
    /// about its size (see `WidgetWithLayout::arrange`).
    fn arrange_items(&mut self, cx: &mut LayoutContext<'_>, id: WidgetId) {
        let Some(geometry) = self.geometry(id).copied() else {
            return;
        };
        if layout_styles(cx.styles, id).is_none() {
            return;
        }
        if let Some(hook) = &mut self.on_layout {
            hook(id);
        }
        let Some(mut items) = self.grid_arrangement(cx, id, geometry.size) else {
            return;
        };
        let visible_area = geometry.visible_area();
        if self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.has_layout_extension)
        {
            self.adjust_rects(cx, id, geometry.size, &mut items);
        }
        for item in items {
            let mouse_area = item.mouse_area.map(|area| clip_rect(area, visible_area));
            let visible_area = match item.clip {
                Some(clip) => clip_rect(clip, visible_area),
                None => visible_area,
            };
            self.set_geometry(item.id, item.rect, visible_area, mouse_area);
        }
    }

    /// Places the widgets that the widget `id` contains in its grid, as if the widget
    /// had the size `size`. The result doesn't include what the widget itself chooses
    /// (see `WidgetWithLayout::arrange`).
    ///
    /// The items are arranged in two passes: first with the widths that they have when
    /// nothing restricts them, and then with the widths that they have for the heights
    /// that they got in the first pass. Only an item whose width depends on its height
    /// can be different in the second pass
    /// (see `WidgetWithSizeHint::width_depends_on_height`).
    ///
    /// Returns `None` if the widget doesn't take part in the layout.
    fn grid_arrangement(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        size: Size,
    ) -> Option<Vec<ArrangedItem>> {
        let common = layout_styles(cx.styles, id)?.common;
        // The items are collected when the hint is calculated.
        self.ensure_hint(cx, Request::Width(id));
        let grid = self.entries.get(&id).and_then(|entry| entry.grid.as_ref());
        let grid = grid.map(Arc::clone)?;

        let widths: Vec<AxisHint> = grid
            .items
            .iter()
            .map(|item| self.width_hint(cx, *item))
            .collect();
        let solver = Grid {
            style: common,
            placement: &grid.placement,
            max_item_border: grid.max_item_border,
            align_self: &grid.align_self,
        };
        let mut horizontal = solver.extents(Axis::X, size.x(), &widths);
        let mut heights: Vec<AxisHint> = grid
            .items
            .iter()
            .zip(&horizontal)
            .map(|(item, extent)| self.height_hint(cx, *item, extent.size))
            .collect();
        let mut vertical = solver.extents(Axis::Y, size.y(), &heights);
        let is_second_pass_needed = grid
            .items
            .iter()
            .any(|item| self.depends_on_height(cx.styles, *item));
        if is_second_pass_needed {
            let restricted_widths: Vec<AxisHint> = grid
                .items
                .iter()
                .zip(&vertical)
                .map(|(item, extent)| self.width_for_height_hint(cx, *item, extent.size))
                .collect();
            if restricted_widths != widths {
                horizontal = solver.extents(Axis::X, size.x(), &restricted_widths);
                heights = grid
                    .items
                    .iter()
                    .zip(&horizontal)
                    .map(|(item, extent)| self.height_hint(cx, *item, extent.size))
                    .collect();
                vertical = solver.extents(Axis::Y, size.y(), &heights);
            }
        }
        let mut items: Vec<ArrangedItem> = grid
            .items
            .iter()
            .zip(rects(&horizontal, &vertical))
            .zip(widths.iter().zip(&heights))
            .map(|((item, rect), (width, height))| ArrangedItem {
                id: *item,
                rect,
                preferred_size: Size::new(width.preferred, height.preferred),
                expanding_x: width.expanding,
                expanding_y: height.expanding,
                clip: None,
                mouse_area: None,
            })
            .collect();
        items.extend(grid.empty.iter().map(|item| ArrangedItem {
            id: *item,
            rect: Rect::default(),
            preferred_size: Size::default(),
            expanding_x: false,
            expanding_y: false,
            clip: None,
            mouse_area: None,
        }));
        for item in &grid.absolute {
            let Some(styles) = layout_styles(cx.styles, *item) else {
                continue;
            };
            let width = self.width_hint(cx, *item);
            let height = self.height_hint(cx, *item, width.preferred);
            let size = Size::new(width.preferred, height.preferred);
            items.push(ArrangedItem {
                id: *item,
                rect: absolute_rect(styles.item.left, styles.item.top, size),
                preferred_size: size,
                expanding_x: width.expanding,
                expanding_y: height.expanding,
                clip: None,
                mouse_area: None,
            });
        }
        Some(items)
    }

    /// Calculates the geometry of a window.
    fn arrange_window(&mut self, cx: &mut LayoutContext<'_>, window: WidgetId) {
        if layout_styles(cx.styles, window).is_none() {
            self.clear_geometry(window);
            return;
        }
        let requested_size = self
            .entries
            .get(&window)
            .and_then(|entry| entry.requested_size);
        let size = match requested_size {
            Some(size) => size,
            None => self.preferred_size(cx, window),
        };
        let rect = Rect::from_pos_size(Point::default(), size);
        // The window arranges the widgets it contains right after this,
        // so it's not added to the queue.
        if let Some(entry) = self.entries.get_mut(&window) {
            let geometry = Geometry {
                size,
                origin: Point::default(),
                clip: clip_rect(rect, rect),
                mouse_area: None,
            };
            if entry.geometry.replace(geometry) != Some(geometry) {
                self.geometry_changed = true;
            }
        }
    }

    /// Removes everything that the layout has calculated if `invalidate`
    /// has been called.
    fn apply_invalidation(&mut self, tree: &Tree) {
        if !mem::take(&mut self.queue.invalid) {
            return;
        }
        self.queue.hints.clear();
        self.queue.arrange.clear();
        // The geometry of a widget that leaves the layout is not calculated again.
        self.geometry_changed = true;
        for entry in self.entries.values_mut() {
            *entry = LayoutEntry {
                has_size_hint_extension: entry.has_size_hint_extension,
                has_layout_extension: entry.has_layout_extension,
                requested_size: entry.requested_size,
                ..LayoutEntry::default()
            };
        }
        for window in tree.windows() {
            self.mark_arrange_dirty(window);
        }
    }

    /// Calculates the size hints of a widget from the queue again. If they have
    /// changed, the widget that contains it is added to the queue.
    fn refresh_hints(&mut self, cx: &mut LayoutContext<'_>, id: WidgetId) {
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        entry.hints_queued = false;
        let old_width = entry.width.take();
        let old_heights = mem::take(&mut entry.heights);
        let old_widths_for_height = mem::take(&mut entry.widths_for_height);
        let evicted = mem::take(&mut entry.evicted);
        // The set of the items or their cells could have changed. That's also the case
        // if the hints of an item have changed: an empty item is not in the grid.
        entry.grid = None;
        let Some(old_width) = old_width else {
            // The hints have not been calculated, so nothing depends on them.
            return;
        };
        if layout_styles(cx.styles, id).is_none() {
            return;
        }
        // The hints for the same widths and heights as before will most likely be needed
        // again. A hint that was removed could have been used and could be different now.
        let width = self.width_hint(cx, id);
        let depends_on_height = self.depends_on_height(cx.styles, id);
        let mut is_changed =
            evicted || width != old_width.hint || depends_on_height != old_width.depends_on_height;
        for old in old_heights {
            if self.height_hint(cx, id, old.width) != old.hint {
                is_changed = true;
            }
            // The height that the content prefers decides which heights restrict
            // the widget, even if the style replaces it in the hint.
            let content_preferred = self
                .stored_height(id, old.width)
                .map(|hint| hint.content_preferred);
            if depends_on_height && content_preferred != Some(old.content_preferred) {
                is_changed = true;
            }
        }
        // A hint for a height that was not stored was the same as the horizontal hint.
        // It can only be different now if something that is checked above has changed.
        for (height, old_hint) in old_widths_for_height {
            if self.width_for_height_hint(cx, id, height) != old_hint {
                is_changed = true;
            }
        }
        if !is_changed {
            return;
        }
        let Some(node) = cx.tree.get(id) else {
            return;
        };
        if node.is_window() {
            // The preferred size of the window could have changed.
            self.mark_arrange_dirty(id);
        } else if let Some(parent) = node.parent() {
            self.mark_hints_dirty(parent);
            self.mark_arrange_dirty(parent);
        }
    }

    /// Brings the stored size hints of all widgets up to date.
    fn update_hints(&mut self, cx: &mut LayoutContext<'_>) {
        self.apply_invalidation(cx.tree);
        // A widget is processed before its ancestors: their hints depend on it.
        let mut heap = BinaryHeap::new();
        loop {
            for id in mem::take(&mut self.queue.hints) {
                if let Some(node) = cx.tree.get(id) {
                    heap.push((node.depth(), id));
                }
            }
            let Some((_, id)) = heap.pop() else {
                break;
            };
            self.refresh_hints(cx, id);
        }
    }

    /// See `Ui::update_layout`.
    pub(super) fn update(&mut self, cx: &mut LayoutContext<'_>) {
        self.update_hints(cx);
        // A widget is processed after its ancestors: its geometry depends on them.
        let mut heap = BinaryHeap::new();
        loop {
            for id in mem::take(&mut self.queue.arrange) {
                if let Some(node) = cx.tree.get(id) {
                    heap.push(Reverse((node.depth(), id)));
                }
            }
            let Some(Reverse((_, id))) = heap.pop() else {
                break;
            };
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            entry.arrange_queued = false;
            if cx.tree.is_window(id) {
                self.arrange_window(cx, id);
            }
            self.arrange_items(cx, id);
        }
    }

    /// See `Ui::invalidate_layout`.
    #[cfg(test)]
    pub(super) fn invalidate(&mut self) {
        self.queue.invalid = true;
    }

    /// See `Ui::set_window_size`.
    pub(super) fn set_window_size(
        &mut self,
        tree: &Tree,
        id: WidgetId,
        size: Option<Size>,
    ) -> anyhow::Result<()> {
        if !tree.node(id)?.is_window() {
            bail!("widget {id} is not a Window");
        }
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.requested_size = size;
            self.queue.add_arrange(id, entry);
        }
        Ok(())
    }

    /// Returns whether the size or the position of a widget has changed, or a widget
    /// has joined or left the layout, since the previous call.
    pub(super) fn take_geometry_changed(&mut self) -> bool {
        mem::take(&mut self.geometry_changed)
    }

    /// Returns the size and the position of the widget calculated by `update`.
    ///
    /// Returns `None` if there is no such widget or it's not in the layout
    /// (see `Ui::geometry`).
    pub(super) fn geometry(&self, id: WidgetId) -> Option<&Geometry> {
        self.entries.get(&id)?.geometry.as_ref()
    }

    /// Returns the position and the size of the widget in the coordinates of its window.
    ///
    /// Returns `None` if there is no such widget or it's not in the layout
    /// (see `Ui::geometry`).
    pub(super) fn rect_in_window(&self, tree: &Tree, id: WidgetId) -> Option<Rect> {
        let geometry = self.geometry(id)?;
        let mut origin = geometry.origin;
        let mut node = tree.get(id)?;
        while !node.is_window() {
            let Some(parent) = node.parent().and_then(|parent| tree.get(parent)) else {
                break;
            };
            node = parent;
            if let Some(geometry) = self.geometry(node.id()) {
                origin = origin + geometry.origin;
            }
        }
        Some(Rect::from_pos_size(origin, geometry.size))
    }

    /// See `Ui::size_hint`.
    pub(super) fn size_hint(
        &mut self,
        cx: &mut LayoutContext<'_>,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<SizeHints> {
        cx.tree.node(id)?;
        if layout_styles(cx.styles, id).is_none() {
            bail!("widget {id} doesn't take part in the layout");
        }
        self.update_hints(cx);
        let horizontal = self.width_hint(cx, id);
        let width = width.unwrap_or(horizontal.preferred);
        let vertical = self.height_hint(cx, id, width);
        Ok(SizeHints {
            min: Size::new(horizontal.min, vertical.min),
            preferred: Size::new(horizontal.preferred, vertical.preferred),
            expanding_x: horizontal.expanding,
            expanding_y: vertical.expanding,
        })
    }

    /// See `Ui::layout_dump`.
    #[cfg(test)]
    pub(super) fn dump(&self, tree: &Tree) -> String {
        let mut output = String::new();
        // Contains widgets with the paths of their parents.
        let mut stack = vec![(tree.root(), KeyPath::root())];
        while let Some((id, mut path)) = stack.pop() {
            let Some(node) = tree.get(id) else {
                continue;
            };
            if let Some(key) = node.key() {
                path.push(key.clone());
            }
            if let Some(geometry) = self.geometry(id) {
                let rect = geometry.rect();
                // Writing to a `String` cannot fail.
                let _ = write!(output, "{path} {}", format_rect(rect));
                if geometry.clip.is_empty() {
                    let _ = write!(output, " (not shown)");
                } else if geometry.clip != rect {
                    let _ = write!(output, " (shown: {})", format_rect(geometry.clip));
                }
                let _ = writeln!(output);
            }
            for child in node.children().values().rev() {
                stack.push((*child, path.clone()));
            }
        }
        output
    }
}
