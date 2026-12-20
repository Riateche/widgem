use {super::*, crate::types::PpxSuffix};

fn pixels(values: &[i32]) -> Vec<PhysicalPixels> {
    values.iter().map(|value| value.ppx()).collect()
}

fn values(pixels: &[PhysicalPixels]) -> Vec<i32> {
    pixels.iter().map(|value| value.to_i32()).collect()
}

fn fixed(min: i32, preferred: i32) -> TrackHint {
    TrackHint {
        min: min.ppx(),
        preferred: preferred.ppx(),
        expanding: false,
    }
}

fn expanding(min: i32, preferred: i32) -> TrackHint {
    TrackHint {
        min: min.ppx(),
        preferred: preferred.ppx(),
        expanding: true,
    }
}

/// Options with the same padding on both sides.
fn options(padding: i32, min_padding: i32, gap: i32, min_gap: i32) -> AxisOptions {
    AxisOptions {
        padding_start: padding.ppx(),
        padding_end: padding.ppx(),
        min_padding_start: min_padding.ppx(),
        min_padding_end: min_padding.ppx(),
        gap: gap.ppx(),
        min_gap: min_gap.ppx(),
    }
}

/// Result of `solve_axis` as numbers: paddings, sizes of tracks and gaps.
fn solve(
    tracks: &[TrackHint],
    total: i32,
    options: &AxisOptions,
) -> ((i32, i32), Vec<i32>, Vec<i32>) {
    let solution = solve_axis(tracks, total.ppx(), options);
    (
        (
            solution.padding_start.to_i32(),
            solution.padding_end.to_i32(),
        ),
        values(&solution.sizes),
        values(&solution.gaps),
    )
}

// fair_split

#[test]
fn fair_split_divides_evenly() {
    assert_eq!(values(&fair_split(3, 12.ppx())), [4, 4, 4]);
    assert_eq!(values(&fair_split(1, 7.ppx())), [7]);
    assert_eq!(values(&fair_split(4, 0.ppx())), [0, 0, 0, 0]);
}

#[test]
fn fair_split_spreads_the_remainder() {
    assert_eq!(values(&fair_split(3, 10.ppx())), [3, 4, 3]);
    assert_eq!(values(&fair_split(2, 5.ppx())), [3, 2]);
    assert_eq!(values(&fair_split(4, 2.ppx())), [1, 0, 1, 0]);
}

#[test]
fn fair_split_without_parts_is_empty() {
    assert_eq!(values(&fair_split(0, 10.ppx())), [0; 0]);
}

#[test]
fn fair_split_treats_negative_total_as_zero() {
    assert_eq!(values(&fair_split(2, (-5).ppx())), [0, 0]);
}

#[test]
fn fair_split_is_exact_and_even() {
    for count in 1..=7 {
        for total in 0..=50 {
            let parts = values(&fair_split(count, total.ppx()));
            assert_eq!(parts.len(), count);
            assert_eq!(parts.iter().sum::<i32>(), total, "{count} {total}");
            let smallest = *parts.iter().min().unwrap();
            let largest = *parts.iter().max().unwrap();
            assert!(smallest >= 0, "{count} {total}");
            assert!(largest - smallest <= 1, "{count} {total}");
        }
    }
}

// scale_segments

#[test]
fn scale_segments_reaches_both_ends() {
    let low = pixels(&[1, 5, 0]);
    let high = pixels(&[3, 5, 10]);
    assert_eq!(values(&scale_segments(&low, &high, 6.ppx())), [1, 5, 0]);
    assert_eq!(values(&scale_segments(&low, &high, 18.ppx())), [3, 5, 10]);
}

#[test]
fn scale_segments_keeps_the_same_relative_position() {
    let low = pixels(&[0, 10, 100]);
    let high = pixels(&[10, 30, 140]);
    // Half of each range.
    assert_eq!(
        values(&scale_segments(&low, &high, 145.ppx())),
        [5, 20, 120]
    );
    // A quarter of each range.
    assert_eq!(
        values(&scale_segments(&low, &high, 128.ppx())),
        [3, 15, 110]
    );
}

#[test]
fn scale_segments_spreads_the_remainder() {
    let low = pixels(&[0, 0]);
    let high = pixels(&[10, 10]);
    assert_eq!(values(&scale_segments(&low, &high, 5.ppx())), [3, 2]);
    assert_eq!(values(&scale_segments(&low, &high, 10.ppx())), [5, 5]);
}

#[test]
fn scale_segments_does_not_change_segment_without_range() {
    let low = pixels(&[4, 0, 7]);
    let high = pixels(&[4, 9, 7]);
    for total in 11..=20 {
        let sizes = values(&scale_segments(&low, &high, total.ppx()));
        assert_eq!(sizes, [4, total - 11, 7]);
    }
    // No segment has a range.
    let sizes = scale_segments(&pixels(&[4, 7]), &pixels(&[4, 7]), 100.ppx());
    assert_eq!(values(&sizes), [4, 7]);
}

#[test]
fn scale_segments_limits_total() {
    let low = pixels(&[2, 3]);
    let high = pixels(&[4, 8]);
    assert_eq!(values(&scale_segments(&low, &high, 0.ppx())), [2, 3]);
    assert_eq!(values(&scale_segments(&low, &high, (-9).ppx())), [2, 3]);
    assert_eq!(values(&scale_segments(&low, &high, 100.ppx())), [4, 8]);
}

#[test]
fn scale_segments_supports_negative_values() {
    let low = pixels(&[-4, 0]);
    let high = pixels(&[-2, 2]);
    assert_eq!(values(&scale_segments(&low, &high, (-4).ppx())), [-4, 0]);
    assert_eq!(values(&scale_segments(&low, &high, (-2).ppx())), [-3, 1]);
    assert_eq!(values(&scale_segments(&low, &high, 0.ppx())), [-2, 2]);
}

#[test]
fn scale_segments_without_segments_is_empty() {
    assert_eq!(values(&scale_segments(&[], &[], 10.ppx())), [0; 0]);
}

#[test]
fn scale_segments_is_exact_and_stays_in_range() {
    let cases: [(&[i32], &[i32]); 4] = [
        (&[0, 0, 0], &[1, 1, 1]),
        (&[3, 0, 11, 7], &[3, 13, 12, 40]),
        (&[1, 2, 3, 4, 5], &[6, 8, 9, 11, 30]),
        (&[-5, 0, 2], &[-1, 7, 2]),
    ];
    for (low, high) in cases {
        let low_total: i32 = low.iter().sum();
        let high_total: i32 = high.iter().sum();
        let mut previous: Option<Vec<i32>> = None;
        for total in low_total..=high_total {
            let sizes = values(&scale_segments(&pixels(low), &pixels(high), total.ppx()));
            assert_eq!(sizes.iter().sum::<i32>(), total, "{low:?} {high:?} {total}");
            for index in 0..low.len() {
                assert!(
                    (low[index]..=high[index]).contains(&sizes[index]),
                    "{low:?} {high:?} {total} {sizes:?}"
                );
            }
            // Rounding can take a pixel from a segment when there is more space,
            // but not more than that.
            if let Some(previous) = previous {
                for index in 0..low.len() {
                    assert!(
                        sizes[index] >= previous[index] - 1,
                        "{low:?} {high:?} {total} {sizes:?}"
                    );
                }
            }
            previous = Some(sizes);
        }
    }
}

// solve_axis: enough space.

#[test]
fn preferred_sizes_are_used_when_they_fit_exactly() {
    let tracks = [fixed(5, 20), expanding(10, 30)];
    // 20 + 30 + two paddings of 4 + a gap of 6.
    assert_eq!(
        solve(&tracks, 64, &options(4, 1, 6, 2)),
        ((4, 4), vec![20, 30], vec![6])
    );
}

#[test]
fn extra_space_is_not_used_without_expanding_tracks() {
    let tracks = [fixed(5, 20), fixed(10, 30)];
    let options = options(4, 1, 6, 2);
    assert_eq!(
        solve(&tracks, 100, &options),
        ((4, 4), vec![20, 30], vec![6])
    );
    assert_eq!(solve_axis(&tracks, 100.ppx(), &options).used(), 64.ppx());
}

#[test]
fn extra_space_goes_to_expanding_tracks() {
    let tracks = [fixed(10, 20), expanding(10, 20), expanding(0, 5)];
    let options = options(1, 0, 2, 0);
    // The preferred sizes take 51.
    assert_eq!(
        solve(&tracks, 62, &options),
        ((1, 1), vec![20, 26, 10], vec![2, 2])
    );
    assert_eq!(solve_axis(&tracks, 62.ppx(), &options).used(), 62.ppx());
    assert_eq!(
        solve(&tracks, 51, &options),
        ((1, 1), vec![20, 20, 5], vec![2, 2])
    );
}

#[test]
fn single_expanding_track_takes_all_extra_space() {
    let tracks = [fixed(1, 2), expanding(3, 4), fixed(5, 6)];
    assert_eq!(
        solve(&tracks, 1000, &options(0, 0, 0, 0)),
        ((0, 0), vec![2, 992, 6], vec![0, 0])
    );
}

// solve_axis: less space than preferred.

#[test]
fn everything_shrinks_together_between_preferred_and_minimal_sizes() {
    let tracks = [fixed(10, 30), expanding(10, 30)];
    let options = options(10, 2, 10, 2);
    // The preferred sizes take 90, and the minimal sizes take 26.
    assert_eq!(
        solve(&tracks, 90, &options),
        ((10, 10), vec![30, 30], vec![10])
    );
    // Halfway.
    assert_eq!(
        solve(&tracks, 58, &options),
        ((6, 6), vec![20, 20], vec![6])
    );
    assert_eq!(
        solve(&tracks, 26, &options),
        ((2, 2), vec![10, 10], vec![2])
    );
}

#[test]
fn track_without_range_keeps_its_size() {
    let tracks = [fixed(20, 20), fixed(0, 40)];
    let options = options(0, 0, 0, 0);
    assert_eq!(
        solve(&tracks, 50, &options),
        ((0, 0), vec![20, 30], vec![0])
    );
    assert_eq!(solve(&tracks, 20, &options), ((0, 0), vec![20, 0], vec![0]));
}

// solve_axis: less space than minimal.

#[test]
fn paddings_and_gaps_shrink_to_zero_below_minimal_sizes() {
    let tracks = [fixed(10, 30), expanding(10, 30)];
    let options = options(10, 2, 10, 2);
    // The minimal sizes take 26; the tracks alone take 20.
    assert_eq!(
        solve(&tracks, 23, &options),
        ((1, 1), vec![10, 10], vec![1])
    );
    assert_eq!(
        solve(&tracks, 20, &options),
        ((0, 0), vec![10, 10], vec![0])
    );
}

#[test]
fn tracks_are_not_smaller_than_their_minimal_sizes() {
    let tracks = [fixed(10, 30), expanding(10, 30)];
    let options = options(10, 2, 10, 2);
    for total in [19, 5, 0, -3] {
        assert_eq!(
            solve(&tracks, total, &options),
            ((0, 0), vec![10, 10], vec![0]),
            "{total}"
        );
        assert_eq!(solve_axis(&tracks, total.ppx(), &options).used(), 20.ppx());
    }
}

// solve_axis: special values.

#[test]
fn negative_gap_is_kept() {
    let tracks = [fixed(10, 20), fixed(10, 20), fixed(10, 20)];
    let options = options(3, 1, -1, -1);
    // The preferred sizes take 64, and the minimal sizes take 30.
    for (total, paddings, sizes) in [
        (100, (3, 3), [20, 20, 20]),
        (64, (3, 3), [20, 20, 20]),
        (30, (1, 1), [10, 10, 10]),
        (29, (1, 0), [10, 10, 10]),
        (28, (0, 0), [10, 10, 10]),
        (0, (0, 0), [10, 10, 10]),
    ] {
        assert_eq!(
            solve(&tracks, total, &options),
            (paddings, sizes.to_vec(), vec![-1, -1]),
            "{total}"
        );
    }
}

#[test]
fn positive_gap_shrinks_to_negative_minimal_gap_and_stays_there() {
    let tracks = [fixed(10, 10), fixed(10, 10)];
    let options = options(0, 0, 3, -1);
    assert_eq!(
        solve(&tracks, 23, &options),
        ((0, 0), vec![10, 10], vec![3])
    );
    assert_eq!(
        solve(&tracks, 21, &options),
        ((0, 0), vec![10, 10], vec![1])
    );
    assert_eq!(
        solve(&tracks, 19, &options),
        ((0, 0), vec![10, 10], vec![-1])
    );
    assert_eq!(
        solve(&tracks, 5, &options),
        ((0, 0), vec![10, 10], vec![-1])
    );
}

#[test]
fn preferred_value_smaller_than_minimal_is_raised() {
    let tracks = [fixed(20, 10), expanding(5, 8)];
    let options = AxisOptions {
        padding_start: 1.ppx(),
        padding_end: 5.ppx(),
        min_padding_start: 3.ppx(),
        min_padding_end: 2.ppx(),
        gap: 0.ppx(),
        min_gap: 4.ppx(),
    };
    // The track, the first padding and the gap use their minimal values as preferred.
    assert_eq!(solve(&tracks, 40, &options), ((3, 5), vec![20, 8], vec![4]));
    assert_eq!(
        solve(&tracks, 50, &options),
        ((3, 5), vec![20, 18], vec![4])
    );
    assert_eq!(solve(&tracks, 34, &options), ((3, 2), vec![20, 5], vec![4]));
}

#[test]
fn different_paddings_are_scaled_separately() {
    let tracks = [fixed(10, 10)];
    let options = AxisOptions {
        padding_start: 20.ppx(),
        padding_end: 4.ppx(),
        min_padding_start: 0.ppx(),
        min_padding_end: 4.ppx(),
        gap: 0.ppx(),
        min_gap: 0.ppx(),
    };
    assert_eq!(solve(&tracks, 34, &options), ((20, 4), vec![10], vec![]));
    assert_eq!(solve(&tracks, 24, &options), ((10, 4), vec![10], vec![]));
    assert_eq!(solve(&tracks, 14, &options), ((0, 4), vec![10], vec![]));
    assert_eq!(solve(&tracks, 12, &options), ((0, 2), vec![10], vec![]));
}

#[test]
fn single_track_has_no_gaps() {
    let options = options(2, 1, 50, 50);
    assert_eq!(
        solve(&[expanding(5, 10)], 30, &options),
        ((2, 2), vec![26], vec![])
    );
    assert_eq!(
        solve(&[expanding(5, 10)], 7, &options),
        ((1, 1), vec![5], vec![])
    );
}

#[test]
fn no_tracks() {
    let options = options(5, 1, 7, 7);
    assert_eq!(solve(&[], 100, &options), ((5, 5), vec![], vec![]));
    assert_eq!(solve(&[], 10, &options), ((5, 5), vec![], vec![]));
    assert_eq!(solve(&[], 6, &options), ((3, 3), vec![], vec![]));
    assert_eq!(solve(&[], 2, &options), ((1, 1), vec![], vec![]));
    assert_eq!(solve(&[], 1, &options), ((1, 0), vec![], vec![]));
    assert_eq!(solve(&[], 0, &options), ((0, 0), vec![], vec![]));
}

#[test]
fn totals_match_the_stages_of_the_solution() {
    let tracks = [fixed(20, 10), expanding(5, 8), fixed(3, 30)];
    let options = AxisOptions {
        padding_start: 1.ppx(),
        padding_end: 5.ppx(),
        min_padding_start: 3.ppx(),
        min_padding_end: 2.ppx(),
        gap: 0.ppx(),
        min_gap: 4.ppx(),
    };
    let (min_total, preferred_total) = axis_totals(&tracks, &options);
    assert_eq!((min_total, preferred_total), (41.ppx(), 74.ppx()));
    assert_eq!(
        solve(&tracks, 41, &options),
        ((3, 2), vec![20, 5, 3], vec![4, 4])
    );
    assert_eq!(
        solve(&tracks, 74, &options),
        ((3, 5), vec![20, 8, 30], vec![4, 4])
    );
    assert_eq!(
        axis_totals(&[], &AxisOptions::default()),
        (0.ppx(), 0.ppx())
    );
}

#[test]
fn used_adds_everything_up() {
    let solution = AxisSolution {
        padding_start: 1.ppx(),
        padding_end: 2.ppx(),
        sizes: pixels(&[10, 20, 30]),
        gaps: pixels(&[-1, 4]),
    };
    assert_eq!(solution.used(), 66.ppx());
}

// solve_axis: invariants.

#[test]
fn solution_is_exact_and_respects_limits() {
    let track_sets: [&[TrackHint]; 4] = [
        &[
            fixed(3, 17),
            expanding(0, 9),
            fixed(11, 11),
            expanding(5, 40),
        ],
        &[fixed(7, 13), fixed(2, 31), fixed(0, 5)],
        &[expanding(1, 2)],
        &[],
    ];
    let option_sets = [
        options(9, 2, 5, 1),
        options(0, 0, 0, 0),
        options(4, 4, -1, -1),
        options(3, 0, 6, -2),
    ];
    for tracks in track_sets {
        for options in &option_sets {
            let gap_count = tracks.len().saturating_sub(1) as i32;
            let min_sizes: i32 = tracks.iter().map(|track| track.min.to_i32()).sum();
            let preferred_sizes: i32 = tracks.iter().map(|track| track.preferred.to_i32()).sum();
            let padding = options.padding_start.to_i32();
            let min_padding = options.min_padding_start.to_i32();
            let gap = options.gap.to_i32();
            let min_gap = options.min_gap.to_i32();
            let lowest_gap = min_gap.min(0);
            let preferred_total = preferred_sizes + 2 * padding + gap_count * gap;
            let lowest_total = min_sizes + gap_count * lowest_gap;
            let has_expanding = tracks.iter().any(|track| track.expanding);

            let mut previous: Option<AxisSolution> = None;
            for total in 0..=preferred_total + 20 {
                let solution = solve_axis(tracks, total.ppx(), options);
                let context = format!("{tracks:?} {options:?} {total} {solution:?}");
                assert_eq!(solution.sizes.len(), tracks.len(), "{context}");
                assert_eq!(solution.gaps.len(), gap_count as usize, "{context}");

                // The space is used exactly, unless it's too small or too large.
                let used = solution.used().to_i32();
                if total < lowest_total {
                    assert_eq!(used, lowest_total, "{context}");
                } else if total > preferred_total && !has_expanding {
                    assert_eq!(used, preferred_total, "{context}");
                } else {
                    assert_eq!(used, total, "{context}");
                }

                for (size, track) in iter::zip(&solution.sizes, tracks) {
                    assert!(*size >= track.min, "{context}");
                    if !track.expanding {
                        assert!(*size <= track.preferred, "{context}");
                    }
                }
                for value in [solution.padding_start, solution.padding_end] {
                    assert!((0..=padding).contains(&value.to_i32()), "{context}");
                    if total >= min_sizes + 2 * min_padding + gap_count * min_gap {
                        assert!(value.to_i32() >= min_padding, "{context}");
                    }
                }
                for value in &solution.gaps {
                    assert!((lowest_gap..=gap).contains(&value.to_i32()), "{context}");
                }
                // Gaps are the same, as far as whole pixels allow.
                let smallest_gap = solution.gaps.iter().min().copied().unwrap_or_default();
                let largest_gap = solution.gaps.iter().max().copied().unwrap_or_default();
                assert!(largest_gap - smallest_gap <= 1.ppx(), "{context}");

                // Rounding can take a pixel from a value when there is more space,
                // but not more than that.
                if let Some(previous) = previous {
                    let one = 1.ppx();
                    assert!(
                        solution.padding_start >= previous.padding_start - one,
                        "{context}"
                    );
                    assert!(
                        solution.padding_end >= previous.padding_end - one,
                        "{context}"
                    );
                    for (new, old) in iter::zip(&solution.sizes, &previous.sizes) {
                        assert!(*new >= *old - one, "{context}");
                    }
                    for (new, old) in iter::zip(&solution.gaps, &previous.gaps) {
                        assert!(*new >= *old - one, "{context}");
                    }
                }
                previous = Some(solution);
            }
        }
    }
}
