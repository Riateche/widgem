//! How the current item and the selection of a list change when the user
//! does something. It works with the indexes of the items, so it doesn't depend
//! on the widgets.

use std::{cmp::min, collections::BTreeSet};

#[cfg(test)]
mod tests;

/// The modifier keys that change what a click or a key does to the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct SelectionModifiers {
    /// The item is added to the selection or removed from it instead of replacing it:
    /// Ctrl (Cmd on macOS) is held down.
    pub toggle: bool,
    /// The items between the anchor and the item are selected: Shift is held down.
    pub extend: bool,
}

impl SelectionModifiers {
    pub(super) const NONE: Self = Self {
        toggle: false,
        extend: false,
    };

    pub(super) fn is_empty(self) -> bool {
        self == Self::NONE
    }
}

/// Something that the user does to a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionAction {
    /// The mouse button is pressed on an item.
    Press {
        index: usize,
        modifiers: SelectionModifiers,
    },
    /// The mouse button is pressed where there are no items.
    PressOutside { modifiers: SelectionModifiers },
    /// The pointer is moved to an item with the mouse button held down.
    Drag { index: usize },
    /// A key moves the current item to this item.
    Move {
        index: usize,
        modifiers: SelectionModifiers,
    },
    /// The item becomes current if there is no current item. The selection stays.
    MakeCurrent { index: usize },
    /// The key that selects the current item is pressed. If `toggle` is `true`,
    /// it deselects the item that is selected.
    SelectCurrent { toggle: bool },
    /// All items are selected. `count` is the number of the items.
    SelectAll { count: usize },
    /// The item becomes current and the only selected one.
    Replace { index: usize },
    /// The item becomes current and selected.
    Add { index: usize },
    /// The item becomes current and not selected.
    Remove { index: usize },
}

/// Where a key moves the current item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Previous,
    Next,
    First,
    Last,
    /// Up by this number of items.
    PageUp(usize),
    /// Down by this number of items.
    PageDown(usize),
}

impl Motion {
    /// Returns the index of the item that becomes current in a list of `count` items
    /// whose current item is `current`. The ends of the list are not passed.
    /// Without a current item, a motion towards the start goes to the last item
    /// and any other motion goes to the first one. `None` if there are no items.
    pub(super) fn target(self, current: Option<usize>, count: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        let current = current.filter(|current| *current < count);
        let Some(current) = current else {
            return match self {
                Self::Previous | Self::Last => Some(last),
                Self::Next | Self::First | Self::PageUp(_) | Self::PageDown(_) => Some(0),
            };
        };
        Some(match self {
            Self::Previous => current.saturating_sub(1),
            Self::Next => min(current + 1, last),
            Self::First => 0,
            Self::Last => last,
            Self::PageUp(step) => current.saturating_sub(step),
            Self::PageDown(step) => min(current.saturating_add(step), last),
        })
    }

    /// Like `target`, but the current item only becomes an item for which
    /// `is_available` returns `true` (e.g. one that is not disabled).
    ///
    /// If the target is not available, it's the closest available item
    /// further in the direction of the motion, or else the closest one between
    /// the target and the current item. `None` if there is no such item:
    /// the current item stays.
    pub(super) fn available_target(
        self,
        current: Option<usize>,
        count: usize,
        is_available: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let target = self.target(current, count)?;
        let current = current.filter(|current| *current < count);
        let is_available = |index: &usize| is_available(*index);
        match self {
            Self::Next | Self::First | Self::PageDown(_) => {
                (target..count).find(is_available).or_else(|| {
                    let start = current.map_or(0, |current| current + 1);
                    (start..target).rev().find(is_available)
                })
            }
            Self::Previous | Self::Last | Self::PageUp(_) => {
                (0..=target).rev().find(is_available).or_else(|| {
                    let end = current.unwrap_or(count);
                    (target + 1..end).find(is_available)
                })
            }
        }
    }
}

/// The current item and the selected items of a list, as indexes of the items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct ListSelection {
    pub current: Option<usize>,
    pub selected: BTreeSet<usize>,
    /// The item that a range of items is selected from when the selection is extended:
    /// the last item that the user has selected or deselected by itself.
    pub anchor: Option<usize>,
}

impl ListSelection {
    /// Changes the state as the action asks. `is_multi` is whether multiple items
    /// can be selected. If they cannot, the actions that would select a range
    /// select the item.
    pub(super) fn apply(&mut self, action: SelectionAction, is_multi: bool) {
        match action {
            SelectionAction::Press { index, modifiers } => {
                if modifiers.toggle && !(is_multi && modifiers.extend) {
                    self.toggle(index, is_multi);
                } else if modifiers.extend && is_multi {
                    self.select_range(index, modifiers.toggle);
                } else {
                    self.select_only(index);
                }
            }
            SelectionAction::PressOutside { modifiers } => {
                if is_multi && modifiers.is_empty() {
                    self.selected.clear();
                }
            }
            SelectionAction::Drag { index } => {
                if is_multi {
                    self.select_range(index, false);
                } else {
                    self.select_only(index);
                }
            }
            SelectionAction::Move { index, modifiers } => {
                if modifiers.extend && is_multi {
                    self.select_range(index, modifiers.toggle);
                } else if modifiers.toggle {
                    self.current = Some(index);
                } else {
                    self.select_only(index);
                }
            }
            SelectionAction::MakeCurrent { index } => {
                if self.current.is_none() {
                    self.current = Some(index);
                }
            }
            SelectionAction::SelectCurrent { toggle } => {
                let Some(current) = self.current else {
                    return;
                };
                if toggle {
                    self.toggle(current, is_multi);
                } else {
                    self.add(current, is_multi);
                }
            }
            SelectionAction::SelectAll { count } => {
                if is_multi {
                    self.selected = (0..count).collect();
                }
            }
            SelectionAction::Replace { index } => self.select_only(index),
            SelectionAction::Add { index } => self.add(index, is_multi),
            SelectionAction::Remove { index } => {
                self.selected.remove(&index);
                self.current = Some(index);
                self.anchor = Some(index);
            }
        }
    }

    /// Makes the item current and the only selected one.
    fn select_only(&mut self, index: usize) {
        self.selected = BTreeSet::from([index]);
        self.current = Some(index);
        self.anchor = Some(index);
    }

    /// Makes the item current and selected. The other items stay selected
    /// if multiple items can be selected.
    fn add(&mut self, index: usize, is_multi: bool) {
        if !is_multi {
            self.selected.clear();
        }
        self.selected.insert(index);
        self.current = Some(index);
        self.anchor = Some(index);
    }

    /// Makes the item current and changes whether it's selected.
    fn toggle(&mut self, index: usize, is_multi: bool) {
        if self.selected.contains(&index) {
            self.selected.remove(&index);
            self.current = Some(index);
            self.anchor = Some(index);
        } else {
            self.add(index, is_multi);
        }
    }

    /// Makes the item current and selects the items from the anchor to it.
    /// The other items stay selected only if `keep` is `true`. Without an anchor,
    /// the range starts at the item that was current, or at the item itself.
    fn select_range(&mut self, index: usize, keep: bool) {
        let anchor = self.anchor.or(self.current).unwrap_or(index);
        if !keep {
            self.selected.clear();
        }
        let (first, last) = if anchor <= index {
            (anchor, index)
        } else {
            (index, anchor)
        };
        self.selected.extend(first..=last);
        self.current = Some(index);
        self.anchor = Some(anchor);
    }
}
