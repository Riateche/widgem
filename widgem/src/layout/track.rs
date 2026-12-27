//! Size hints of the tracks of a grid.

use {
    super::solve::{TrackHint, fair_split},
    crate::types::PhysicalPixels,
    std::{cmp::max, ops::Range},
};

#[cfg(test)]
mod tests;

/// Size hint of an item or of a container along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AxisHint {
    /// The size that the layout doesn't go below.
    pub min: PhysicalPixels,
    /// The size that is used when there is enough space.
    pub preferred: PhysicalPixels,
    /// Whether extra space is taken when it's available.
    pub expanding: bool,
}

impl AxisHint {
    /// Whether no space is needed: the preferred size is zero, and extra space is not taken.
    pub fn is_empty(&self) -> bool {
        self.preferred <= PhysicalPixels::ZERO && !self.expanding
    }
}

/// An item of a grid along one axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TrackItem {
    /// Tracks that the item occupies. Must not be empty.
    pub tracks: Range<usize>,
    pub hint: AxisHint,
}

/// Makes the total of `value` over `tracks` plus the gaps between them
/// at least `target`, by adding the same amount to each track.
fn grow(
    tracks: &mut [TrackHint],
    gap: PhysicalPixels,
    target: PhysicalPixels,
    value: fn(&mut TrackHint) -> &mut PhysicalPixels,
) {
    let gaps = gap * (tracks.len().saturating_sub(1) as i32);
    let current = tracks
        .iter_mut()
        .map(|track| *value(track))
        .sum::<PhysicalPixels>()
        + gaps;
    if target > current {
        let extras = fair_split(tracks.len(), target - current);
        for (track, extra) in tracks.iter_mut().zip(extras) {
            *value(track) += extra;
        }
    }
}

/// Calculates the size hints of `count` tracks from the hints of the items.
///
/// - A track is as large as its largest item that occupies only this track.
/// - If an item that spans several tracks needs more space than these tracks
///   and the gaps between them provide, the missing space is split equally
///   between these tracks. Items that span fewer tracks are handled first.
/// - A track is expanding if it has an expanding item that occupies only this track.
///   An expanding item that spans several tracks makes all of them expanding,
///   unless one of them is expanding already.
///
/// `min_gap` and `gap` are the gaps between tracks for the minimal sizes and for
/// the preferred sizes. They can be negative.
pub(super) fn track_hints(
    count: usize,
    items: &[TrackItem],
    min_gap: PhysicalPixels,
    gap: PhysicalPixels,
) -> Vec<TrackHint> {
    let gap = max(gap, min_gap);
    let mut tracks = vec![
        TrackHint {
            min: PhysicalPixels::ZERO,
            preferred: PhysicalPixels::ZERO,
            expanding: false,
        };
        count
    ];
    let mut spanned = Vec::new();
    for item in items {
        debug_assert!(item.tracks.end <= count);
        match item.tracks.len() {
            0 => debug_assert!(false, "item without tracks"),
            1 => {
                let track = &mut tracks[item.tracks.start];
                track.min = max(track.min, item.hint.min);
                track.preferred = max(track.preferred, item.hint.preferred);
                track.expanding |= item.hint.expanding;
            }
            _ => spanned.push(item),
        }
    }
    spanned.sort_by_key(|item| item.tracks.len());
    for item in spanned {
        let tracks = &mut tracks[item.tracks.clone()];
        grow(tracks, min_gap, item.hint.min, |track| &mut track.min);
        grow(tracks, gap, item.hint.preferred, |track| {
            &mut track.preferred
        });
        if item.hint.expanding && !tracks.iter().any(|track| track.expanding) {
            for track in tracks {
                track.expanding = true;
            }
        }
    }
    for track in &mut tracks {
        track.preferred = max(track.preferred, track.min);
    }
    tracks
}
