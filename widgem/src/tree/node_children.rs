//! Children of a persistent widget and their order.

use {
    super::WidgetId,
    crate::{children::OrderKey, key::Key},
    std::collections::{BTreeMap, btree_map},
};

/// A child of a persistent widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChildEntry {
    pub(super) id: WidgetId,
    /// The sorting key that the child has in `NodeChildren::ordered`.
    pub(super) sorting_key: Option<Key>,
}

/// Children of a persistent widget.
///
/// The children are ordered by their sorting keys (see `Widget::with_sorting_key`),
/// and the children with the same sorting key are ordered by key.
#[derive(Debug, Default)]
pub(crate) struct NodeChildren {
    pub(super) by_key: BTreeMap<Key, ChildEntry>,
    /// The same children in their order.
    pub(super) ordered: BTreeMap<OrderKey, WidgetId>,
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
        self.ordered.keys().map(|(_, key)| key)
    }

    /// The children in their order.
    pub(crate) fn values(&self) -> btree_map::Values<'_, OrderKey, WidgetId> {
        self.ordered.values()
    }

    /// The keys of the children with the children, in the order of the children.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = (&Key, &WidgetId)> {
        self.ordered.iter().map(|((_, key), id)| (key, id))
    }

    /// Adds a child. Returns `false` and does nothing if a child with this key
    /// already exists.
    #[cfg(test)]
    pub(super) fn insert(&mut self, key: Key, sorting_key: Option<Key>, id: WidgetId) -> bool {
        let btree_map::Entry::Vacant(entry) = self.by_key.entry(key) else {
            return false;
        };
        self.ordered
            .insert((sorting_key.clone(), entry.key().clone()), id);
        entry.insert(ChildEntry { id, sorting_key });
        true
    }

    /// Removes the child with the specified key.
    #[cfg(test)]
    pub(super) fn remove(&mut self, key: &Key) {
        if let Some(entry) = self.by_key.remove(key) {
            self.ordered.remove(&(entry.sorting_key, key.clone()));
        }
    }
}

/// Position of a widget in its window: the sorting key and the key of each widget
/// on the way from the window to the widget, without the window itself.
///
/// The order of the paths is the order of the widgets in the tree: a widget
/// goes before the widgets it contains, and the children of a widget go
/// in their order (see `NodeChildren`). Unlike a `KeyPath`, it changes
/// when the widget or one of the widgets that contain it is moved
/// (see `Change::Moved`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OrderPath(Vec<OrderKey>);

impl From<Vec<OrderKey>> for OrderPath {
    fn from(keys: Vec<OrderKey>) -> Self {
        Self(keys)
    }
}
