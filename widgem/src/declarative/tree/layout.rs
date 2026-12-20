//! Layout of the widgets of a tree.
//!
//! Each `Window` is the root of a separate layout. A widget that can contain other
//! widgets arranges them in a grid (see `crate::declarative::layout`):
//!
//! - A widget that is not atomic contains the widget it renders.
//! - An atomic widget contains its children.
//! - A `WidgetVec` is replaced by its children.
//! - A hidden widget and a nested `Window` are not included.
//! - A widget with `position: absolute` is not in the grid: it's placed
//!   at its `left` and `top` with its preferred size.

use {
    super::{Successors, Tree, WidgetId},
    crate::{
        declarative::{
            key::KeyPath,
            layout::{
                align::{absolute_rect, clip_rect, rects},
                container::{Grid, item_hint},
                grid::{Placement, place_items},
                track::AxisHint,
            },
            style::{
                ContainerStyle, ItemStyle,
                computed::GridPlacement,
                values::{GridAutoFlow, Position},
            },
            system::System,
            widgets::WidgetVec,
        },
        types::{Axis, PhysicalPixels, Point, Rect, Size},
    },
    anyhow::{Context, bail},
    std::{cmp::Reverse, collections::BinaryHeap, fmt::Write, mem, sync::Arc},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Size and position of a widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub size: Size,
    /// Position of the top left corner of the widget relative to the top left corner
    /// of its parent: the closest ancestor that is not a `WidgetVec`.
    /// Zero for a `Window`.
    pub origin: Point,
    /// The part of the widget that is shown in the window, in the same coordinates
    /// as `origin`: what remains of the rect of the widget after it's cut off
    /// by all its ancestors. An empty rect at zero position if no part is shown.
    pub clip: Rect,
}

impl Geometry {
    /// Position and size of the widget in the coordinates of its parent.
    pub fn rect(&self) -> Rect {
        Rect::from_pos_size(self.origin, self.size)
    }

    /// The part of the widget that is shown in the window, in the coordinates
    /// of the widget. An empty rect at zero position if no part is shown.
    pub fn visible_area(&self) -> Rect {
        if self.clip.is_empty() {
            Rect::default()
        } else {
            self.clip.translate(-self.origin)
        }
    }
}

/// Size hints of a widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeHints {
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

/// Layout-related state of a widget.
#[derive(Debug, Default)]
pub(super) struct NodeLayout {
    /// The closest `Window` among the widget and its ancestors.
    /// It never changes: a widget cannot be moved to another parent.
    pub(super) window: Option<WidgetId>,
    /// Size of the window set by `Tree::set_window_size`. Only for a `Window`.
    requested_size: Option<Size>,
    /// Horizontal size hint.
    width: Option<WidthHint>,
    /// Vertical size hints for different widths. The oldest one is the first.
    heights: Vec<(PhysicalPixels, AxisHint)>,
    /// Whether a vertical size hint has been removed from `heights` to make room
    /// for another one. Hints of other widgets can depend on a removed hint.
    evicted: bool,
    /// Items of the widget. Only for a widget that can contain other widgets.
    grid: Option<GridItems>,
    /// Whether `grid` is out of date.
    grid_dirty: bool,
    /// Whether the widget is in `LayoutQueue::hints`.
    hints_queued: bool,
    /// Whether the widget is in `LayoutQueue::arrange`.
    arrange_queued: bool,
    geometry: Option<Geometry>,
}

impl NodeLayout {
    pub(super) fn new(window: Option<WidgetId>) -> Self {
        Self {
            window,
            ..Self::default()
        }
    }
}

/// Widgets whose layout may be out of date.
#[derive(Debug, Default)]
pub(super) struct LayoutQueue {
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
    /// `layout` is the state of that widget.
    pub(super) fn add_hints(&mut self, id: WidgetId, layout: &mut NodeLayout) {
        if !layout.hints_queued {
            layout.hints_queued = true;
            self.hints.push(id);
        }
    }

    /// Requests a widget to arrange the widgets it contains again.
    /// `layout` is the state of that widget.
    fn add_arrange(&mut self, id: WidgetId, layout: &mut NodeLayout) {
        if !layout.arrange_queued {
            layout.arrange_queued = true;
            self.arrange.push(id);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WidthHint {
    hint: AxisHint,
    /// Size of the content of the widget when nothing restricts it.
    /// Zero for a widget that can contain other widgets.
    content: Size,
}

/// Widgets that a widget contains, in the order of the layout.
#[derive(Debug)]
struct GridItems {
    /// Widgets in the grid.
    items: Vec<WidgetId>,
    /// Cells of `items`.
    placement: Placement,
    /// The largest width of the borders of `items`.
    max_item_border: PhysicalPixels,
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
}

/// Styles of a widget that the layout uses.
struct LayoutStyles {
    item: Arc<ItemStyle>,
    /// `None` if the widget cannot contain other widgets.
    container: Option<Arc<ContainerStyle>>,
}

fn format_rect(rect: Rect) -> String {
    format!(
        "{},{} {}x{}",
        rect.left().to_i32(),
        rect.top().to_i32(),
        rect.size_x().to_i32(),
        rect.size_y().to_i32()
    )
}

impl Tree {
    /// Returns the styles of a widget that takes part in the layout:
    /// it exists, its style is calculated, it's not hidden and it's not a `WidgetVec`.
    fn layout_styles(&self, id: WidgetId) -> Option<LayoutStyles> {
        let style = self.nodes.get(&id)?.style.as_ref()?;
        if style.inherited().is_hidden {
            return None;
        }
        Some(LayoutStyles {
            item: Arc::clone(style.item()?),
            container: style.container().cloned(),
        })
    }

    /// Collects the widgets that the specified widget contains.
    fn grid_items(&self, id: WidgetId, flow: GridAutoFlow) -> GridItems {
        let mut items = Vec::new();
        let mut absolute = Vec::new();
        let mut placements: Vec<GridPlacement> = Vec::new();
        let mut max_item_border = PhysicalPixels::ZERO;
        // Contains widgets in reverse order.
        let mut stack: Vec<WidgetId> = match self.nodes.get(&id).map(|node| &node.successors) {
            Some(Successors::Rendered(rendered)) => rendered.iter().copied().collect(),
            Some(Successors::Children(children)) => children.values().rev().copied().collect(),
            None => Vec::new(),
        };
        while let Some(child) = stack.pop() {
            let Some(node) = self.nodes.get(&child) else {
                continue;
            };
            if node.widget.is::<WidgetVec>() {
                stack.extend(node.children().values().rev());
                continue;
            }
            if node.layout.window == Some(child) {
                // A window is the root of its own layout.
                continue;
            }
            let Some(styles) = self.layout_styles(child) else {
                continue;
            };
            match styles.item.position {
                Position::Static => {
                    items.push(child);
                    placements.push(styles.item.grid);
                    if let Some(container) = &styles.container {
                        max_item_border = max_item_border.max(container.border.width);
                    }
                }
                Position::Absolute => absolute.push(child),
            }
        }
        GridItems {
            items,
            placement: place_items(flow, &placements),
            max_item_border,
            absolute,
        }
    }

    /// Returns the size of the content of a widget that cannot contain other widgets.
    fn content_size(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> Size {
        let Some(node) = self.nodes.get_mut(&id) else {
            return Size::default();
        };
        let Some(style) = node.style.as_ref().map(|style| style.inherited().clone()) else {
            return Size::default();
        };
        let Some(widget) = node.widget.as_widget_with_size_hint() else {
            return Size::default();
        };
        match widget.size_hint(system, &style, width) {
            Ok(size) => size,
            Err(error) => {
                warn!(%id, "failed to calculate size hint: {error:#}");
                Size::default()
            }
        }
    }

    /// Returns the stored horizontal size hint of a widget, or `None` if it has to be
    /// calculated. A widget that doesn't take part in the layout has an empty hint.
    fn stored_width_hint(&self, id: WidgetId) -> Option<AxisHint> {
        if self.layout_styles(id).is_none() {
            return Some(AxisHint::default());
        }
        let width = self.nodes.get(&id)?.layout.width?;
        Some(width.hint)
    }

    /// Returns the stored vertical size hint of a widget for the specified width,
    /// or `None` if it has to be calculated. A widget that doesn't take part
    /// in the layout has an empty hint.
    fn stored_height_hint(&self, id: WidgetId, width: PhysicalPixels) -> Option<AxisHint> {
        if self.layout_styles(id).is_none() {
            return Some(AxisHint::default());
        }
        let heights = &self.nodes.get(&id)?.layout.heights;
        heights
            .iter()
            .find(|(hint_width, _)| *hint_width == width)
            .map(|(_, hint)| *hint)
    }

    /// Calculates and stores the horizontal size hint of a widget.
    ///
    /// If hints of other widgets are needed first, nothing is done, and they are returned.
    fn calculate_width_hint(&mut self, system: &mut System, id: WidgetId) -> Vec<Request> {
        if self.stored_width_hint(id).is_some() {
            return Vec::new();
        }
        let Some(styles) = self.layout_styles(id) else {
            return Vec::new();
        };
        let (hint, content) = if let Some(container) = &styles.container {
            if self
                .nodes
                .get(&id)
                .is_some_and(|node| node.layout.grid.is_none())
            {
                let grid = self.grid_items(id, container.flow);
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.layout.grid = Some(grid);
                }
            }
            let Some(grid) = self
                .nodes
                .get(&id)
                .and_then(|node| node.layout.grid.as_ref())
            else {
                return Vec::new();
            };
            let mut widths = Vec::with_capacity(grid.items.len());
            let mut missing = Vec::new();
            for item in &grid.items {
                match self.stored_width_hint(*item) {
                    Some(hint) => widths.push(hint),
                    None => missing.push(Request::Width(*item)),
                }
            }
            if !missing.is_empty() {
                return missing;
            }
            let grid = Grid {
                style: container,
                placement: &grid.placement,
                max_item_border: grid.max_item_border,
            };
            (grid.hint(Axis::X, &widths), Size::default())
        } else {
            let content = self.content_size(system, id, None);
            let hint = AxisHint {
                min: content.x(),
                preferred: content.x(),
                expanding: false,
            };
            (hint, content)
        };
        let item = &styles.item;
        let hint = item_hint(hint, item.width, item.min_width, item.size_policy_x);
        if let Some(node) = self.nodes.get_mut(&id) {
            node.layout.width = Some(WidthHint { hint, content });
        }
        if let Some(hook) = &mut self.hooks.on_size_hint {
            hook(id, None);
        }
        Vec::new()
    }

    /// Calculates and stores the vertical size hint of a widget for the specified width.
    ///
    /// If other hints are needed first, nothing is done, and they are returned.
    fn calculate_height_hint(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: PhysicalPixels,
    ) -> Vec<Request> {
        if self.stored_height_hint(id, width).is_some() {
            return Vec::new();
        }
        let Some(styles) = self.layout_styles(id) else {
            return Vec::new();
        };
        let Some(node) = self.nodes.get(&id) else {
            return Vec::new();
        };
        let Some(width_hint) = node.layout.width else {
            return vec![Request::Width(id)];
        };
        let hint = if let Some(container) = &styles.container {
            let Some(grid) = &node.layout.grid else {
                return Vec::new();
            };
            let mut widths = Vec::with_capacity(grid.items.len());
            let mut missing = Vec::new();
            for item in &grid.items {
                match self.stored_width_hint(*item) {
                    Some(hint) => widths.push(hint),
                    None => missing.push(Request::Width(*item)),
                }
            }
            if !missing.is_empty() {
                return missing;
            }
            let items = &grid.items;
            let grid = Grid {
                style: container,
                placement: &grid.placement,
                max_item_border: grid.max_item_border,
            };
            let extents = grid.extents(Axis::X, width, &widths);
            let mut heights = Vec::with_capacity(items.len());
            for (item, extent) in items.iter().zip(extents) {
                match self.stored_height_hint(*item, extent.size) {
                    Some(hint) => heights.push(hint),
                    None => missing.push(Request::Height(*item, extent.size)),
                }
            }
            if !missing.is_empty() {
                return missing;
            }
            grid.hint(Axis::Y, &heights)
        } else {
            let content = width_hint.content;
            let height = if width >= content.x() {
                content.y()
            } else {
                // The content has to adapt to the width.
                self.content_size(system, id, Some(width)).y()
            };
            AxisHint {
                min: height,
                preferred: height,
                expanding: false,
            }
        };
        let item = &styles.item;
        let hint = item_hint(hint, item.height, item.min_height, item.size_policy_y);
        if let Some(node) = self.nodes.get_mut(&id) {
            let heights = &mut node.layout.heights;
            if heights.len() >= HEIGHT_HINT_COUNT {
                heights.remove(0);
                node.layout.evicted = true;
            }
            heights.push((width, hint));
        }
        if let Some(hook) = &mut self.hooks.on_size_hint {
            hook(id, Some(width));
        }
        Vec::new()
    }

    /// Calculates and stores the requested hint and all the hints it depends on.
    fn ensure_hint(&mut self, system: &mut System, request: Request) {
        // A hint depends on the hints of the widgets that the widget contains.
        // The requests are kept in a stack, so the depth of the tree
        // is not limited by the size of the call stack.
        let mut stack = vec![request];
        while let Some(request) = stack.last().copied() {
            let missing = match request {
                Request::Width(id) => self.calculate_width_hint(system, id),
                Request::Height(id, width) => self.calculate_height_hint(system, id, width),
            };
            if missing.is_empty() {
                stack.pop();
            } else {
                stack.extend(missing);
            }
        }
    }

    fn width_hint(&mut self, system: &mut System, id: WidgetId) -> AxisHint {
        self.ensure_hint(system, Request::Width(id));
        self.stored_width_hint(id).unwrap_or_default()
    }

    fn height_hint(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: PhysicalPixels,
    ) -> AxisHint {
        self.ensure_hint(system, Request::Height(id, width));
        self.stored_height_hint(id, width).unwrap_or_default()
    }

    /// Returns the preferred size of a widget.
    fn preferred_size(&mut self, system: &mut System, id: WidgetId) -> Size {
        let width = self.width_hint(system, id).preferred;
        let height = self.height_hint(system, id, width).preferred;
        Size::new(width, height)
    }

    /// Requests the size hints of a widget to be calculated again.
    pub(super) fn mark_hints_dirty(&mut self, id: WidgetId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            self.layout_queue.add_hints(id, &mut node.layout);
        }
    }

    /// Requests a widget to arrange the widgets it contains again.
    fn mark_arrange_dirty(&mut self, id: WidgetId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            self.layout_queue.add_arrange(id, &mut node.layout);
        }
    }

    /// Reports that the set of widgets that a widget contains, their cells
    /// or the style of the widget as a container could have changed.
    fn mark_items_dirty(&mut self, id: WidgetId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.layout.grid_dirty = true;
            self.layout_queue.add_hints(id, &mut node.layout);
            self.layout_queue.add_arrange(id, &mut node.layout);
        }
    }

    /// Reports that a widget could have changed in a way that affects both the widget
    /// and the widget that contains it: it's shown or hidden, or its styles
    /// that the layout uses have changed.
    pub(super) fn mark_layout_structure_dirty(&mut self, id: WidgetId) {
        self.mark_items_dirty(id);
        let is_window = self
            .nodes
            .get(&id)
            .is_some_and(|node| node.layout.window == Some(id));
        if !is_window {
            if let Some(parent) = self.layout_parent(id) {
                self.mark_items_dirty(parent);
            }
        }
    }

    /// Reports that a successor of `parent` is removed from the tree.
    pub(super) fn mark_successor_removed(&mut self, parent: WidgetId) {
        let is_widget_vec = self
            .nodes
            .get(&parent)
            .is_some_and(|node| node.widget.is::<WidgetVec>());
        let container = if is_widget_vec {
            self.layout_parent(parent)
        } else {
            Some(parent)
        };
        if let Some(container) = container {
            self.mark_items_dirty(container);
        }
    }

    /// Removes the geometry of a widget that is no longer in the layout.
    pub(super) fn clear_geometry(&mut self, id: WidgetId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.layout.geometry = None;
        }
    }

    /// Returns the widget that contains the specified widget in the layout:
    /// its closest ancestor that is not a `WidgetVec`.
    fn layout_parent(&self, id: WidgetId) -> Option<WidgetId> {
        let mut node = self.nodes.get(&id)?;
        loop {
            let parent = node.parent()?;
            node = self.nodes.get(&parent)?;
            if !node.widget.is::<WidgetVec>() {
                return Some(parent);
            }
        }
    }

    /// Sets the geometry of a widget. If the widget has to arrange the widgets
    /// it contains again, it is added to the queue.
    fn set_geometry(&mut self, id: WidgetId, rect: Rect, visible_area: Rect) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let geometry = Geometry {
            size: rect.size(),
            origin: rect.top_left(),
            clip: clip_rect(rect, visible_area),
        };
        let old_geometry = node.layout.geometry.replace(geometry);
        // Nothing changes inside a widget that is only moved, as long as
        // the same part of it is shown.
        let is_same_inside = old_geometry.is_some_and(|old| {
            old.size == geometry.size && old.visible_area() == geometry.visible_area()
        });
        if !is_same_inside {
            self.layout_queue.add_arrange(id, &mut node.layout);
        }
    }

    /// Calculates the geometry of the widgets that the specified widget contains.
    /// The geometry of the widget itself must be calculated already.
    fn arrange_items(&mut self, system: &mut System, id: WidgetId) {
        let Some(geometry) = self.nodes.get(&id).and_then(|node| node.layout.geometry) else {
            return;
        };
        let Some(container) = self.layout_styles(id).and_then(|styles| styles.container) else {
            return;
        };
        if let Some(hook) = &mut self.hooks.on_layout {
            hook(id);
        }
        // The items are collected when the hint is calculated.
        self.ensure_hint(system, Request::Width(id));
        let Some(grid) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.layout.grid.take())
        else {
            return;
        };
        let visible_area = geometry.visible_area();

        let widths: Vec<AxisHint> = grid
            .items
            .iter()
            .map(|item| self.width_hint(system, *item))
            .collect();
        let solver = Grid {
            style: &container,
            placement: &grid.placement,
            max_item_border: grid.max_item_border,
        };
        let horizontal = solver.extents(Axis::X, geometry.size.x(), &widths);
        let heights: Vec<AxisHint> = grid
            .items
            .iter()
            .zip(&horizontal)
            .map(|(item, extent)| self.height_hint(system, *item, extent.size))
            .collect();
        let vertical = solver.extents(Axis::Y, geometry.size.y(), &heights);
        for (item, rect) in grid.items.iter().zip(rects(&horizontal, &vertical)) {
            self.set_geometry(*item, rect, visible_area);
        }

        for item in &grid.absolute {
            let Some(styles) = self.layout_styles(*item) else {
                continue;
            };
            let size = self.preferred_size(system, *item);
            let rect = absolute_rect(styles.item.left, styles.item.top, size);
            self.set_geometry(*item, rect, visible_area);
        }

        if let Some(node) = self.nodes.get_mut(&id) {
            node.layout.grid = Some(grid);
        }
    }

    /// Calculates the geometry of a window.
    fn arrange_window(&mut self, system: &mut System, window: WidgetId) {
        if self.layout_styles(window).is_none() {
            self.clear_geometry(window);
            return;
        }
        let requested_size = self
            .nodes
            .get(&window)
            .and_then(|node| node.layout.requested_size);
        let size = match requested_size {
            Some(size) => size,
            None => self.preferred_size(system, window),
        };
        let rect = Rect::from_pos_size(Point::default(), size);
        // The window arranges the widgets it contains right after this,
        // so it's not added to the queue.
        if let Some(node) = self.nodes.get_mut(&window) {
            node.layout.geometry = Some(Geometry {
                size,
                origin: Point::default(),
                clip: clip_rect(rect, rect),
            });
        }
    }

    /// Removes everything that the layout has calculated if `invalidate_layout`
    /// has been called.
    fn apply_invalidation(&mut self) {
        if !mem::take(&mut self.layout_queue.invalid) {
            return;
        }
        self.layout_queue.hints.clear();
        self.layout_queue.arrange.clear();
        for node in self.nodes.values_mut() {
            let window = node.layout.window;
            let requested_size = node.layout.requested_size;
            node.layout = NodeLayout {
                requested_size,
                ..NodeLayout::new(window)
            };
        }
        let windows: Vec<WidgetId> = self.windows.iter().copied().collect();
        for window in windows {
            self.mark_arrange_dirty(window);
        }
    }

    /// Calculates the size hints of a widget from the queue again. If they have
    /// changed, the widget that contains it is added to the queue.
    fn refresh_hints(&mut self, system: &mut System, id: WidgetId) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let layout = &mut node.layout;
        layout.hints_queued = false;
        let old_width = layout.width.take();
        let old_heights = mem::take(&mut layout.heights);
        let evicted = mem::take(&mut layout.evicted);
        if mem::take(&mut layout.grid_dirty) {
            layout.grid = None;
        }
        let is_window = layout.window == Some(id);
        let Some(old_width) = old_width else {
            // The hints have not been calculated, so nothing depends on them.
            return;
        };
        if self.layout_styles(id).is_none() {
            return;
        }
        // The hints for the same widths as before will most likely be needed again.
        // A hint that was removed could have been used and could be different now.
        let mut is_changed = evicted || self.width_hint(system, id) != old_width.hint;
        for (width, old_hint) in old_heights {
            if self.height_hint(system, id, width) != old_hint {
                is_changed = true;
            }
        }
        if !is_changed {
            return;
        }
        if is_window {
            // The preferred size of the window could have changed.
            self.mark_arrange_dirty(id);
        } else if let Some(parent) = self.layout_parent(id) {
            self.mark_hints_dirty(parent);
            self.mark_arrange_dirty(parent);
        }
    }

    /// Brings the stored size hints of all widgets up to date.
    fn update_hints(&mut self, system: &mut System) {
        self.apply_invalidation();
        // A widget is processed before its ancestors: their hints depend on it.
        let mut heap = BinaryHeap::new();
        loop {
            for id in mem::take(&mut self.layout_queue.hints) {
                if let Some(node) = self.nodes.get(&id) {
                    heap.push((node.depth, id));
                }
            }
            let Some((_, id)) = heap.pop() else {
                break;
            };
            self.refresh_hints(system, id);
        }
    }

    /// Brings the sizes and the positions of all widgets up to date.
    ///
    /// Only what could have changed since the previous call is calculated:
    ///
    /// - The size hints of the widgets that were changed are calculated again.
    ///   The hints of a widget that contains them are calculated again only
    ///   if their hints have become different.
    /// - A widget arranges the widgets it contains again if their hints have become
    ///   different, if they were added, removed, shown or hidden, if their styles
    ///   that the layout uses were changed, or if its own size or the part of it
    ///   that is shown was changed.
    ///
    /// The layout depends on the styles, so the styles should be up to date
    /// (see `update_styles`). A widget whose style is not calculated yet
    /// is not included in the layout.
    pub fn update_layout(&mut self, system: &mut System) {
        self.update_hints(system);
        // A widget is processed after its ancestors: its geometry depends on them.
        let mut heap = BinaryHeap::new();
        loop {
            for id in mem::take(&mut self.layout_queue.arrange) {
                if let Some(node) = self.nodes.get(&id) {
                    heap.push(Reverse((node.depth, id)));
                }
            }
            let Some(Reverse((_, id))) = heap.pop() else {
                break;
            };
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            node.layout.arrange_queued = false;
            if node.layout.window == Some(id) {
                self.arrange_window(system, id);
            }
            self.arrange_items(system, id);
        }
    }

    /// Makes the next `update_layout` calculate everything again.
    ///
    /// This is needed after a change that the tree doesn't know about, e.g. when a font
    /// is added to the application.
    pub fn invalidate_layout(&mut self) {
        self.layout_queue.invalid = true;
    }

    /// Sets the size of a `Window`. The layout doesn't change it: if the size
    /// is too small, the content doesn't fit. `None` makes the window have its
    /// preferred size, like a window whose size has never been set.
    ///
    /// The widgets are arranged in the new size by the next `update_layout`.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub fn set_window_size(&mut self, id: WidgetId, size: Option<Size>) -> anyhow::Result<()> {
        let node = self.node_mut(id)?;
        if node.layout.window != Some(id) {
            bail!("widget {id} is not a Window");
        }
        node.layout.requested_size = size;
        self.mark_arrange_dirty(id);
        Ok(())
    }

    /// Returns all `Window` widgets of the tree, ordered by id.
    pub fn windows(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.windows.iter().copied()
    }

    /// Returns the window that contains the widget: the closest `Window` among
    /// the widget and its ancestors. A widget without such a window is not shown.
    pub fn window_of(&self, id: WidgetId) -> anyhow::Result<Option<WidgetId>> {
        Ok(self.node(id)?.layout.window)
    }

    /// Returns the size and the position of the widget calculated by `update_layout`.
    ///
    /// Returns `None` if the widget is not in the layout: it's not in a window,
    /// it's hidden, or it's a `WidgetVec`.
    pub fn geometry(&self, id: WidgetId) -> anyhow::Result<Option<&Geometry>> {
        Ok(self.node(id)?.layout.geometry.as_ref())
    }

    /// Returns the position and the size of the widget in the coordinates of its window.
    ///
    /// Returns `None` if the widget is not in the layout (see `geometry`).
    pub fn rect_in_window(&self, id: WidgetId) -> anyhow::Result<Option<Rect>> {
        let mut node = self.node(id)?;
        let Some(geometry) = node.layout.geometry else {
            return Ok(None);
        };
        let mut origin = geometry.origin;
        while node.layout.window != Some(node.id) {
            let Some(parent) = node.parent() else {
                break;
            };
            node = self.node(parent)?;
            // A `WidgetVec` has no geometry.
            if let Some(geometry) = &node.layout.geometry {
                origin = origin + geometry.origin;
            }
        }
        Ok(Some(Rect::from_pos_size(origin, geometry.size)))
    }

    /// Returns the size hints of the widget.
    ///
    /// If `width` is specified, the vertical hints are for a widget of that width.
    /// Otherwise, they are for a widget of the preferred width.
    ///
    /// The hints depend on the styles, so the styles should be up to date
    /// (see `update_styles`).
    ///
    /// Returns an error if there is no such widget or if it doesn't take part
    /// in the layout: its style is not calculated yet, it's hidden,
    /// or it's a `WidgetVec`.
    pub fn size_hint(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<SizeHints> {
        self.node(id)?;
        self.layout_styles(id)
            .with_context(|| format!("widget {id} doesn't take part in the layout"))?;
        self.update_hints(system);
        let horizontal = self.width_hint(system, id);
        let width = width.unwrap_or(horizontal.preferred);
        let vertical = self.height_hint(system, id, width);
        Ok(SizeHints {
            min: Size::new(horizontal.min, vertical.min),
            preferred: Size::new(horizontal.preferred, vertical.preferred),
            expanding_x: horizontal.expanding,
            expanding_y: vertical.expanding,
        })
    }

    /// Returns a text representation of the layout for debugging and tests.
    ///
    /// Contains one line for each widget that has a geometry, in the order of `dump`:
    /// the key path, the position in the parent and the size. If a part of the widget
    /// is cut off, the line also contains the part that is shown.
    pub fn layout_dump(&self) -> String {
        let mut output = String::new();
        // Contains widgets with the paths of their parents.
        let mut stack = vec![(self.root, KeyPath::root())];
        while let Some((id, mut path)) = stack.pop() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            if let Some((_, segment)) = &node.parent {
                path.push(segment.clone());
            }
            if let Some(geometry) = &node.layout.geometry {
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
            match &node.successors {
                Successors::Rendered(rendered) => {
                    if let Some(rendered) = rendered {
                        stack.push((*rendered, path));
                    }
                }
                Successors::Children(children) => {
                    for child in children.values().rev() {
                        stack.push((*child, path.clone()));
                    }
                }
            }
        }
        output
    }
}
