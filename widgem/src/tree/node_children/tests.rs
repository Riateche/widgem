use super::*;

/// Positions of children that were added one after another.
fn appended(count: u64) -> Vec<u64> {
    (1..=count).map(|number| number * POSITION_GAP).collect()
}

#[test]
fn new_children_are_added_at_equal_distances() {
    assert_eq!(assign_positions(&[]), [0u64; 0]);
    assert_eq!(assign_positions(&[None, None, None]), appended(3));
}

#[test]
fn children_in_the_same_order_keep_their_positions() {
    let old = appended(4);
    let current: Vec<Option<u64>> = old.iter().copied().map(Some).collect();
    assert_eq!(assign_positions(&current), old);
    // Some of the children are removed.
    assert_eq!(
        assign_positions(&[Some(old[1]), Some(old[3])]),
        [old[1], old[3]]
    );
}

#[test]
fn new_child_gets_position_between_its_neighbors() {
    let old = appended(2);
    let (a, b) = (old[0], old[1]);
    assert_eq!(
        assign_positions(&[Some(a), Some(b), None]),
        [a, b, b + POSITION_GAP]
    );
    assert_eq!(
        assign_positions(&[Some(a), None, Some(b)]),
        [a, a + POSITION_GAP / 2, b]
    );
    assert_eq!(assign_positions(&[None, Some(a), Some(b)]), [a / 2, a, b]);
    let positions = assign_positions(&[None, None, Some(a), None, None, Some(b), None]);
    assert!(positions.is_sorted_by(|a, b| a < b), "{positions:?}");
    assert_eq!((positions[2], positions[5]), (a, b));
}

#[test]
fn only_children_out_of_order_get_new_positions() {
    let old = appended(5);
    let current = |indexes: &[usize]| -> Vec<Option<u64>> {
        indexes.iter().map(|index| Some(old[*index])).collect()
    };
    // The indexes of the children whose positions are changed.
    let moved = |indexes: &[usize]| -> Vec<usize> {
        let positions = assign_positions(&current(indexes));
        assert!(positions.is_sorted_by(|a, b| a < b), "{positions:?}");
        let moved = indexes.iter().zip(positions);
        let moved = moved.filter(|(index, position)| old[**index] != *position);
        moved.map(|(index, _)| *index).collect()
    };
    assert_eq!(moved(&[0, 1, 2, 3, 4]), [0usize; 0]);
    // The last child becomes the first one.
    assert_eq!(moved(&[4, 0, 1, 2, 3]), [4]);
    // The first child becomes the last one.
    assert_eq!(moved(&[1, 2, 3, 4, 0]), [0]);
    assert_eq!(moved(&[0, 3, 1, 2, 4]), [3]);
    // One of the two children that have changed places.
    assert_eq!(moved(&[1, 0]).len(), 1);
    assert_eq!(moved(&[0, 2, 1, 3, 4]).len(), 1);
    assert_eq!(moved(&[4, 3, 2, 1, 0]).len(), 4);
}

#[test]
fn all_children_get_new_positions_when_there_is_no_place() {
    // No numbers between the positions.
    assert_eq!(assign_positions(&[Some(5), None, Some(6)]), appended(3));
    assert_eq!(assign_positions(&[None, Some(0)]), appended(2));
    // Not enough numbers for all new children.
    assert_eq!(
        assign_positions(&[Some(5), None, None, None, Some(8)]),
        appended(5)
    );
    assert_eq!(
        assign_positions(&[Some(5), None, None, Some(8)]),
        [5, 6, 7, 8]
    );
    // No numbers after the last position.
    assert_eq!(assign_positions(&[Some(u64::MAX - 1), None]), appended(2));
}

#[test]
fn child_added_before_the_others_many_times_always_has_a_place() {
    let mut positions = appended(1);
    for _ in 0..100 {
        let mut current = vec![None];
        current.extend(positions.iter().copied().map(Some));
        positions = assign_positions(&current);
        assert!(positions.is_sorted_by(|a, b| a < b), "{positions:?}");
    }
    assert_eq!(positions.len(), 101);
}
