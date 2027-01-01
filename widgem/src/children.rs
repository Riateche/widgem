//! Keyed collection of child widgets.

use {
    crate::{
        key::Key,
        widget::{UpdateFlags, WidgetArc},
    },
    anyhow::bail,
    std::{
        collections::{BTreeMap, btree_map},
        fmt::{self, Debug},
        sync::Arc,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Position of a child among its siblings: its sorting key, then its key.
/// See `Widget::with_sorting_key`.
pub(crate) type OrderKey = (Option<Key>, Key);

#[derive(Clone, Default)]
struct Inner {
    by_key: BTreeMap<Key, WidgetArc>,
    /// The same widgets in their order.
    ordered: BTreeMap<OrderKey, WidgetArc>,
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
/// and the children with the same sorting key are ordered by key. Auto keys
/// go before all other keys, so the children without a key are in the order
/// in which they were added; that order does not matter for the other children.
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
    /// The position of the child is decided by the sorting key that `widget` has now.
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
                let order_key = (widget.common().sorting_key().cloned(), entry.key().clone());
                inner.ordered.insert(order_key, widget.clone());
                entry.insert(widget);
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.0.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.by_key.is_empty()
    }

    /// Iterates over the children in their order: by sorting key, then by key.
    pub fn iter(&self) -> Iter<'_> {
        Iter(self.0.ordered.iter())
    }

    /// Iterates over the children in the order of their keys, ignoring the sorting keys.
    pub(crate) fn iter_by_key(&self) -> btree_map::Iter<'_, Key, WidgetArc> {
        self.0.by_key.iter()
    }

    /// Iterates over the keys in the order of the children: by sorting key, then by key.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> + ExactSizeIterator {
        self.iter().map(|(key, _)| key)
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.0.by_key.contains_key(key)
    }

    /// Returns the child with the specified key.
    pub fn get(&self, key: &Key) -> Option<&WidgetArc> {
        self.0.by_key.get(key)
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
pub struct Iter<'a>(btree_map::Iter<'a, OrderKey, WidgetArc>);

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a Key, &'a WidgetArc);

    fn next(&mut self) -> Option<Self::Item> {
        let ((_, key), widget) = self.0.next()?;
        Some((key, widget))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let ((_, key), widget) = self.0.next_back()?;
        Some((key, widget))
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
