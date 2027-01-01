//! Keyed collection of child widgets.

use {
    crate::{
        key::Key,
        widget::{UpdateFlags, WidgetArc},
    },
    anyhow::bail,
    std::{
        collections::{BTreeMap, BTreeSet, btree_map, btree_set},
        fmt::{self, Debug},
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Position of a child among its siblings: its sorting key, then its index in `Inner::items`.
/// See `Widget::with_sorting_key`.
type OrderKey = (Option<Key>, usize);

#[derive(Clone, Default)]
struct Inner {
    /// The children with their keys, in the order in which they were added.
    items: Vec<(Key, WidgetArc)>,
    /// Indexes of the children in `items`.
    by_key: BTreeMap<Key, usize>,
    /// Positions of the children, in the order of the children.
    ordered: BTreeSet<OrderKey>,
    /// Number of the children that were added without a key.
    auto_count: usize,
}

/// Child widgets with unique keys.
///
/// The key of a child is the key of the widget (see `Widget::with_key`).
/// A widget without a key gets an auto key: the number of the widgets
/// without a key that were added before it (see `Key`).
///
/// The children are ordered by their sorting keys (see `Widget::with_sorting_key`),
/// and the children with the same sorting key are in the order in which
/// they were added. A widget has no sorting key by default, so the children
/// are in the order in which they were added unless sorting keys are used.
/// The keys of the children do not affect their order.
///
/// This is a plain value stored in a property of a container widget.
///
/// Cloning is cheap: the copies share the same storage.
/// Adding a child to a value that shares its storage copies the storage first.
#[derive(Clone, Default)]
pub struct Children(Arc<Inner>);

impl Children {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child with the key of `widget`, or with the next auto key
    /// if it has no key. Returns an error if a child with this key already exists.
    ///
    /// The child goes after the children that have the same sorting key
    /// as `widget` has now.
    pub fn add(&mut self, widget: WidgetArc) -> anyhow::Result<()> {
        match widget.common().key() {
            Some(key) => {
                let key = key.clone();
                self.insert(key, widget)
            }
            None => {
                let key = Key::auto(self.0.auto_count);
                self.insert(key, widget)?;
                Arc::make_mut(&mut self.0).auto_count += 1;
                Ok(())
            }
        }
    }

    /// Adds a child with the specified key. Returns an error if a child
    /// with this key already exists.
    ///
    /// This is for a widget that has a fixed place for a widget it was given
    /// (e.g. the content of `ScrollArea`). The key of `widget` has no effect;
    /// a warning is logged if it has one.
    pub(crate) fn add_with_key(
        &mut self,
        key: impl Into<Key>,
        widget: WidgetArc,
    ) -> anyhow::Result<()> {
        let key = key.into();
        if let Some(ignored) = widget.common().key() {
            warn!(%ignored, used = %key, "the key of the widget has no effect here");
        }
        self.insert(key, widget)
    }

    fn insert(&mut self, key: Key, widget: WidgetArc) -> anyhow::Result<()> {
        let inner = Arc::make_mut(&mut self.0);
        match inner.by_key.entry(key) {
            btree_map::Entry::Occupied(entry) => {
                bail!("duplicate child key {}", entry.key())
            }
            btree_map::Entry::Vacant(entry) => {
                let index = inner.items.len();
                inner
                    .ordered
                    .insert((widget.common().sorting_key().cloned(), index));
                inner.items.push((entry.key().clone(), widget));
                entry.insert(index);
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.0.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.items.is_empty()
    }

    /// Iterates over the children in their order: by sorting key, then in the order
    /// in which they were added.
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            positions: self.0.ordered.iter(),
            items: &self.0.items,
        }
    }

    /// Iterates over the children in the order of their keys.
    pub(crate) fn iter_by_key(&self) -> impl Iterator<Item = (&Key, &WidgetArc)> {
        let items = &self.0.items;
        self.0
            .by_key
            .iter()
            .map(|(key, index)| (key, &items[*index].1))
    }

    /// Iterates over the children in the order in which they were added,
    /// ignoring the sorting keys.
    ///
    /// Adding the children to another collection in this order gives them
    /// the same keys (including the auto keys) and the same order there.
    pub(crate) fn iter_in_insertion_order(
        &self,
    ) -> impl DoubleEndedIterator<Item = (&Key, &WidgetArc)> + ExactSizeIterator {
        self.0.items.iter().map(|(key, widget)| (key, widget))
    }

    /// Iterates over the keys in the order of the children (see `iter`).
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> + ExactSizeIterator {
        self.iter().map(|(key, _)| key)
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.0.by_key.contains_key(key)
    }

    /// Returns the child with the specified key.
    pub fn get(&self, key: &Key) -> Option<&WidgetArc> {
        let index = *self.0.by_key.get(key)?;
        Some(&self.0.items[index].1)
    }

    /// Replaces `self` with `new` unless they share the same storage or are both empty.
    /// Returns `UpdateFlags::data_modified` if `self` was replaced.
    ///
    /// This is a helper for implementing `Widget::update`. Non-empty children that do not
    /// share the storage are considered different without comparing the widgets.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        if self.ptr_eq(new) || (self.is_empty() && new.is_empty()) {
            return UpdateFlags::empty();
        }
        *self = new.clone();
        UpdateFlags::data_modified
    }

    /// Returns `true` if `self` and `other` share the same storage,
    /// i.e. one of them is an unmodified clone of the other.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Formats as a map from keys to widgets, in the order of the children:
/// `{ a: Text { .. }, b: Text { .. } }`.
impl Debug for Children {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() || self.is_empty() {
            let mut map = f.debug_map();
            for (key, widget) in self.iter() {
                map.entry(&format_args!("{key}"), widget);
            }
            return map.finish();
        }
        // Unlike `debug_map`, put spaces inside the braces, like structs do.
        f.write_str("{ ")?;
        for (index, (key, widget)) in self.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{key}: {widget:?}")?;
        }
        f.write_str(" }")
    }
}

/// Iterator over the keys and the widgets of `Children`, in the order of the children.
#[derive(Clone)]
pub struct Iter<'a> {
    positions: btree_set::Iter<'a, OrderKey>,
    items: &'a [(Key, WidgetArc)],
}

impl<'a> Iter<'a> {
    fn item(&self, position: &OrderKey) -> (&'a Key, &'a WidgetArc) {
        let (key, widget) = &self.items[position.1];
        (key, widget)
    }
}

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a Key, &'a WidgetArc);

    fn next(&mut self) -> Option<Self::Item> {
        let position = self.positions.next()?;
        Some(self.item(position))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.positions.size_hint()
    }
}

impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let position = self.positions.next_back()?;
        Some(self.item(position))
    }
}

impl ExactSizeIterator for Iter<'_> {}

impl<'a> IntoIterator for &'a Children {
    type Item = (&'a Key, &'a WidgetArc);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
