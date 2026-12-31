//! Size hints and arrangement of the items of a container.

use {
    super::{
        align::{Extent, align_offset, place_in_cell, span_extent, track_extents},
        grid::Placement,
        solve::{AxisOptions, TrackHint, axis_totals, solve_axis},
        track::{AxisHint, TrackItem, track_hints},
    },
    crate::{
        style::{
            computed::CommonStyle,
            values::{Alignment, SizePolicy},
        },
        types::{Axis, PhysicalPixels, Rect, Size},
    },
    std::cmp::{max, min},
};

#[cfg(test)]
mod tests;

/// Returns the space around and between the tracks of a container along `axis`.
///
/// - The border of the container is added to the paddings, unless
///   `layout_ignores_border` is set.
/// - If `border_collapse` is set, the gaps are reduced by `max_item_border`:
///   the largest width of the borders of the items of the grid on the sides
///   that are across `axis` (see `Grid::max_item_border`). A gap can
///   become negative: then the borders of adjacent items overlap.
pub(crate) fn axis_options(
    style: &CommonStyle,
    axis: Axis,
    max_item_border: PhysicalPixels,
) -> AxisOptions {
    let width = &style.border.width;
    let (border_start, border_end) = if style.layout_ignores_border {
        (PhysicalPixels::ZERO, PhysicalPixels::ZERO)
    } else {
        match axis {
            Axis::X => (width.left, width.right),
            Axis::Y => (width.top, width.bottom),
        }
    };
    let collapse = if style.border_collapse {
        max_item_border
    } else {
        PhysicalPixels::ZERO
    };
    let (padding, min_padding) = (&style.padding, &style.min_padding);
    let (start, end, min_start, min_end, gap, min_gap) = match axis {
        Axis::X => (
            padding.left,
            padding.right,
            min_padding.left,
            min_padding.right,
            style.gap.column,
            style.min_gap.column,
        ),
        Axis::Y => (
            padding.top,
            padding.bottom,
            min_padding.top,
            min_padding.bottom,
            style.gap.row,
            style.min_gap.row,
        ),
    };
    AxisOptions {
        padding_start: start + border_start,
        padding_end: end + border_end,
        min_padding_start: min_start + border_start,
        min_padding_end: min_end + border_end,
        gap: gap - collapse,
        min_gap: min_gap - collapse,
    }
}

/// Returns the area of a container of the specified size that is inside its paddings
/// and its border (see `axis_options`), in the coordinates of the container.
///
/// The paddings are the ones that are used when there is enough space. If the container
/// is smaller than its paddings, the area is empty.
pub(crate) fn content_rect(style: &CommonStyle, size: Size) -> Rect {
    let horizontal = axis_options(style, Axis::X, PhysicalPixels::ZERO);
    let vertical = axis_options(style, Axis::Y, PhysicalPixels::ZERO);
    let left = min(horizontal.padding_start, size.x());
    let top = min(vertical.padding_start, size.y());
    let right = max(size.x() - horizontal.padding_end, left);
    let bottom = max(size.y() - vertical.padding_end, top);
    Rect::from_x1y1x2y2(left, top, right, bottom)
}

/// Applies the style of an item to its size hint along one axis.
///
/// - `size` (`width` or `height` of the item) replaces the preferred size.
/// - `min_size` (the same property for calculating the minimal size) replaces
///   the minimal size. Without it, the minimal size is not larger than
///   the preferred size.
/// - `policy` (`size-policy-x` or `size-policy-y`) replaces `expanding`.
pub(crate) fn item_hint(
    hint: AxisHint,
    size: Option<PhysicalPixels>,
    min_size: Option<PhysicalPixels>,
    policy: Option<SizePolicy>,
) -> AxisHint {
    let preferred = size.unwrap_or(hint.preferred);
    let min = min_size.unwrap_or(min(hint.min, preferred));
    let expanding = match policy {
        Some(SizePolicy::Fixed) => false,
        Some(SizePolicy::Expanding) => true,
        None => hint.expanding,
    };
    AxisHint {
        min,
        preferred: max(preferred, min),
        expanding,
    }
}

/// A container with items placed in its grid.
///
/// Sizes are calculated separately for each axis:
///
/// 1. `hint(Axis::X, widths)` is the width hint of the container.
/// 2. `extents(Axis::X, width, widths)` gives the widths of the items for a width
///    of the container.
/// 3. With the height hints of the items for these widths, `hint(Axis::Y, heights)`
///    is the height hint of the container for that width, and
///    `extents(Axis::Y, height, heights)` gives the heights of the items.
///
/// The width hint of an item can depend on its height. Then the items are arranged
/// twice: the steps 2 and 3 are repeated with the width hints that the items have
/// for the heights of the first pass. With the same hints, `hint(Axis::X, widths)`
/// is the width hint of the container for the height of the first pass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Grid<'a> {
    pub style: &'a CommonStyle,
    pub placement: &'a Placement,
    /// The largest widths of the borders of the items: of their left and right sides
    /// (`x`), which are between the columns, and of their top and bottom sides (`y`),
    /// which are between the rows. Only used if `border_collapse` is set.
    pub max_item_border: Size,
    /// Vertical positions of the items in their cells (`align-self`), in the order
    /// of the cells of the placement. An item without a value is at the start of its cell.
    pub align_self: &'a [Alignment],
}

impl Grid<'_> {
    /// The largest width of the borders of the items on the sides that are across `axis`.
    fn max_item_border(&self, axis: Axis) -> PhysicalPixels {
        match axis {
            Axis::X => self.max_item_border.x(),
            Axis::Y => self.max_item_border.y(),
        }
    }

    fn tracks(&self, axis: Axis, items: &[AxisHint], options: &AxisOptions) -> Vec<TrackHint> {
        debug_assert_eq!(items.len(), self.placement.cells.len());
        let count = match axis {
            Axis::X => self.placement.column_count,
            Axis::Y => self.placement.row_count,
        };
        let items: Vec<TrackItem> = self
            .placement
            .cells
            .iter()
            .zip(items)
            .map(|(cell, hint)| TrackItem {
                tracks: match axis {
                    Axis::X => cell.columns.clone(),
                    Axis::Y => cell.rows.clone(),
                },
                hint: *hint,
            })
            .collect();
        track_hints(count, &items, options.min_gap, options.gap)
    }

    /// Returns the size hint of the container along `axis`. `items` are the hints
    /// of the items along this axis, in the order of the cells of the placement.
    ///
    /// The container is expanding if any of its tracks is.
    pub(crate) fn hint(&self, axis: Axis, items: &[AxisHint]) -> AxisHint {
        let options = axis_options(self.style, axis, self.max_item_border(axis));
        let tracks = self.tracks(axis, items, &options);
        let (min, preferred) = axis_totals(&tracks, &options);
        AxisHint {
            min,
            preferred,
            expanding: tracks.iter().any(|track| track.expanding),
        }
    }

    /// Returns the positions and the sizes of the items along `axis` in a container
    /// that has the size `total` along this axis. `items` are the hints of the items
    /// along this axis, in the order of the cells of the placement.
    ///
    /// If the tracks don't take all the space, they are placed according to
    /// `text_align` (for `Axis::X`) or `vertical_align` (for `Axis::Y`).
    /// An item that doesn't take the whole height of its cell is placed in the cell
    /// according to `align_self`. Horizontally, it's at the start of the cell.
    pub(crate) fn extents(
        &self,
        axis: Axis,
        total: PhysicalPixels,
        items: &[AxisHint],
    ) -> Vec<Extent> {
        let options = axis_options(self.style, axis, self.max_item_border(axis));
        let tracks = self.tracks(axis, items, &options);
        let solution = solve_axis(&tracks, total, &options);
        let alignment = match axis {
            Axis::X => self.style.text_align,
            Axis::Y => self.style.vertical_align,
        };
        let offset = align_offset(alignment, total, solution.used());
        let track_extents = track_extents(&solution, offset);
        self.placement
            .cells
            .iter()
            .zip(items)
            .enumerate()
            .map(|(index, (cell, hint))| {
                let (tracks, alignment) = match axis {
                    Axis::X => (cell.columns.clone(), Alignment::Start),
                    Axis::Y => (
                        cell.rows.clone(),
                        self.align_self.get(index).copied().unwrap_or_default(),
                    ),
                };
                place_in_cell(
                    span_extent(&track_extents, tracks),
                    hint.preferred,
                    hint.expanding,
                    alignment,
                )
            })
            .collect()
    }
}
