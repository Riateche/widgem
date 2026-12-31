use {
    super::*,
    crate::{
        layout::grid::place_items,
        style::{
            computed::{Border, Gap, GridPlacement, Padding, Sides},
            values::{Alignment, GridAutoFlow},
        },
        types::PpxSuffix,
    },
    tiny_skia::Color,
};

/// A style without any spacing.
fn style() -> CommonStyle {
    CommonStyle {
        background: None,
        border: Border::uniform(0.ppx(), Color::BLACK, 0.ppx()),
        padding: Padding::default(),
        min_padding: Padding::default(),
        gap: Gap::default(),
        min_gap: Gap::default(),
        flow: GridAutoFlow::Row,
        text_align: Alignment::Start,
        vertical_align: Alignment::Start,
        border_collapse: false,
        layout_ignores_border: false,
    }
}

fn padding(top: i32, right: i32, bottom: i32, left: i32) -> Padding {
    Padding {
        top: top.ppx(),
        right: right.ppx(),
        bottom: bottom.ppx(),
        left: left.ppx(),
    }
}

fn gap(row: i32, column: i32) -> Gap {
    Gap {
        row: row.ppx(),
        column: column.ppx(),
    }
}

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

/// An item without an explicit position.
fn auto() -> GridPlacement {
    GridPlacement::default()
}

/// An item in the column with the given number, starting from 1.
fn column(column: i32) -> GridPlacement {
    GridPlacement {
        column_start: Some(column),
        ..auto()
    }
}

/// Returns the options as numbers: paddings (start, end, minimal start, minimal end)
/// and gaps (normal, minimal).
fn options(
    style: &CommonStyle,
    axis: Axis,
    max_item_border: i32,
) -> ((i32, i32, i32, i32), (i32, i32)) {
    let options = axis_options(style, axis, max_item_border.ppx());
    (
        (
            options.padding_start.to_i32(),
            options.padding_end.to_i32(),
            options.min_padding_start.to_i32(),
            options.min_padding_end.to_i32(),
        ),
        (options.gap.to_i32(), options.min_gap.to_i32()),
    )
}

/// Returns the hint of a container as numbers.
fn hint(grid: &Grid<'_>, axis: Axis, items: &[AxisHint]) -> (i32, i32, bool) {
    let hint = grid.hint(axis, items);
    (hint.min.to_i32(), hint.preferred.to_i32(), hint.expanding)
}

/// Returns the position and the size of each item.
fn extents(grid: &Grid<'_>, axis: Axis, total: i32, items: &[AxisHint]) -> Vec<(i32, i32)> {
    grid.extents(axis, total.ppx(), items)
        .into_iter()
        .map(|extent| (extent.start.to_i32(), extent.size.to_i32()))
        .collect()
}

fn item_hint_values(
    hint: AxisHint,
    size: Option<i32>,
    min_size: Option<i32>,
    policy: Option<SizePolicy>,
) -> (i32, i32, bool) {
    let hint = item_hint(
        hint,
        size.map(|size| size.ppx()),
        min_size.map(|size| size.ppx()),
        policy,
    );
    (hint.min.to_i32(), hint.preferred.to_i32(), hint.expanding)
}

// axis_options

#[test]
fn options_use_the_values_of_the_axis() {
    let style = CommonStyle {
        padding: padding(1, 2, 3, 4),
        min_padding: padding(5, 6, 7, 8),
        gap: gap(9, 10),
        min_gap: gap(11, 12),
        ..style()
    };
    assert_eq!(options(&style, Axis::X, 0), ((4, 2, 8, 6), (10, 12)));
    assert_eq!(options(&style, Axis::Y, 0), ((1, 3, 5, 7), (9, 11)));
}

#[test]
fn border_is_added_to_paddings() {
    let mut style = CommonStyle {
        padding: padding(1, 2, 3, 4),
        ..style()
    };
    style.border.width = Sides::all(2.ppx());
    assert_eq!(options(&style, Axis::X, 0), ((6, 4, 2, 2), (0, 0)));
    assert_eq!(options(&style, Axis::Y, 0), ((3, 5, 2, 2), (0, 0)));

    style.layout_ignores_border = true;
    assert_eq!(options(&style, Axis::X, 0), ((4, 2, 0, 0), (0, 0)));
    assert_eq!(options(&style, Axis::Y, 0), ((1, 3, 0, 0), (0, 0)));
}

#[test]
fn each_side_of_border_is_added_to_its_padding() {
    let mut style = CommonStyle {
        padding: padding(10, 20, 30, 40),
        ..style()
    };
    style.border.width = Sides {
        top: 1.ppx(),
        right: 2.ppx(),
        bottom: 3.ppx(),
        left: 4.ppx(),
    };
    assert_eq!(options(&style, Axis::X, 0), ((44, 22, 4, 2), (0, 0)));
    assert_eq!(options(&style, Axis::Y, 0), ((11, 33, 1, 3), (0, 0)));

    style.layout_ignores_border = true;
    assert_eq!(options(&style, Axis::X, 0), ((40, 20, 0, 0), (0, 0)));
    assert_eq!(options(&style, Axis::Y, 0), ((10, 30, 0, 0), (0, 0)));
}

#[test]
fn border_collapse_reduces_gaps() {
    let mut style = CommonStyle {
        gap: gap(5, 0),
        min_gap: gap(2, 0),
        ..style()
    };
    // Not enabled.
    assert_eq!(options(&style, Axis::X, 3), ((0, 0, 0, 0), (0, 0)));
    assert_eq!(options(&style, Axis::Y, 3), ((0, 0, 0, 0), (5, 2)));

    style.border_collapse = true;
    assert_eq!(options(&style, Axis::X, 3), ((0, 0, 0, 0), (-3, -3)));
    assert_eq!(options(&style, Axis::Y, 3), ((0, 0, 0, 0), (2, -1)));
    assert_eq!(options(&style, Axis::Y, 0), ((0, 0, 0, 0), (5, 2)));
}

// item_hint

#[test]
fn item_hint_without_style_is_not_changed() {
    assert_eq!(
        item_hint_values(fixed(20, 80), None, None, None),
        (20, 80, false)
    );
    assert_eq!(
        item_hint_values(expanding(20, 80), None, None, None),
        (20, 80, true)
    );
}

#[test]
fn size_replaces_preferred_size() {
    assert_eq!(
        item_hint_values(fixed(20, 80), Some(100), None, None),
        (20, 100, false)
    );
    assert_eq!(
        item_hint_values(fixed(20, 80), Some(50), None, None),
        (20, 50, false)
    );
    // The minimal size is not larger than the size.
    assert_eq!(
        item_hint_values(fixed(80, 80), Some(50), None, None),
        (50, 50, false)
    );
}

#[test]
fn min_size_replaces_minimal_size() {
    assert_eq!(
        item_hint_values(fixed(20, 80), None, Some(30), None),
        (30, 80, false)
    );
    assert_eq!(
        item_hint_values(fixed(20, 80), None, Some(0), None),
        (0, 80, false)
    );
    assert_eq!(
        item_hint_values(fixed(80, 80), Some(50), Some(10), None),
        (10, 50, false)
    );
    // The preferred size is not smaller than the minimal size.
    assert_eq!(
        item_hint_values(fixed(20, 80), None, Some(90), None),
        (90, 90, false)
    );
    assert_eq!(
        item_hint_values(fixed(20, 80), Some(50), Some(60), None),
        (60, 60, false)
    );
}

#[test]
fn policy_replaces_expanding() {
    assert_eq!(
        item_hint_values(fixed(1, 2), None, None, Some(SizePolicy::Expanding)),
        (1, 2, true)
    );
    assert_eq!(
        item_hint_values(expanding(1, 2), None, None, Some(SizePolicy::Fixed)),
        (1, 2, false)
    );
    assert_eq!(
        item_hint_values(expanding(1, 2), None, None, Some(SizePolicy::Expanding)),
        (1, 2, true)
    );
}

// Grid

#[test]
fn empty_container() {
    let style = CommonStyle {
        padding: padding(1, 2, 3, 4),
        min_padding: padding(0, 1, 0, 1),
        gap: gap(10, 10),
        min_gap: gap(10, 10),
        ..style()
    };
    let placement = place_items(GridAutoFlow::Row, &[]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    assert_eq!(hint(&grid, Axis::X, &[]), (2, 6, false));
    assert_eq!(hint(&grid, Axis::Y, &[]), (0, 4, false));
    assert_eq!(extents(&grid, Axis::X, 100, &[]), []);
}

#[test]
fn single_item() {
    let style = style();
    let placement = place_items(GridAutoFlow::Row, &[auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    for axis in [Axis::X, Axis::Y] {
        assert_eq!(hint(&grid, axis, &[fixed(4, 10)]), (4, 10, false));
        assert_eq!(hint(&grid, axis, &[expanding(4, 10)]), (4, 10, true));
        // An item that is not expanding keeps its preferred size.
        assert_eq!(extents(&grid, axis, 50, &[fixed(4, 10)]), [(0, 10)]);
        assert_eq!(extents(&grid, axis, 50, &[expanding(4, 10)]), [(0, 50)]);
        assert_eq!(extents(&grid, axis, 7, &[fixed(4, 10)]), [(0, 7)]);
        // The item is not smaller than its minimal size.
        assert_eq!(extents(&grid, axis, 2, &[fixed(4, 10)]), [(0, 4)]);
    }
}

#[test]
fn items_are_aligned_vertically_in_their_cells() {
    let style = style();
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto(), auto(), auto()]);
    let align_self = [
        Alignment::Start,
        Alignment::Middle,
        Alignment::End,
        Alignment::Middle,
    ];
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &align_self,
    };
    // The row is as tall as the tallest item. An expanding item takes the whole cell.
    let heights = [fixed(4, 10), fixed(4, 10), fixed(4, 10), expanding(4, 30)];
    assert_eq!(
        extents(&grid, Axis::Y, 30, &heights),
        [(0, 10), (10, 10), (20, 10), (0, 30)]
    );
    // The alignment doesn't change the hints and doesn't apply horizontally.
    assert_eq!(hint(&grid, Axis::Y, &heights), (4, 30, true));
    let placement = place_items(GridAutoFlow::Row, &[auto(), auto(), auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &align_self,
    };
    let widths = [fixed(4, 10), fixed(4, 10), fixed(4, 10), fixed(4, 30)];
    assert_eq!(
        extents(&grid, Axis::X, 30, &widths),
        [(0, 10), (0, 10), (0, 10), (0, 30)]
    );
}

#[test]
fn items_without_alignment_are_at_the_start_of_their_cells() {
    let style = style();
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[Alignment::End],
    };
    assert_eq!(
        extents(&grid, Axis::Y, 30, &[fixed(4, 10), fixed(4, 30)]),
        [(20, 10), (0, 30)]
    );
    assert_eq!(
        extents(&grid, Axis::Y, 30, &[fixed(4, 30), fixed(4, 10)]),
        [(0, 30), (0, 10)]
    );
}

#[test]
fn items_side_by_side() {
    let style = CommonStyle {
        padding: padding(0, 3, 0, 2),
        min_padding: padding(0, 1, 0, 1),
        gap: gap(0, 4),
        min_gap: gap(0, 1),
        ..style()
    };
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    let widths = [fixed(10, 20), expanding(10, 30), fixed(5, 5)];
    assert_eq!(hint(&grid, Axis::X, &widths), (29, 68, true));
    assert_eq!(
        extents(&grid, Axis::X, 68, &widths),
        [(2, 20), (26, 30), (60, 5)]
    );
    assert_eq!(
        extents(&grid, Axis::X, 78, &widths),
        [(2, 20), (26, 40), (70, 5)]
    );
    assert_eq!(
        extents(&grid, Axis::X, 29, &widths),
        [(1, 10), (12, 10), (23, 5)]
    );

    // All items are in one row.
    let heights = [fixed(10, 10), fixed(20, 20), fixed(5, 5)];
    assert_eq!(hint(&grid, Axis::Y, &heights), (20, 20, false));
    assert_eq!(
        extents(&grid, Axis::Y, 20, &heights),
        [(0, 10), (0, 20), (0, 5)]
    );
    let heights = [fixed(10, 10), expanding(20, 20), expanding(5, 5)];
    assert_eq!(hint(&grid, Axis::Y, &heights), (20, 20, true));
    assert_eq!(
        extents(&grid, Axis::Y, 40, &heights),
        [(0, 10), (0, 40), (0, 40)]
    );
}

#[test]
fn free_space_is_placed_according_to_alignment() {
    let mut style = CommonStyle {
        padding: padding(0, 3, 0, 2),
        gap: gap(0, 4),
        ..style()
    };
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto()]);
    let widths = [fixed(10, 20), fixed(10, 30)];
    let heights = [fixed(10, 10), fixed(20, 20)];
    // The content takes 59 x 20.
    let expected = [
        (Alignment::Start, [(2, 20), (26, 30)], [(0, 10), (0, 20)]),
        (
            Alignment::Middle,
            [(22, 20), (46, 30)],
            [(15, 10), (15, 20)],
        ),
        (Alignment::End, [(43, 20), (67, 30)], [(30, 10), (30, 20)]),
    ];
    for (alignment, horizontal, vertical) in expected {
        style.text_align = alignment;
        style.vertical_align = alignment;
        let grid = Grid {
            style: &style,
            placement: &placement,
            max_item_border: Size::default(),
            align_self: &[],
        };
        assert_eq!(extents(&grid, Axis::X, 100, &widths), horizontal);
        assert_eq!(extents(&grid, Axis::Y, 50, &heights), vertical);
        // No free space.
        assert_eq!(
            extents(&grid, Axis::X, 59, &widths),
            [(2, 20), (26, 30)],
            "{alignment:?}"
        );
        assert_eq!(
            extents(&grid, Axis::X, 10, &widths),
            [(0, 10), (10, 10)],
            "{alignment:?}"
        );
    }
}

#[test]
fn alignment_is_not_used_if_there_is_expanding_item() {
    let style = CommonStyle {
        text_align: Alignment::End,
        ..style()
    };
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    assert_eq!(
        extents(&grid, Axis::X, 100, &[fixed(10, 20), expanding(10, 30)]),
        [(0, 20), (20, 80)]
    );
}

#[test]
fn form_with_two_columns() {
    let style = CommonStyle {
        gap: gap(3, 5),
        min_gap: gap(3, 5),
        ..style()
    };
    let placement = place_items(GridAutoFlow::Row, &[auto(), column(2), auto(), column(2)]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    let widths = [
        fixed(30, 30),
        expanding(20, 100),
        fixed(50, 50),
        expanding(20, 100),
    ];
    assert_eq!(hint(&grid, Axis::X, &widths), (75, 155, true));
    assert_eq!(
        extents(&grid, Axis::X, 200, &widths),
        [(0, 30), (55, 145), (0, 50), (55, 145)]
    );
    assert_eq!(
        extents(&grid, Axis::X, 115, &widths),
        [(0, 30), (55, 60), (0, 50), (55, 60)]
    );

    let heights = [fixed(10, 10), fixed(16, 16), fixed(12, 12), fixed(14, 14)];
    assert_eq!(hint(&grid, Axis::Y, &heights), (33, 33, false));
    assert_eq!(
        extents(&grid, Axis::Y, 33, &heights),
        [(0, 10), (0, 16), (19, 12), (19, 14)]
    );
}

#[test]
fn item_that_spans_two_columns() {
    let style = style();
    let header = GridPlacement {
        column_start: Some(1),
        column_end: Some(3),
        ..auto()
    };
    let placement = place_items(GridAutoFlow::Row, &[header, auto(), column(2)]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    let widths = [fixed(100, 100), fixed(10, 10), fixed(10, 10)];
    assert_eq!(hint(&grid, Axis::X, &widths), (100, 100, false));
    assert_eq!(
        extents(&grid, Axis::X, 100, &widths),
        [(0, 100), (0, 10), (50, 10)]
    );
    let heights = [fixed(7, 7), fixed(5, 5), fixed(9, 9)];
    assert_eq!(hint(&grid, Axis::Y, &heights), (16, 16, false));
    assert_eq!(
        extents(&grid, Axis::Y, 16, &heights),
        [(0, 7), (7, 5), (7, 9)]
    );
}

#[test]
fn collapsed_borders_overlap() {
    let style = CommonStyle {
        border_collapse: true,
        ..style()
    };
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::new(1.ppx(), 1.ppx()),
        align_self: &[],
    };
    let widths = [fixed(10, 10), fixed(10, 10), fixed(10, 10)];
    assert_eq!(hint(&grid, Axis::X, &widths), (28, 28, false));
    assert_eq!(
        extents(&grid, Axis::X, 28, &widths),
        [(0, 10), (9, 10), (18, 10)]
    );
    // There is one row, so nothing changes vertically.
    assert_eq!(hint(&grid, Axis::Y, &widths), (10, 10, false));
}

#[test]
fn borders_collapse_by_their_width_across_axis() {
    let style = CommonStyle {
        border_collapse: true,
        ..style()
    };
    let sizes = [fixed(10, 10), fixed(10, 10)];
    // The items have borders on the left or on the right, and none above or below.
    let max_item_border = Size::new(2.ppx(), 0.ppx());
    let placement = place_items(GridAutoFlow::Column, &[auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border,
        align_self: &[],
    };
    assert_eq!(hint(&grid, Axis::X, &sizes), (18, 18, false));
    assert_eq!(extents(&grid, Axis::X, 18, &sizes), [(0, 10), (8, 10)]);

    let placement = place_items(GridAutoFlow::Row, &[auto(), auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border,
        align_self: &[],
    };
    assert_eq!(hint(&grid, Axis::Y, &sizes), (20, 20, false));
    assert_eq!(extents(&grid, Axis::Y, 20, &sizes), [(0, 10), (10, 10)]);
}

#[test]
fn border_of_container_takes_space() {
    let mut style = CommonStyle {
        padding: padding(1, 1, 1, 1),
        min_padding: padding(1, 1, 1, 1),
        ..style()
    };
    style.border.width = Sides::all(2.ppx());
    let placement = place_items(GridAutoFlow::Row, &[auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    for axis in [Axis::X, Axis::Y] {
        assert_eq!(hint(&grid, axis, &[fixed(10, 10)]), (16, 16, false));
        assert_eq!(extents(&grid, axis, 16, &[fixed(10, 10)]), [(3, 10)]);
    }

    style.layout_ignores_border = true;
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    for axis in [Axis::X, Axis::Y] {
        assert_eq!(hint(&grid, axis, &[fixed(10, 10)]), (12, 12, false));
        assert_eq!(extents(&grid, axis, 12, &[fixed(10, 10)]), [(1, 10)]);
    }
}

#[test]
fn paddings_shrink_when_minimal_size_does_not_fit() {
    let style = CommonStyle {
        padding: padding(0, 5, 0, 5),
        min_padding: padding(0, 5, 0, 5),
        text_align: Alignment::End,
        ..style()
    };
    let placement = place_items(GridAutoFlow::Row, &[auto()]);
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    let widths = [fixed(10, 10)];
    assert_eq!(hint(&grid, Axis::X, &widths), (20, 20, false));
    assert_eq!(extents(&grid, Axis::X, 14, &widths), [(2, 10)]);
    assert_eq!(extents(&grid, Axis::X, 10, &widths), [(0, 10)]);
    assert_eq!(extents(&grid, Axis::X, 5, &widths), [(0, 10)]);
}

#[test]
fn hint_matches_the_space_that_extents_use() {
    let style = CommonStyle {
        padding: padding(0, 7, 0, 3),
        min_padding: padding(0, 2, 0, 1),
        gap: gap(0, 6),
        min_gap: gap(0, 2),
        ..style()
    };
    let placement = place_items(
        GridAutoFlow::Column,
        &[
            auto(),
            auto(),
            GridPlacement {
                column_start: Some(1),
                column_end: Some(3),
                row_start: Some(2),
                ..auto()
            },
        ],
    );
    let grid = Grid {
        style: &style,
        placement: &placement,
        max_item_border: Size::default(),
        align_self: &[],
    };
    let widths = [fixed(5, 11), fixed(8, 30), expanding(40, 90)];
    let hint = grid.hint(Axis::X, &widths);
    for (total, padding_end) in [(hint.min, 2), (hint.preferred, 7)] {
        let extents = grid.extents(Axis::X, total, &widths);
        // The item that spans both columns is expanding, so it ends
        // where the padding starts.
        assert_eq!(extents[2].end() + padding_end.ppx(), total);
    }
}
