//! Distribution of the available space along one axis of a grid.

use {
    crate::types::PhysicalPixels,
    std::{
        cmp::{max, min},
        iter,
    },
};

#[cfg(test)]
mod tests;

/// Size hints of a track of a grid (a row or a column) along the axis of the grid
/// that is being solved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrackHint {
    /// The size that the track is never made smaller than.
    pub min: PhysicalPixels,
    /// The size that the track has when there is enough space.
    /// A value smaller than `min` is treated as `min`.
    pub preferred: PhysicalPixels,
    /// Whether the track takes the space that remains when all tracks
    /// have their preferred sizes.
    pub expanding: bool,
}

/// Space around and between the tracks along one axis.
///
/// Each value has a preferred variant and a minimal variant. A preferred value
/// that is smaller than the minimal one is treated as the minimal one.
/// Gaps can be negative: then adjacent tracks overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct AxisOptions {
    /// Space before the first track.
    pub padding_start: PhysicalPixels,
    /// Space after the last track.
    pub padding_end: PhysicalPixels,
    pub min_padding_start: PhysicalPixels,
    pub min_padding_end: PhysicalPixels,
    /// Space between adjacent tracks.
    pub gap: PhysicalPixels,
    pub min_gap: PhysicalPixels,
}

/// Result of `solve_axis`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AxisSolution {
    pub padding_start: PhysicalPixels,
    pub padding_end: PhysicalPixels,
    /// Sizes of the tracks.
    pub sizes: Vec<PhysicalPixels>,
    /// Gaps between adjacent tracks: one less than the number of tracks.
    /// The gaps can differ from each other by one pixel when the space is limited.
    pub gaps: Vec<PhysicalPixels>,
}

impl AxisSolution {
    /// Total space taken by the paddings, the tracks and the gaps.
    ///
    /// It is smaller than the available space if the space is larger than needed and
    /// there are no expanding tracks. It is larger than the available space if the tracks
    /// don't fit even with their minimal sizes.
    pub(super) fn used(&self) -> PhysicalPixels {
        self.padding_start
            + self.padding_end
            + self.sizes.iter().sum::<PhysicalPixels>()
            + self.gaps.iter().sum::<PhysicalPixels>()
    }
}

fn to_i64(value: PhysicalPixels) -> i64 {
    i64::from(value.to_i32())
}

/// `value` must fit into `i32`. It always does, because results are limited by the inputs.
fn from_i64(value: i64) -> PhysicalPixels {
    PhysicalPixels::from_i32(value as i32)
}

/// Rounds `numerator / denominator` to the nearest integer. Both must not be negative,
/// and `denominator` must not be zero.
fn div_round(numerator: i64, denominator: i64) -> i64 {
    (2 * numerator + denominator) / (2 * denominator)
}

/// Splits `total` into `count` parts that differ by at most one pixel.
/// A negative `total` is treated as zero.
pub(super) fn fair_split(count: usize, total: PhysicalPixels) -> Vec<PhysicalPixels> {
    let total = max(to_i64(total), 0);
    let count = count as i64;
    let mut previous = 0;
    (1..=count)
        .map(|index| {
            // Rounding the position of the end of each part instead of its size
            // makes the sum exact.
            let end = div_round(total * index, count);
            let part = end - previous;
            previous = end;
            from_i64(part)
        })
        .collect()
}

/// Chooses a size between `low` and `high` for each segment, so that the sizes add up
/// to `total`. All segments are at the same relative position between their `low`
/// and `high`, as far as whole pixels allow. Because of that rounding, a larger `total`
/// can make a segment one pixel smaller, but not more than that.
///
/// `low` and `high` must have the same length, and each `high` must not be smaller than
/// the corresponding `low`. If `total` is smaller than the sum of `low` or larger
/// than the sum of `high`, the nearest of these sums is used instead.
fn scale_segments(
    low: &[PhysicalPixels],
    high: &[PhysicalPixels],
    total: PhysicalPixels,
) -> Vec<PhysicalPixels> {
    debug_assert_eq!(low.len(), high.len());
    let ranges: Vec<i64> = iter::zip(low, high)
        .map(|(low, high)| max(to_i64(*high) - to_i64(*low), 0))
        .collect();
    let low_total: i64 = low.iter().copied().map(to_i64).sum();
    let range_total: i64 = ranges.iter().sum();
    if range_total == 0 {
        return low.to_vec();
    }
    let extra = (to_i64(total) - low_total).clamp(0, range_total);

    let mut range_end = 0;
    let mut previous = 0;
    iter::zip(low, ranges)
        .map(|(low, range)| {
            // Rounding the position of the end of each segment instead of its size
            // makes the sum exact. The share of a segment is never larger
            // than its range, and it is zero if the range is zero.
            range_end += range;
            let end = div_round(extra * range_end, range_total);
            let share = end - previous;
            previous = end;
            from_i64(to_i64(*low) + share)
        })
        .collect()
}

/// Returns the total space that the paddings, the tracks and the gaps take with
/// their minimal sizes and with their preferred sizes.
pub(crate) fn axis_totals(
    tracks: &[TrackHint],
    options: &AxisOptions,
) -> (PhysicalPixels, PhysicalPixels) {
    let gap_count = tracks.len().saturating_sub(1) as i32;
    let min_total = options.min_padding_start
        + options.min_padding_end
        + options.min_gap * gap_count
        + tracks.iter().map(|track| track.min).sum::<PhysicalPixels>();
    let preferred_total = max(options.padding_start, options.min_padding_start)
        + max(options.padding_end, options.min_padding_end)
        + max(options.gap, options.min_gap) * gap_count
        + tracks
            .iter()
            .map(|track| max(track.preferred, track.min))
            .sum::<PhysicalPixels>();
    (min_total, preferred_total)
}

/// Distributes `total` space between the tracks, the paddings and the gaps.
///
/// - If there is more space than needed for the preferred sizes, the paddings,
///   the gaps and the tracks have their preferred sizes, and the remaining space
///   is split between the expanding tracks. If there are none, it's not used.
/// - If there is less space than that, but enough for the minimal sizes,
///   everything is scaled between its minimal and preferred size.
/// - If there is not enough space for the minimal sizes, the tracks have their
///   minimal sizes, and the paddings and the gaps are scaled between zero and their
///   minimal sizes. A negative gap is not changed.
/// - If the minimal sizes of the tracks alone don't fit, the paddings and the gaps
///   are zero, and the tracks take more space than available.
pub(super) fn solve_axis(
    tracks: &[TrackHint],
    total: PhysicalPixels,
    options: &AxisOptions,
) -> AxisSolution {
    let gap_count = tracks.len().saturating_sub(1);
    // Paddings and gaps. A preferred value is at least the minimal one,
    // and a value is only reduced towards zero if it is positive.
    let spacing_min: Vec<PhysicalPixels> = [options.min_padding_start, options.min_padding_end]
        .into_iter()
        .chain(iter::repeat_n(options.min_gap, gap_count))
        .collect();
    let spacing_preferred: Vec<PhysicalPixels> = [options.padding_start, options.padding_end]
        .into_iter()
        .chain(iter::repeat_n(options.gap, gap_count))
        .zip(&spacing_min)
        .map(|(preferred, min)| max(preferred, *min))
        .collect();
    let spacing_zero: Vec<PhysicalPixels> = spacing_min
        .iter()
        .map(|value| min(*value, PhysicalPixels::ZERO))
        .collect();
    let sizes_min: Vec<PhysicalPixels> = tracks.iter().map(|track| track.min).collect();
    let sizes_preferred: Vec<PhysicalPixels> = tracks
        .iter()
        .map(|track| max(track.preferred, track.min))
        .collect();

    let sum = |values: &[PhysicalPixels]| values.iter().sum::<PhysicalPixels>();
    let (min_total, preferred_total) = axis_totals(tracks, options);

    let (spacing, sizes) = if total >= preferred_total {
        let mut sizes = sizes_preferred;
        let expanding_count = tracks.iter().filter(|track| track.expanding).count();
        let mut extras = fair_split(expanding_count, total - preferred_total).into_iter();
        for (size, track) in iter::zip(&mut sizes, tracks) {
            if track.expanding {
                *size += extras.next().unwrap_or_default();
            }
        }
        (spacing_preferred, sizes)
    } else if total >= min_total {
        let low: Vec<PhysicalPixels> = spacing_min.iter().chain(&sizes_min).copied().collect();
        let high: Vec<PhysicalPixels> = spacing_preferred
            .iter()
            .chain(&sizes_preferred)
            .copied()
            .collect();
        let mut spacing = scale_segments(&low, &high, total);
        let sizes = spacing.split_off(spacing_min.len());
        (spacing, sizes)
    } else {
        let available = total - sum(&sizes_min);
        let spacing = scale_segments(&spacing_zero, &spacing_min, available);
        (spacing, sizes_min)
    };

    AxisSolution {
        padding_start: spacing[0],
        padding_end: spacing[1],
        sizes,
        gaps: spacing[2..].to_vec(),
    }
}
