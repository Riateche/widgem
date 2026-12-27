//! Placement of items in the cells of a grid.

use {
    crate::style::{computed::GridPlacement, values::GridAutoFlow},
    std::ops::Range,
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Cells of a grid that are occupied by an item: ranges of indices of columns and rows,
/// starting from zero. The ranges are never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cell {
    pub columns: Range<usize>,
    pub rows: Range<usize>,
}

/// Result of `place_items`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Placement {
    /// Cells of each item, in the order of the items.
    pub cells: Vec<Cell>,
    pub column_count: usize,
    pub row_count: usize,
}

/// Position of an item with an explicit position on the main axis,
/// before unused tracks are removed.
#[derive(Debug, Clone)]
struct Slot {
    main: Range<usize>,
    cross: Range<usize>,
}

/// Position of an item as it is specified. `main` is the axis along which
/// the items without an explicit position are placed.
#[derive(Debug, Clone)]
struct Specified {
    main: Option<Range<usize>>,
    cross: Range<usize>,
}

fn overlaps(first: &Range<usize>, second: &Range<usize>) -> bool {
    first.start < second.end && second.start < first.end
}

/// Returns the line as an index starting from zero, or `None` if it's not usable.
fn valid_line(line: Option<i32>) -> Option<usize> {
    let line = line?;
    if line >= 1 {
        Some(line as usize - 1)
    } else {
        warn!("ignored grid line {line}: lines are numbered from 1");
        None
    }
}

/// Converts the lines where an item starts and ends on one axis to a range of tracks.
/// Returns `None` if the position on this axis is not specified.
fn resolve_lines(start: Option<i32>, end: Option<i32>) -> Option<Range<usize>> {
    match (valid_line(start), valid_line(end)) {
        (Some(start), Some(end)) => {
            if end > start {
                Some(start..end)
            } else {
                warn!(
                    "ignored grid end line {}: it must be after the start line {}",
                    end + 1,
                    start + 1
                );
                Some(start..start + 1)
            }
        }
        (Some(start), None) => Some(start..start + 1),
        (None, Some(end)) => {
            // The item occupies the track before the end line.
            if end >= 1 {
                Some(end - 1..end)
            } else {
                warn!("ignored grid end line 1: there is no track before it");
                None
            }
        }
        (None, None) => None,
    }
}

/// Removes the tracks of one axis that are not needed, and returns the new ranges
/// together with the number of the remaining tracks.
///
/// Only the lines where some item starts or ends are kept. The space between
/// two adjacent kept lines becomes one track if an item occupies it,
/// and it is removed otherwise.
fn compress(ranges: &[Range<usize>]) -> (Vec<Range<usize>>, usize) {
    let mut lines: Vec<usize> = ranges
        .iter()
        .flat_map(|range| [range.start, range.end])
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let line_index = |line: usize| lines.partition_point(|other| *other < line);

    // For each line: the change of the number of items that occupy the space after it.
    let mut changes = vec![0_i32; lines.len()];
    for range in ranges {
        changes[line_index(range.start)] += 1;
        changes[line_index(range.end)] -= 1;
    }
    // For each line: the number of tracks before it.
    let mut tracks_before = Vec::with_capacity(lines.len());
    let mut track_count = 0;
    let mut item_count = 0;
    for change in changes {
        tracks_before.push(track_count);
        item_count += change;
        if item_count > 0 {
            track_count += 1;
        }
    }

    let new_ranges = ranges
        .iter()
        .map(|range| tracks_before[line_index(range.start)]..tracks_before[line_index(range.end)])
        .collect();
    (new_ranges, track_count)
}

/// Chooses the cells of the grid for each item.
///
/// Along the main axis of `flow` (rows for `GridAutoFlow::Row`, columns for
/// `GridAutoFlow::Column`), an item is placed as follows:
///
/// - An item with an explicit position on the main axis is placed there.
///   Such items can overlap each other.
/// - Other items are placed one after another, in their order. An item goes
///   to the first track where it doesn't overlap any item placed before it.
///   That is the track of the previous item if the item is further along
///   the other axis, and a later track otherwise.
///
/// On the other axis, an item without an explicit position is in the first track.
///
/// A position is explicit if the start line or the end line is specified.
/// An item with only a start line occupies one track; an item with only an end line
/// occupies the track before that line. Lines that are not positive and end lines
/// that are not after the start line are ignored with a warning.
///
/// Only the lines where some item starts or ends matter: tracks that are not
/// occupied by any item don't exist in the result, and an item that spans several
/// tracks that no other item separates occupies one track.
pub(crate) fn place_items(flow: GridAutoFlow, items: &[GridPlacement]) -> Placement {
    let specified: Vec<Specified> = items
        .iter()
        .map(|item| {
            let rows = resolve_lines(item.row_start, item.row_end);
            let columns = resolve_lines(item.column_start, item.column_end);
            let (main, cross) = match flow {
                GridAutoFlow::Row => (rows, columns),
                GridAutoFlow::Column => (columns, rows),
            };
            Specified {
                main,
                cross: cross.unwrap_or(0..1),
            }
        })
        .collect();
    let fixed: Vec<Slot> = specified
        .iter()
        .filter_map(|item| {
            Some(Slot {
                main: item.main.clone()?,
                cross: item.cross.clone(),
            })
        })
        .collect();

    // The main track where the next item is tried first.
    let mut main_cursor = 0;
    // The cross track where the previous item starts.
    let mut cross_cursor = 0;
    // Items placed in the track `main_cursor` by the loop below.
    let mut placed_in_track: Vec<Range<usize>> = Vec::new();
    let mut mains = Vec::with_capacity(items.len());
    let mut crosses = Vec::with_capacity(items.len());
    for Specified { main, cross } in specified {
        let main = if let Some(main) = main {
            main
        } else {
            if cross.start < cross_cursor {
                main_cursor += 1;
                placed_in_track.clear();
            }
            loop {
                let track = main_cursor..main_cursor + 1;
                let blocker = fixed
                    .iter()
                    .find(|slot| overlaps(&slot.main, &track) && overlaps(&slot.cross, &cross));
                if let Some(blocker) = blocker {
                    main_cursor = blocker.main.end;
                    placed_in_track.clear();
                } else if placed_in_track.iter().any(|other| overlaps(other, &cross)) {
                    main_cursor += 1;
                    placed_in_track.clear();
                } else {
                    break;
                }
            }
            cross_cursor = cross.start;
            placed_in_track.push(cross.clone());
            main_cursor..main_cursor + 1
        };
        mains.push(main);
        crosses.push(cross);
    }

    let (mains, main_count) = compress(&mains);
    let (crosses, cross_count) = compress(&crosses);
    let (rows, row_count, columns, column_count) = match flow {
        GridAutoFlow::Row => (mains, main_count, crosses, cross_count),
        GridAutoFlow::Column => (crosses, cross_count, mains, main_count),
    };
    Placement {
        cells: columns
            .into_iter()
            .zip(rows)
            .map(|(columns, rows)| Cell { columns, rows })
            .collect(),
        column_count,
        row_count,
    }
}
