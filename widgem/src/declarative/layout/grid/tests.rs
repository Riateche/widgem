use {
    super::*,
    crate::declarative::style::values::GridAutoFlow::{Column, Row},
    tracing_test::traced_test,
};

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

/// An item in the row with the given number, starting from 1.
fn row(row: i32) -> GridPlacement {
    GridPlacement {
        row_start: Some(row),
        ..auto()
    }
}

fn cell(column: i32, row: i32) -> GridPlacement {
    GridPlacement {
        column_start: Some(column),
        row_start: Some(row),
        ..auto()
    }
}

/// An item between two column lines.
fn columns(start: i32, end: i32) -> GridPlacement {
    GridPlacement {
        column_start: Some(start),
        column_end: Some(end),
        ..auto()
    }
}

/// An item between two row lines.
fn rows(start: i32, end: i32) -> GridPlacement {
    GridPlacement {
        row_start: Some(start),
        row_end: Some(end),
        ..auto()
    }
}

/// An item between two column lines and between two row lines.
fn area(columns: (i32, i32), rows: (i32, i32)) -> GridPlacement {
    GridPlacement {
        column_start: Some(columns.0),
        column_end: Some(columns.1),
        row_start: Some(rows.0),
        row_end: Some(rows.1),
    }
}

/// Places the items and returns their cells as `<columns> x <rows>`,
/// the number of columns and the number of rows.
fn place(flow: GridAutoFlow, items: &[GridPlacement]) -> (Vec<String>, usize, usize) {
    let placement = place_items(flow, items);
    let cells = placement
        .cells
        .iter()
        .map(|cell| format!("{:?} x {:?}", cell.columns, cell.rows))
        .collect();
    (cells, placement.column_count, placement.row_count)
}

fn expected(cells: &[&str], columns: usize, rows: usize) -> (Vec<String>, usize, usize) {
    let cells = cells.iter().map(|cell| (*cell).to_owned()).collect();
    (cells, columns, rows)
}

// Items without explicit positions.

#[test]
fn no_items() {
    assert_eq!(place(Row, &[]), expected(&[], 0, 0));
    assert_eq!(place(Column, &[]), expected(&[], 0, 0));
}

#[test]
fn row_flow_arranges_items_vertically() {
    assert_eq!(
        place(Row, &[auto(), auto(), auto()]),
        expected(&["0..1 x 0..1", "0..1 x 1..2", "0..1 x 2..3"], 1, 3)
    );
    assert_eq!(place(Row, &[auto()]), expected(&["0..1 x 0..1"], 1, 1));
}

#[test]
fn column_flow_arranges_items_horizontally() {
    assert_eq!(
        place(Column, &[auto(), auto(), auto()]),
        expected(&["0..1 x 0..1", "1..2 x 0..1", "2..3 x 0..1"], 3, 1)
    );
}

// Explicit position on the cross axis.

#[test]
fn item_further_along_cross_axis_shares_the_track() {
    // A form: labels in the first column, inputs in the second one.
    assert_eq!(
        place(Row, &[auto(), column(2), auto(), column(2)]),
        expected(
            &["0..1 x 0..1", "1..2 x 0..1", "0..1 x 1..2", "1..2 x 1..2"],
            2,
            2
        )
    );
    assert_eq!(
        place(Column, &[auto(), row(2), auto(), row(2)]),
        expected(
            &["0..1 x 0..1", "0..1 x 1..2", "1..2 x 0..1", "1..2 x 1..2"],
            2,
            2
        )
    );
}

#[test]
fn item_not_further_along_cross_axis_starts_new_track() {
    assert_eq!(
        place(Row, &[column(2), auto(), column(2), column(2)]),
        expected(
            &["1..2 x 0..1", "0..1 x 1..2", "1..2 x 1..2", "1..2 x 2..3"],
            2,
            3
        )
    );
    assert_eq!(
        place(Row, &[column(3), column(2), column(1)]),
        expected(&["2..3 x 0..1", "1..2 x 1..2", "0..1 x 2..3"], 3, 3)
    );
}

#[test]
fn three_items_in_each_track() {
    let items = [auto(), column(2), column(3), auto(), column(2), column(3)];
    assert_eq!(
        place(Row, &items),
        expected(
            &[
                "0..1 x 0..1",
                "1..2 x 0..1",
                "2..3 x 0..1",
                "0..1 x 1..2",
                "1..2 x 1..2",
                "2..3 x 1..2"
            ],
            3,
            2
        )
    );
}

#[test]
fn span_on_cross_axis() {
    assert_eq!(
        place(Row, &[columns(1, 3), auto(), column(2)]),
        expected(&["0..2 x 0..1", "0..1 x 1..2", "1..2 x 1..2"], 2, 2)
    );
    // The second item overlaps the span, so it goes to the next track.
    assert_eq!(
        place(Row, &[columns(1, 3), column(2), auto()]),
        expected(&["0..2 x 0..1", "1..2 x 1..2", "0..1 x 2..3"], 2, 3)
    );
}

// Explicit position on the main axis.

#[test]
fn items_skip_explicitly_placed_item() {
    assert_eq!(
        place(Row, &[auto(), row(2), auto()]),
        expected(&["0..1 x 0..1", "0..1 x 1..2", "0..1 x 2..3"], 1, 3)
    );
    assert_eq!(
        place(Column, &[auto(), column(2), auto()]),
        expected(&["0..1 x 0..1", "1..2 x 0..1", "2..3 x 0..1"], 3, 1)
    );
    // The explicitly placed item is placed first, wherever it is in the list.
    assert_eq!(
        place(Row, &[auto(), auto(), row(1)]),
        expected(&["0..1 x 1..2", "0..1 x 2..3", "0..1 x 0..1"], 1, 3)
    );
}

#[test]
fn items_skip_explicitly_placed_span() {
    assert_eq!(
        place(Row, &[rows(2, 4), auto(), auto(), row(3)]),
        expected(
            &["0..1 x 1..3", "0..1 x 0..1", "0..1 x 3..4", "0..1 x 2..3"],
            1,
            4
        )
    );
}

#[test]
fn explicitly_placed_item_in_another_cross_track_does_not_block() {
    assert_eq!(
        place(Row, &[auto(), cell(2, 1), auto(), cell(2, 2)]),
        expected(
            &["0..1 x 0..1", "1..2 x 0..1", "0..1 x 1..2", "1..2 x 1..2"],
            2,
            2
        )
    );
    // An item with an explicit cross position is blocked.
    assert_eq!(
        place(Row, &[cell(2, 1), column(2)]),
        expected(&["0..1 x 0..1", "0..1 x 1..2"], 1, 2)
    );
}

#[test]
fn explicitly_placed_items_can_overlap() {
    assert_eq!(
        place(Row, &[cell(1, 1), cell(1, 1), auto()]),
        expected(&["0..1 x 0..1", "0..1 x 0..1", "0..1 x 1..2"], 1, 2)
    );
    assert_eq!(
        place(
            Row,
            &[area((1, 3), (1, 3)), area((2, 4), (2, 4)), cell(1, 1)]
        ),
        expected(&["0..2 x 0..2", "1..3 x 1..3", "0..1 x 0..1"], 3, 3)
    );
}

#[test]
fn fully_explicit_grid() {
    let items = [
        area((1, 3), (1, 2)),
        cell(1, 2),
        cell(2, 2),
        area((1, 2), (3, 5)),
        cell(2, 3),
        cell(2, 4),
    ];
    let cells = [
        "0..2 x 0..1",
        "0..1 x 1..2",
        "1..2 x 1..2",
        "0..1 x 2..4",
        "1..2 x 2..3",
        "1..2 x 3..4",
    ];
    assert_eq!(place(Row, &items), expected(&cells, 2, 4));
    // The flow doesn't matter if all positions are explicit.
    assert_eq!(place(Column, &items), expected(&cells, 2, 4));
}

// Lines.

#[test]
fn end_line_without_start_line_takes_the_track_before_it() {
    let item = GridPlacement {
        row_end: Some(3),
        column_end: Some(2),
        ..auto()
    };
    assert_eq!(
        place(Row, &[item, cell(1, 1), cell(1, 2), cell(1, 3)]),
        expected(
            &["0..1 x 1..2", "0..1 x 0..1", "0..1 x 1..2", "0..1 x 2..3"],
            1,
            3
        )
    );
}

#[test]
#[traced_test]
fn lines_that_are_not_positive_are_ignored() {
    let items = [
        auto(),
        GridPlacement {
            row_start: Some(0),
            column_start: Some(-2),
            ..auto()
        },
        // Only the end line is used.
        GridPlacement {
            row_start: Some(-1),
            row_end: Some(4),
            ..auto()
        },
    ];
    assert_eq!(
        place(Row, &items),
        expected(&["0..1 x 0..1", "0..1 x 1..2", "0..1 x 2..3"], 1, 3)
    );
    assert!(logs_contain(
        "ignored grid line 0: lines are numbered from 1"
    ));
    assert!(logs_contain(
        "ignored grid line -2: lines are numbered from 1"
    ));
    assert!(logs_contain(
        "ignored grid line -1: lines are numbered from 1"
    ));
}

#[test]
#[traced_test]
fn end_line_that_is_not_after_start_line_is_ignored() {
    assert_eq!(
        place(Row, &[rows(3, 2), rows(2, 2), cell(1, 1)]),
        expected(&["0..1 x 2..3", "0..1 x 1..2", "0..1 x 0..1"], 1, 3)
    );
    assert!(logs_contain(
        "ignored grid end line 2: it must be after the start line 3"
    ));
    assert!(logs_contain(
        "ignored grid end line 2: it must be after the start line 2"
    ));
}

#[test]
#[traced_test]
fn first_line_cannot_be_the_only_end_line() {
    let item = GridPlacement {
        row_end: Some(1),
        ..auto()
    };
    assert_eq!(
        place(Row, &[auto(), item]),
        expected(&["0..1 x 0..1", "0..1 x 1..2"], 1, 2)
    );
    assert!(logs_contain(
        "ignored grid end line 1: there is no track before it"
    ));
}

#[test]
#[traced_test]
fn valid_lines_are_not_reported() {
    place(
        Row,
        &[auto(), cell(2, 3), area((1, 3), (4, 6)), columns(1, 2)],
    );
    assert!(!logs_contain("ignored"));
}

// Unused tracks.

#[test]
fn unoccupied_tracks_are_removed() {
    assert_eq!(
        place(Row, &[row(5), row(10), cell(7, 5)]),
        expected(&["0..1 x 0..1", "0..1 x 1..2", "1..2 x 0..1"], 2, 2)
    );
    assert_eq!(
        place(Row, &[auto(), column(3), auto()]),
        expected(&["0..1 x 0..1", "1..2 x 0..1", "0..1 x 1..2"], 2, 2)
    );
}

#[test]
fn span_that_nothing_separates_is_one_track() {
    assert_eq!(
        place(Row, &[rows(2, 6), auto(), auto()]),
        expected(&["0..1 x 1..2", "0..1 x 0..1", "0..1 x 2..3"], 1, 3)
    );
    assert_eq!(place(Row, &[rows(2, 6)]), expected(&["0..1 x 0..1"], 1, 1));
}

#[test]
fn span_keeps_the_lines_used_by_other_items() {
    // The lines 2, 4, 5 and 6 are used, so the span has three tracks.
    assert_eq!(
        place(Row, &[rows(2, 6), cell(2, 4)]),
        expected(&["0..1 x 0..3", "1..2 x 1..2"], 2, 3)
    );
    // The space between the lines 2 and 3 is not occupied.
    assert_eq!(
        place(Row, &[rows(1, 2), rows(3, 7), cell(2, 5), cell(2, 9)]),
        expected(
            &["0..1 x 0..1", "0..1 x 1..4", "1..2 x 2..3", "1..2 x 4..5"],
            2,
            5
        )
    );
}

#[test]
fn very_large_line_numbers() {
    assert_eq!(
        place(
            Row,
            &[rows(1, i32::MAX), auto(), row(1_000_000), column(i32::MAX)]
        ),
        expected(
            &["0..1 x 0..3", "0..1 x 3..4", "0..1 x 1..2", "1..2 x 3..4"],
            2,
            4
        )
    );
}

// Invariants.

#[test]
fn many_items() {
    let items = vec![auto(); 10_000];
    let placement = place_items(Column, &items);
    assert_eq!(placement.column_count, 10_000);
    assert_eq!(placement.row_count, 1);
    assert_eq!(placement.cells[9_999].columns, 9_999..10_000);

    let items: Vec<GridPlacement> = (0..10_000)
        .map(|index| if index % 2 == 0 { auto() } else { column(2) })
        .collect();
    let placement = place_items(Row, &items);
    assert_eq!(placement.column_count, 2);
    assert_eq!(placement.row_count, 5_000);
}

#[test]
fn every_track_is_occupied_and_every_cell_is_inside_the_grid() {
    let item_sets: [&[GridPlacement]; 5] = [
        &[auto(), column(2), auto(), column(4), row(9), auto()],
        &[
            area((2, 5), (3, 8)),
            auto(),
            columns(3, 9),
            auto(),
            rows(1, 20),
        ],
        &[cell(4, 4), cell(4, 4), cell(1, 9), auto(), auto(), auto()],
        &[column(3), column(2), column(1), row(2), row(2)],
        &[rows(5, 6), rows(1, 12), columns(7, 8), columns(2, 30)],
    ];
    for items in item_sets {
        for flow in [Row, Column] {
            let placement = place_items(flow, items);
            let context = format!("{flow:?} {items:?} {placement:?}");
            assert_eq!(placement.cells.len(), items.len(), "{context}");
            let mut columns = vec![false; placement.column_count];
            let mut rows = vec![false; placement.row_count];
            for cell in &placement.cells {
                assert!(!cell.columns.is_empty(), "{context}");
                assert!(!cell.rows.is_empty(), "{context}");
                assert!(cell.columns.end <= placement.column_count, "{context}");
                assert!(cell.rows.end <= placement.row_count, "{context}");
                for column in cell.columns.clone() {
                    columns[column] = true;
                }
                for row in cell.rows.clone() {
                    rows[row] = true;
                }
            }
            assert!(columns.iter().all(|occupied| *occupied), "{context}");
            assert!(rows.iter().all(|occupied| *occupied), "{context}");
        }
    }
}

#[test]
fn items_without_explicit_main_position_do_not_overlap() {
    let items = [
        auto(),
        column(2),
        columns(1, 3),
        auto(),
        column(3),
        columns(2, 4),
        column(1),
        auto(),
    ];
    let placement = place_items(Row, &items);
    for (index, first) in placement.cells.iter().enumerate() {
        for second in &placement.cells[index + 1..] {
            assert!(
                !(overlaps(&first.columns, &second.columns) && overlaps(&first.rows, &second.rows)),
                "{first:?} {second:?}"
            );
        }
    }
}
