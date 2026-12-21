//! Keyed collection of child widgets.

use {
    crate::declarative::{
        key::Key,
        widget::{UpdateFlags, WidgetArc},
    },
    anyhow::bail,
    std::{
        collections::{BTreeMap, btree_map},
        fmt::{self, Debug},
        sync::Arc,
    },
};

#[cfg(test)]
mod tests;

/// Child widgets with unique keys.
///
/// The children are ordered by key; the order in which they were added does not matter.
///
/// This is a plain value stored in a property of a container widget.
///
/// Cloning is cheap: the copies share the same storage.
/// Adding a child to a value that shares its storage copies the storage first.
#[derive(Clone, Default)]
pub struct Children(Arc<BTreeMap<Key, WidgetArc>>);

impl Children {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn add(&mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<()> {
        match Arc::make_mut(&mut self.0).entry(key.into()) {
            btree_map::Entry::Occupied(entry) => {
                bail!("duplicate child key {}", entry.key())
            }
            btree_map::Entry::Vacant(entry) => {
                entry.insert(widget);
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterates over the children in the order of their keys.
    pub fn iter(&self) -> btree_map::Iter<'_, Key, WidgetArc> {
        self.0.iter()
    }

    /// Iterates over the keys in ascending order.
    pub fn keys(&self) -> btree_map::Keys<'_, Key, WidgetArc> {
        self.0.keys()
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.0.contains_key(key)
    }

    /// Returns the child with the specified key.
    pub fn get(&self, key: &Key) -> Option<&WidgetArc> {
        self.0.get(key)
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

/// Formats as a map from keys to widgets: `{ a: Text { .. }, b: Text { .. } }`.
impl Debug for Children {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() || self.0.is_empty() {
            let mut map = f.debug_map();
            for (key, widget) in self.0.iter() {
                map.entry(&format_args!("{key}"), widget);
            }
            return map.finish();
        }
        // Unlike `debug_map`, put spaces inside the braces, like structs do.
        f.write_str("{ ")?;
        for (index, (key, widget)) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{key}: {widget:?}")?;
        }
        f.write_str(" }")
    }
}

impl<'a> IntoIterator for &'a Children {
    type Item = (&'a Key, &'a WidgetArc);
    type IntoIter = btree_map::Iter<'a, Key, WidgetArc>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
