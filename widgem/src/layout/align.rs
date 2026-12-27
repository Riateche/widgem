//! Positions of tracks and items.

use {
    super::solve::AxisSolution,
    crate::{
        style::values::Alignment,
        types::{PhysicalPixels, Point, Rect, Size},
    },
    std::{
        cmp::{max, min},
        ops::Range,
    },
};

#[cfg(test)]
mod tests;

/// Position and size along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Extent {
    pub start: PhysicalPixels,
    pub size: PhysicalPixels,
}

impl Extent {
    pub(super) fn end(&self) -> PhysicalPixels {
        self.start + self.size
    }
}

/// Returns the position of the content that takes `used` space
/// in the `available` space. Content that doesn't fit is at the start.
pub(super) fn align_offset(
    alignment: Alignment,
    available: PhysicalPixels,
    used: PhysicalPixels,
) -> PhysicalPixels {
    let free = max(available - used, PhysicalPixels::ZERO);
    match alignment {
        Alignment::Start => PhysicalPixels::ZERO,
        Alignment::Middle => free / 2,
        Alignment::End => free,
    }
}

/// Returns the position and the size of each track. `offset` is the position
/// of the start padding.
pub(super) fn track_extents(solution: &AxisSolution, offset: PhysicalPixels) -> Vec<Extent> {
    let mut start = offset + solution.padding_start;
    let mut gaps = solution.gaps.iter();
    solution
        .sizes
        .iter()
        .map(|size| {
            let extent = Extent { start, size: *size };
            start += *size + gaps.next().copied().unwrap_or_default();
            extent
        })
        .collect()
}

/// Returns the position and the size of a cell that occupies a range of tracks,
/// including the gaps between them. `tracks` must not be empty.
pub(super) fn span_extent(extents: &[Extent], tracks: Range<usize>) -> Extent {
    let start = extents[tracks.start].start;
    let end = extents[tracks.end - 1].end();
    Extent {
        start,
        // Tracks can overlap completely if the gap is negative.
        size: max(end - start, PhysicalPixels::ZERO),
    }
}

/// Returns the position and the size of an item in its cell: an expanding item
/// takes the whole cell, and another item is not larger than its preferred size
/// and is placed in the cell according to `alignment`.
pub(super) fn place_in_cell(
    cell: Extent,
    preferred: PhysicalPixels,
    expanding: bool,
    alignment: Alignment,
) -> Extent {
    if expanding {
        cell
    } else {
        let size = min(preferred, cell.size);
        Extent {
            start: cell.start + align_offset(alignment, cell.size, size),
            size,
        }
    }
}

/// Returns the part of `rect` that is inside `visible_area` (both are in the same
/// coordinates), or an empty rect at the origin if there is no such part.
pub(crate) fn clip_rect(rect: Rect, visible_area: Rect) -> Rect {
    let clip = rect.intersect(visible_area);
    if clip.is_empty() {
        Rect::default()
    } else {
        clip
    }
}

/// Returns the rect of an item that is not in the grid.
pub(crate) fn absolute_rect(left: PhysicalPixels, top: PhysicalPixels, preferred: Size) -> Rect {
    Rect::from_pos_size(Point::new(left, top), preferred)
}

/// Combines horizontal and vertical extents of items into rects.
pub(crate) fn rects(horizontal: &[Extent], vertical: &[Extent]) -> Vec<Rect> {
    debug_assert_eq!(horizontal.len(), vertical.len());
    horizontal
        .iter()
        .zip(vertical)
        .map(|(x, y)| Rect::from_xywh(x.start, y.start, x.size, y.size))
        .collect()
}
