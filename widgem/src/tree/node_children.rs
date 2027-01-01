//! Children of a persistent widget and their order.

use {super::WidgetId, crate::key::Key, std::collections::BTreeMap};

#[cfg(test)]
use std::collections::btree_map;

#[cfg(test)]
mod tests;

/// Distance between the positions of adjacent children where nothing
/// has been inserted between them.
const POSITION_GAP: u64 = 1 << 32;

/// A child of a persistent widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChildEntry {
    pub(super) id: WidgetId,
    /// Where the child is in `NodeChildren::ordered`.
    pub(super) position: u64,
}

/// Children of a persistent widget.
///
/// The children are in the order of the widgets that `build` of the widget
/// has returned: by their sorting keys (see `Widget::with_sorting_key`),
/// and the children with the same sorting key are in the order in which
/// they were added to the output.
///
/// Each child has a position: a number that is greater than the positions
/// of the children before it. The position of a child is only changed
/// when the child is moved relative to the children that stay
/// (see `assign_positions`), not when other children are added or removed.
#[derive(Debug, Default)]
pub(crate) struct NodeChildren {
    pub(super) by_key: BTreeMap<Key, ChildEntry>,
    /// The same children with their keys, by position.
    pub(super) ordered: BTreeMap<u64, (Key, WidgetId)>,
}

impl NodeChildren {
    pub(crate) fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    /// The child with the specified key.
    pub(crate) fn get(&self, key: &Key) -> Option<&WidgetId> {
        self.by_key.get(key).map(|entry| &entry.id)
    }

    /// The keys of the children, in the order of the children.
    #[cfg(test)]
    pub(crate) fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> {
        self.ordered.values().map(|(key, _)| key)
    }

    /// The children in their order.
    pub(crate) fn values(&self) -> impl DoubleEndedIterator<Item = &WidgetId> + Clone {
        self.ordered.values().map(|(_, id)| id)
    }

    /// The keys of the children with the children, in the order of the children.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = (&Key, &WidgetId)> {
        self.ordered.values().map(|(key, id)| (key, id))
    }

    /// Adds a child after the other children. Returns `false` and does nothing
    /// if a child with this key already exists.
    #[cfg(test)]
    pub(super) fn insert(&mut self, key: Key, id: WidgetId) -> bool {
        let btree_map::Entry::Vacant(entry) = self.by_key.entry(key) else {
            return false;
        };
        let last = self.ordered.last_key_value().map(|(position, _)| *position);
        let position = last.unwrap_or(0) + POSITION_GAP;
        self.ordered.insert(position, (entry.key().clone(), id));
        entry.insert(ChildEntry { id, position });
        true
    }

    /// Removes the child with the specified key.
    #[cfg(test)]
    pub(super) fn remove(&mut self, key: &Key) {
        if let Some(entry) = self.by_key.remove(key) {
            self.ordered.remove(&entry.position);
        }
    }
}

/// Chooses the positions of the children of a widget (see `NodeChildren`).
///
/// `current` has an item for each child, in the new order of the children:
/// the position that the child has now, or `None` for a new child.
/// Returns the new positions in the same order; they are increasing.
///
/// As many children as possible keep their positions: the longest sequence
/// of children that are in the same order as before. The other children
/// get positions between the positions of their neighbors. If there are
/// no numbers left between them, all children get new positions.
pub(super) fn assign_positions(current: &[Option<u64>]) -> Vec<u64> {
    let kept = longest_increasing(current);
    let mut positions = Vec::with_capacity(current.len());
    let mut index = 0;
    while index < current.len() {
        if kept[index] {
            positions.extend(current[index]);
            index += 1;
            continue;
        }
        // The children from `index` to `end` get positions between `before` and `after`.
        let end = (index..current.len())
            .find(|index| kept[*index])
            .unwrap_or(current.len());
        let count = (end - index) as u64;
        let before = positions.last().copied();
        let after = current.get(end).copied().flatten();
        let step = match after {
            Some(after) => (after - before.unwrap_or(0)) / (count + 1),
            None => POSITION_GAP,
        };
        let last = step
            .checked_mul(count)
            .and_then(|offset| before.unwrap_or(0).checked_add(offset));
        if step == 0 || last.is_none() {
            return (1..=current.len() as u64)
                .map(|number| number * POSITION_GAP)
                .collect();
        }
        positions.extend((1..=count).map(|number| before.unwrap_or(0) + number * step));
        index = end;
    }
    positions
}

/// Marks the items of one of the longest increasing subsequences of the values.
fn longest_increasing(values: &[Option<u64>]) -> Vec<bool> {
    // `tails[len - 1]` is the index of the smallest value that ends
    // an increasing subsequence of length `len`.
    let mut tails: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; values.len()];
    for (index, value) in values.iter().enumerate() {
        let Some(value) = value else {
            continue;
        };
        let len = tails.partition_point(|tail| values[*tail] < Some(*value));
        previous[index] = len.checked_sub(1).map(|len| tails[len]);
        if len == tails.len() {
            tails.push(index);
        } else {
            tails[len] = index;
        }
    }
    let mut marks = vec![false; values.len()];
    let mut next = tails.last().copied();
    while let Some(index) = next {
        marks[index] = true;
        next = previous[index];
    }
    marks
}

/// Position of a widget in its window: the position of each widget
/// on the way from the window to the widget among the children of its parent
/// (see `NodeChildren`), without the window itself.
///
/// The order of the paths is the order of the widgets in the tree: a widget
/// goes before the widgets it contains, and the children of a widget go
/// in their order (see `NodeChildren`). Unlike a `KeyPath`, it changes
/// when the widget or one of the widgets that contain it is moved
/// (see `Change::Moved`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OrderPath(Vec<u64>);

impl From<Vec<u64>> for OrderPath {
    fn from(keys: Vec<u64>) -> Self {
        Self(keys)
    }
}
