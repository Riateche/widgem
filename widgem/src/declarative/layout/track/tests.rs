use {super::*, crate::types::PpxSuffix};

fn fixed(min: i32, preferred: i32) -> AxisHint {
    AxisHint {
        min: min.ppx(),
        preferred: preferred.ppx(),
        expanding: false,
    }
}

fn expanding(min: i32, preferred: i32) -> AxisHint {
    AxisHint {
        min: min.ppx(),
        preferred: preferred.ppx(),
        expanding: true,
    }
}

fn item(tracks: Range<usize>, hint: AxisHint) -> TrackItem {
    TrackItem { tracks, hint }
}

/// Returns the minimal size, the preferred size and the `expanding` flag of each track.
fn hints(count: usize, items: &[TrackItem], min_gap: i32, gap: i32) -> Vec<(i32, i32, bool)> {
    track_hints(count, items, min_gap.ppx(), gap.ppx())
        .into_iter()
        .map(|track| {
            (
                track.min.to_i32(),
                track.preferred.to_i32(),
                track.expanding,
            )
        })
        .collect()
}

#[test]
fn no_tracks() {
    assert_eq!(hints(0, &[], 1, 2), []);
}

#[test]
fn track_is_as_large_as_its_largest_item() {
    let items = [
        item(0..1, fixed(5, 10)),
        item(0..1, fixed(8, 9)),
        item(2..3, fixed(1, 2)),
    ];
    assert_eq!(
        hints(3, &items, 1, 2),
        [(8, 10, false), (0, 0, false), (1, 2, false)]
    );
}

#[test]
fn track_with_expanding_item_is_expanding() {
    let items = [
        item(0..1, fixed(5, 10)),
        item(1..2, fixed(5, 10)),
        item(1..2, expanding(1, 2)),
    ];
    assert_eq!(hints(2, &items, 0, 0), [(5, 10, false), (5, 10, true)]);
}

#[test]
fn span_that_fits_changes_nothing() {
    let items = [
        item(0..1, fixed(10, 20)),
        item(1..2, fixed(10, 20)),
        // The tracks and the gap provide 25 and 45.
        item(0..2, fixed(25, 45)),
    ];
    assert_eq!(hints(2, &items, 5, 5), [(10, 20, false), (10, 20, false)]);
}

#[test]
fn missing_space_of_span_is_split_between_its_tracks() {
    let items = [
        item(0..1, fixed(10, 20)),
        item(2..3, fixed(7, 7)),
        // The tracks and the gap provide 11 and 25.
        item(0..2, fixed(31, 51)),
    ];
    assert_eq!(
        hints(3, &items, 1, 5),
        [(20, 33, false), (10, 13, false), (7, 7, false)]
    );
}

#[test]
fn missing_space_that_cannot_be_split_equally() {
    assert_eq!(
        hints(2, &[item(0..2, fixed(5, 5))], 0, 0),
        [(3, 3, false), (2, 2, false)]
    );
}

#[test]
fn negative_gap_makes_span_need_more_space() {
    // 6 + 6 - 2 = 10
    assert_eq!(
        hints(2, &[item(0..2, fixed(10, 10))], -2, -2),
        [(6, 6, false), (6, 6, false)]
    );
}

#[test]
fn preferred_gap_is_not_smaller_than_minimal_gap() {
    assert_eq!(
        hints(2, &[item(0..2, fixed(10, 10))], 4, 0),
        [(3, 3, false), (3, 3, false)]
    );
}

#[test]
fn shorter_spans_are_handled_first() {
    let items = [item(0..3, fixed(30, 30)), item(0..2, fixed(20, 20))];
    assert_eq!(
        hints(3, &items, 0, 0),
        [(13, 13, false), (14, 14, false), (3, 3, false)]
    );
}

#[test]
fn expanding_span_makes_its_tracks_expanding() {
    let items = [item(1..3, expanding(0, 0))];
    assert_eq!(
        hints(4, &items, 0, 0),
        [(0, 0, false), (0, 0, true), (0, 0, true), (0, 0, false)]
    );
}

#[test]
fn expanding_span_uses_existing_expanding_track() {
    let items = [item(0..3, expanding(0, 0)), item(1..2, expanding(0, 0))];
    assert_eq!(
        hints(3, &items, 0, 0),
        [(0, 0, false), (0, 0, true), (0, 0, false)]
    );
}

#[test]
fn preferred_size_of_track_is_not_smaller_than_minimal() {
    // The span adds 5 to the minimal size of each track,
    // but its preferred size already fits.
    let items = [item(0..1, fixed(0, 10)), item(0..2, fixed(10, 10))];
    assert_eq!(hints(2, &items, 0, 0), [(5, 10, false), (5, 5, false)]);
}
