use super::*;

const NONE: SelectionModifiers = SelectionModifiers::NONE;
const TOGGLE: SelectionModifiers = SelectionModifiers {
    toggle: true,
    extend: false,
};
const EXTEND: SelectionModifiers = SelectionModifiers {
    toggle: false,
    extend: true,
};
const BOTH: SelectionModifiers = SelectionModifiers {
    toggle: true,
    extend: true,
};

fn state(
    current: Option<usize>,
    selected: impl IntoIterator<Item = usize>,
    anchor: Option<usize>,
) -> ListSelection {
    ListSelection {
        current,
        selected: selected.into_iter().collect(),
        anchor,
    }
}

/// Applies the actions to a list without a current item and a selection.
fn after(is_multi: bool, actions: &[SelectionAction]) -> ListSelection {
    let mut selection = ListSelection::default();
    for action in actions {
        selection.apply(*action, is_multi);
    }
    selection
}

fn press(index: usize, modifiers: SelectionModifiers) -> SelectionAction {
    SelectionAction::Press { index, modifiers }
}

fn move_to(index: usize, modifiers: SelectionModifiers) -> SelectionAction {
    SelectionAction::Move { index, modifiers }
}

#[test]
fn modifiers_are_empty_without_keys() {
    assert!(NONE.is_empty());
    assert!(SelectionModifiers::default().is_empty());
    assert!(!TOGGLE.is_empty());
    assert!(!EXTEND.is_empty());
    assert!(!BOTH.is_empty());
}

// Motions.

#[test]
fn motion_in_empty_list_has_no_target() {
    for motion in [
        Motion::Previous,
        Motion::Next,
        Motion::First,
        Motion::Last,
        Motion::PageUp(3),
        Motion::PageDown(3),
    ] {
        assert_eq!(motion.target(None, 0), None, "{motion:?}");
        assert_eq!(motion.target(Some(0), 0), None, "{motion:?}");
    }
}

#[test]
fn motion_moves_from_current_item() {
    assert_eq!(Motion::Previous.target(Some(2), 5), Some(1));
    assert_eq!(Motion::Next.target(Some(2), 5), Some(3));
    assert_eq!(Motion::First.target(Some(2), 5), Some(0));
    assert_eq!(Motion::Last.target(Some(2), 5), Some(4));
    assert_eq!(Motion::PageUp(2).target(Some(3), 5), Some(1));
    assert_eq!(Motion::PageDown(2).target(Some(1), 5), Some(3));
}

#[test]
fn motion_stops_at_ends_of_list() {
    assert_eq!(Motion::Previous.target(Some(0), 5), Some(0));
    assert_eq!(Motion::Next.target(Some(4), 5), Some(4));
    assert_eq!(Motion::PageUp(3).target(Some(1), 5), Some(0));
    assert_eq!(Motion::PageDown(3).target(Some(3), 5), Some(4));
    assert_eq!(Motion::PageDown(usize::MAX).target(Some(3), 5), Some(4));
    assert_eq!(Motion::Next.target(Some(0), 1), Some(0));
}

#[test]
fn motion_without_current_item_starts_at_end_it_moves_from() {
    assert_eq!(Motion::Next.target(None, 5), Some(0));
    assert_eq!(Motion::First.target(None, 5), Some(0));
    assert_eq!(Motion::PageDown(2).target(None, 5), Some(0));
    assert_eq!(Motion::PageUp(2).target(None, 5), Some(0));
    assert_eq!(Motion::Previous.target(None, 5), Some(4));
    assert_eq!(Motion::Last.target(None, 5), Some(4));
    // A current item that is not in the list is no current item.
    assert_eq!(Motion::Next.target(Some(7), 5), Some(0));
    assert_eq!(Motion::Previous.target(Some(5), 5), Some(4));
}

// Mouse.

#[test]
fn available_target_is_target_when_all_items_are_available() {
    for (motion, current) in [
        (Motion::Previous, Some(2)),
        (Motion::Next, Some(4)),
        (Motion::First, Some(2)),
        (Motion::Last, None),
        (Motion::PageUp(2), Some(3)),
        (Motion::PageDown(9), Some(1)),
    ] {
        assert_eq!(
            motion.available_target(current, 5, |_| true),
            motion.target(current, 5),
            "{motion:?}"
        );
    }
    assert_eq!(Motion::Next.available_target(None, 0, |_| true), None);
}

#[test]
fn available_target_skips_unavailable_items() {
    // Items 0, 2, 3 and 6 are not available.
    let is_available = |index: usize| [1, 4, 5].contains(&index);
    let target = |motion: Motion, current| motion.available_target(current, 7, is_available);
    assert_eq!(target(Motion::Next, Some(1)), Some(4));
    assert_eq!(target(Motion::Previous, Some(4)), Some(1));
    assert_eq!(target(Motion::First, Some(4)), Some(1));
    assert_eq!(target(Motion::Last, Some(1)), Some(5));
    assert_eq!(target(Motion::Next, None), Some(1));
    assert_eq!(target(Motion::Previous, None), Some(5));
    assert_eq!(target(Motion::PageUp(2), None), Some(1));
    // The item further in the direction of the motion is preferred.
    assert_eq!(target(Motion::PageDown(2), Some(1)), Some(4));
    assert_eq!(target(Motion::PageUp(2), Some(5)), Some(1));
    // Otherwise it's the closest item before the target.
    assert_eq!(target(Motion::PageDown(5), Some(1)), Some(5));
    assert_eq!(target(Motion::PageUp(5), Some(5)), Some(1));
    // An unavailable current item can be left.
    assert_eq!(target(Motion::Next, Some(2)), Some(4));
    assert_eq!(target(Motion::Previous, Some(2)), Some(1));
}

#[test]
fn available_target_is_none_when_nothing_is_available_in_direction() {
    let is_available = |index: usize| [1, 4].contains(&index);
    let target = |motion: Motion, current| motion.available_target(current, 6, is_available);
    assert_eq!(target(Motion::Next, Some(4)), None);
    assert_eq!(target(Motion::PageDown(3), Some(4)), None);
    assert_eq!(target(Motion::Previous, Some(1)), None);
    assert_eq!(target(Motion::PageUp(3), Some(1)), None);
    assert_eq!(target(Motion::Previous, Some(0)), None);
    assert_eq!(target(Motion::Next, Some(5)), None);
    for motion in [Motion::Next, Motion::Previous, Motion::First, Motion::Last] {
        assert_eq!(motion.available_target(Some(1), 3, |_| false), None);
        assert_eq!(motion.available_target(None, 3, |_| false), None);
    }
}

#[test]
fn press_selects_only_pressed_item() {
    for is_multi in [false, true] {
        let selection = after(is_multi, &[press(1, NONE), press(3, NONE)]);
        assert_eq!(selection, state(Some(3), [3], Some(3)), "{is_multi}");
    }
}

#[test]
fn press_with_toggle_adds_and_removes_items_of_multi_selection() {
    let mut selection = after(true, &[press(1, NONE), press(3, TOGGLE)]);
    assert_eq!(selection, state(Some(3), [1, 3], Some(3)));
    selection.apply(press(0, TOGGLE), true);
    assert_eq!(selection, state(Some(0), [0, 1, 3], Some(0)));
    selection.apply(press(1, TOGGLE), true);
    assert_eq!(selection, state(Some(1), [0, 3], Some(1)));
    selection.apply(press(0, TOGGLE), true);
    selection.apply(press(3, TOGGLE), true);
    assert_eq!(selection, state(Some(3), [], Some(3)));
}

#[test]
fn press_with_toggle_selects_or_deselects_item_of_single_selection() {
    let mut selection = after(false, &[press(1, NONE), press(3, TOGGLE)]);
    assert_eq!(selection, state(Some(3), [3], Some(3)));
    selection.apply(press(3, TOGGLE), false);
    assert_eq!(selection, state(Some(3), [], Some(3)));
    selection.apply(press(3, TOGGLE), false);
    assert_eq!(selection, state(Some(3), [3], Some(3)));
    // Extending is not possible, so the other modifier is ignored.
    selection.apply(press(3, BOTH), false);
    assert_eq!(selection, state(Some(3), [], Some(3)));
}

#[test]
fn press_with_extend_selects_range_from_anchor() {
    let mut selection = after(true, &[press(2, NONE), press(4, EXTEND)]);
    assert_eq!(selection, state(Some(4), [2, 3, 4], Some(2)));
    // The anchor stays, so the range is replaced.
    selection.apply(press(0, EXTEND), true);
    assert_eq!(selection, state(Some(0), [0, 1, 2], Some(2)));
    selection.apply(press(2, EXTEND), true);
    assert_eq!(selection, state(Some(2), [2], Some(2)));
}

#[test]
fn press_with_extend_replaces_other_selected_items() {
    let actions = [press(0, NONE), press(5, TOGGLE), press(7, EXTEND)];
    assert_eq!(after(true, &actions), state(Some(7), [5, 6, 7], Some(5)));
}

#[test]
fn press_with_both_modifiers_adds_range_from_anchor() {
    let actions = [press(0, NONE), press(5, TOGGLE), press(7, BOTH)];
    assert_eq!(after(true, &actions), state(Some(7), [0, 5, 6, 7], Some(5)));
}

#[test]
fn press_with_extend_without_anchor_starts_at_current_or_pressed_item() {
    assert_eq!(
        after(true, &[press(3, EXTEND)]),
        state(Some(3), [3], Some(3))
    );
    let mut selection = state(Some(1), [], None);
    selection.apply(press(3, EXTEND), true);
    assert_eq!(selection, state(Some(3), [1, 2, 3], Some(1)));
}

#[test]
fn press_with_extend_is_plain_press_in_single_selection() {
    let selection = after(false, &[press(1, NONE), press(3, EXTEND)]);
    assert_eq!(selection, state(Some(3), [3], Some(3)));
}

#[test]
fn press_outside_clears_multi_selection_only() {
    let mut selection = after(true, &[press(1, NONE), press(3, TOGGLE)]);
    for modifiers in [TOGGLE, EXTEND, BOTH] {
        selection.apply(SelectionAction::PressOutside { modifiers }, true);
        assert_eq!(selection, state(Some(3), [1, 3], Some(3)), "{modifiers:?}");
    }
    selection.apply(SelectionAction::PressOutside { modifiers: NONE }, true);
    assert_eq!(selection, state(Some(3), [], Some(3)));

    let mut selection = after(false, &[press(1, NONE)]);
    selection.apply(SelectionAction::PressOutside { modifiers: NONE }, false);
    assert_eq!(selection, state(Some(1), [1], Some(1)));
}

#[test]
fn drag_selects_range_from_pressed_item() {
    let drag = |index| SelectionAction::Drag { index };
    let mut selection = after(true, &[press(0, NONE), press(3, TOGGLE), drag(5)]);
    assert_eq!(selection, state(Some(5), [3, 4, 5], Some(3)));
    selection.apply(drag(1), true);
    assert_eq!(selection, state(Some(1), [1, 2, 3], Some(3)));
}

#[test]
fn drag_moves_single_selection() {
    let actions = [press(2, NONE), SelectionAction::Drag { index: 4 }];
    assert_eq!(after(false, &actions), state(Some(4), [4], Some(4)));
}

// Keyboard.

#[test]
fn move_selects_only_new_current_item() {
    for is_multi in [false, true] {
        let actions = [press(1, NONE), press(3, TOGGLE), move_to(4, NONE)];
        assert_eq!(
            after(is_multi, &actions),
            state(Some(4), [4], Some(4)),
            "{is_multi}"
        );
    }
}

#[test]
fn move_with_toggle_only_changes_current_item() {
    for is_multi in [false, true] {
        let actions = [press(1, NONE), move_to(2, TOGGLE), move_to(3, TOGGLE)];
        assert_eq!(
            after(is_multi, &actions),
            state(Some(3), [1], Some(1)),
            "{is_multi}"
        );
    }
}

#[test]
fn move_with_extend_selects_range_from_anchor() {
    let mut selection = after(true, &[press(2, NONE), move_to(3, EXTEND)]);
    assert_eq!(selection, state(Some(3), [2, 3], Some(2)));
    selection.apply(move_to(4, EXTEND), true);
    assert_eq!(selection, state(Some(4), [2, 3, 4], Some(2)));
    selection.apply(move_to(0, EXTEND), true);
    assert_eq!(selection, state(Some(0), [0, 1, 2], Some(2)));
    // With both modifiers, the other selected items stay.
    selection.apply(move_to(4, BOTH), true);
    assert_eq!(selection, state(Some(4), [0, 1, 2, 3, 4], Some(2)));
}

#[test]
fn move_with_extend_is_plain_move_in_single_selection() {
    let actions = [press(1, NONE), move_to(3, EXTEND)];
    assert_eq!(after(false, &actions), state(Some(3), [3], Some(3)));
}

#[test]
fn make_current_only_sets_missing_current_item() {
    let make = SelectionAction::MakeCurrent { index: 0 };
    assert_eq!(after(true, &[make]), state(Some(0), [], None));
    assert_eq!(
        after(true, &[press(2, NONE), make]),
        state(Some(2), [2], Some(2))
    );
}

#[test]
fn select_current_does_nothing_without_current_item() {
    for toggle in [false, true] {
        let actions = [SelectionAction::SelectCurrent { toggle }];
        assert_eq!(after(true, &actions), ListSelection::default());
    }
}

#[test]
fn select_current_adds_item_to_multi_selection() {
    let select = SelectionAction::SelectCurrent { toggle: false };
    let actions = [press(1, NONE), move_to(3, TOGGLE), select];
    let mut selection = after(true, &actions);
    assert_eq!(selection, state(Some(3), [1, 3], Some(3)));
    // It stays selected.
    selection.apply(select, true);
    assert_eq!(selection, state(Some(3), [1, 3], Some(3)));
}

#[test]
fn select_current_replaces_single_selection() {
    let select = SelectionAction::SelectCurrent { toggle: false };
    let actions = [press(1, NONE), move_to(3, TOGGLE), select];
    assert_eq!(after(false, &actions), state(Some(3), [3], Some(3)));
}

#[test]
fn select_current_with_toggle_changes_whether_item_is_selected() {
    let toggle = SelectionAction::SelectCurrent { toggle: true };
    let mut selection = after(true, &[press(1, NONE), move_to(3, TOGGLE), toggle]);
    assert_eq!(selection, state(Some(3), [1, 3], Some(3)));
    selection.apply(toggle, true);
    assert_eq!(selection, state(Some(3), [1], Some(3)));

    let mut selection = after(false, &[press(1, NONE), move_to(3, TOGGLE), toggle]);
    assert_eq!(selection, state(Some(3), [3], Some(3)));
    selection.apply(toggle, false);
    assert_eq!(selection, state(Some(3), [], Some(3)));
}

#[test]
fn toggled_item_is_anchor_of_next_range() {
    let toggle = SelectionAction::SelectCurrent { toggle: true };
    let actions = [
        press(0, NONE),
        move_to(3, TOGGLE),
        toggle,
        move_to(5, EXTEND),
    ];
    assert_eq!(after(true, &actions), state(Some(5), [3, 4, 5], Some(3)));
}

#[test]
fn select_all_selects_all_items_of_multi_selection() {
    let all = SelectionAction::SelectAll { count: 4 };
    assert_eq!(
        after(true, &[press(2, NONE), all]),
        state(Some(2), [0, 1, 2, 3], Some(2))
    );
    assert_eq!(after(true, &[all]), state(None, [0, 1, 2, 3], None));
    assert_eq!(
        after(false, &[press(2, NONE), all]),
        state(Some(2), [2], Some(2))
    );
    let none = SelectionAction::SelectAll { count: 0 };
    assert_eq!(after(true, &[none]), ListSelection::default());
}

// Assistive technologies.

#[test]
fn replace_selects_only_item() {
    for is_multi in [false, true] {
        let actions = [
            press(1, NONE),
            press(2, TOGGLE),
            SelectionAction::Replace { index: 4 },
        ];
        assert_eq!(
            after(is_multi, &actions),
            state(Some(4), [4], Some(4)),
            "{is_multi}"
        );
    }
}

#[test]
fn add_and_remove_change_one_item() {
    let add = |index| SelectionAction::Add { index };
    let remove = |index| SelectionAction::Remove { index };
    let mut selection = after(true, &[add(1), add(4), add(2)]);
    assert_eq!(selection, state(Some(2), [1, 2, 4], Some(2)));
    selection.apply(remove(4), true);
    assert_eq!(selection, state(Some(4), [1, 2], Some(4)));
    // An item that is not selected stays so.
    selection.apply(remove(0), true);
    assert_eq!(selection, state(Some(0), [1, 2], Some(0)));

    let mut selection = after(false, &[add(1), add(4)]);
    assert_eq!(selection, state(Some(4), [4], Some(4)));
    selection.apply(remove(1), false);
    assert_eq!(selection, state(Some(1), [4], Some(1)));
    selection.apply(remove(4), false);
    assert_eq!(selection, state(Some(4), [], Some(4)));
}
