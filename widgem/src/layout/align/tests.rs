use {super::*, crate::types::PpxSuffix};

fn extent(start: i32, size: i32) -> Extent {
    Extent {
        start: start.ppx(),
        size: size.ppx(),
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx())
}

fn solution(padding: i32, sizes: &[i32], gaps: &[i32]) -> AxisSolution {
    AxisSolution {
        padding_start: padding.ppx(),
        padding_end: padding.ppx(),
        sizes: sizes.iter().map(|size| size.ppx()).collect(),
        gaps: gaps.iter().map(|gap| gap.ppx()).collect(),
    }
}

#[test]
fn align_offset_places_content_in_free_space() {
    assert_eq!(align_offset(Alignment::Start, 100.ppx(), 40.ppx()), 0.ppx());
    assert_eq!(
        align_offset(Alignment::Middle, 100.ppx(), 40.ppx()),
        30.ppx()
    );
    assert_eq!(align_offset(Alignment::End, 100.ppx(), 40.ppx()), 60.ppx());
    // Half a pixel is dropped.
    assert_eq!(align_offset(Alignment::Middle, 10.ppx(), 5.ppx()), 2.ppx());
}

#[test]
fn align_offset_is_zero_without_free_space() {
    for alignment in [Alignment::Start, Alignment::Middle, Alignment::End] {
        assert_eq!(align_offset(alignment, 40.ppx(), 40.ppx()), 0.ppx());
        assert_eq!(align_offset(alignment, 40.ppx(), 100.ppx()), 0.ppx());
    }
}

#[test]
fn track_extents_follow_padding_sizes_and_gaps() {
    let solution = solution(3, &[10, 20, 5], &[2, -1]);
    assert_eq!(
        track_extents(&solution, 0.ppx()),
        [extent(3, 10), extent(15, 20), extent(34, 5)]
    );
    assert_eq!(
        track_extents(&solution, 7.ppx()),
        [extent(10, 10), extent(22, 20), extent(41, 5)]
    );
    assert_eq!(track_extents(&self::solution(3, &[], &[]), 7.ppx()), []);
}

#[test]
fn span_extent_includes_gaps() {
    let extents = [extent(10, 10), extent(22, 20), extent(41, 5)];
    assert_eq!(span_extent(&extents, 0..1), extent(10, 10));
    assert_eq!(span_extent(&extents, 1..3), extent(22, 24));
    assert_eq!(span_extent(&extents, 0..3), extent(10, 36));
}

#[test]
fn span_extent_is_not_negative() {
    let extents = [extent(10, 5), extent(2, 3)];
    assert_eq!(span_extent(&extents, 0..2), extent(10, 0));
}

#[test]
fn expanding_item_takes_the_cell() {
    for alignment in [Alignment::Start, Alignment::Middle, Alignment::End] {
        assert_eq!(
            place_in_cell(extent(5, 50), 20.ppx(), true, alignment),
            extent(5, 50)
        );
        assert_eq!(
            place_in_cell(extent(5, 10), 20.ppx(), true, alignment),
            extent(5, 10)
        );
    }
}

#[test]
fn other_item_is_at_the_start_of_the_cell() {
    let place =
        |cell, preferred: i32| place_in_cell(cell, preferred.ppx(), false, Alignment::Start);
    assert_eq!(place(extent(5, 50), 20), extent(5, 20));
    assert_eq!(place(extent(5, 20), 20), extent(5, 20));
    assert_eq!(place(extent(5, 10), 20), extent(5, 10));
}

#[test]
fn other_item_is_aligned_in_the_cell() {
    let place = |cell, alignment| place_in_cell(cell, 20.ppx(), false, alignment);
    assert_eq!(place(extent(5, 50), Alignment::Middle), extent(20, 20));
    assert_eq!(place(extent(5, 50), Alignment::End), extent(35, 20));
    // The free space that cannot be halved: the smaller part is before the item.
    assert_eq!(place(extent(5, 25), Alignment::Middle), extent(7, 20));
    // Without free space, the item takes the cell.
    for alignment in [Alignment::Middle, Alignment::End] {
        assert_eq!(place(extent(5, 20), alignment), extent(5, 20));
        assert_eq!(place(extent(5, 10), alignment), extent(5, 10));
    }
}

#[test]
fn clip_rect_is_the_visible_part() {
    let visible_area = rect(10, 20, 100, 50);
    assert_eq!(
        clip_rect(rect(30, 30, 5, 5), visible_area),
        rect(30, 30, 5, 5)
    );
    assert_eq!(clip_rect(visible_area, visible_area), visible_area);
    assert_eq!(
        clip_rect(rect(0, 0, 30, 30), visible_area),
        rect(10, 20, 20, 10)
    );
    assert_eq!(
        clip_rect(rect(100, 60, 30, 30), visible_area),
        rect(100, 60, 10, 10)
    );
    assert_eq!(
        clip_rect(rect(0, 0, 500, 500), visible_area),
        rect(10, 20, 100, 50)
    );
}

#[test]
fn clip_rect_of_invisible_rect_is_empty_at_origin() {
    let visible_area = rect(10, 20, 100, 50);
    // Outside.
    assert_eq!(
        clip_rect(rect(200, 30, 5, 5), visible_area),
        Rect::default()
    );
    assert_eq!(clip_rect(rect(30, 0, 5, 5), visible_area), Rect::default());
    // Touching the edge.
    assert_eq!(
        clip_rect(rect(110, 30, 5, 5), visible_area),
        Rect::default()
    );
    assert_eq!(clip_rect(rect(30, 15, 5, 5), visible_area), Rect::default());
    // No size.
    assert_eq!(clip_rect(rect(30, 30, 0, 5), visible_area), Rect::default());
    assert_eq!(
        clip_rect(rect(30, 30, 5, 5), rect(30, 30, 5, 0)),
        Rect::default()
    );
}

#[test]
fn absolute_rect_has_the_preferred_size() {
    assert_eq!(
        absolute_rect(3.ppx(), (-4).ppx(), Size::new(10.ppx(), 20.ppx())),
        rect(3, -4, 10, 20)
    );
}

#[test]
fn rects_combine_extents() {
    assert_eq!(
        rects(&[extent(1, 2), extent(3, 4)], &[extent(5, 6), extent(7, 8)]),
        [rect(1, 5, 2, 6), rect(3, 7, 4, 8)]
    );
    assert_eq!(rects(&[], &[]), []);
}

#[test]
fn extent_end() {
    assert_eq!(extent(3, 4).end(), 7.ppx());
}
