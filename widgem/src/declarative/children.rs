//! Keyed collection of child widgets.

use {
    crate::declarative::{key::Key, widget::WidgetBox},
    anyhow::bail,
    std::{
        collections::{btree_map, BTreeMap},
        fmt::{self, Debug},
        mem,
    },
};

#[cfg(test)]
mod tests;

/// Child widgets with unique keys.
///
/// The children are ordered by key; the order in which they were added does not matter.
///
/// This is a plain value stored in a property of a container widget.
#[derive(Clone, Default)]
pub struct Children(BTreeMap<Key, WidgetBox>);

impl Children {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn add(&mut self, key: impl Into<Key>, widget: WidgetBox) -> anyhow::Result<()> {
        match self.0.entry(key.into()) {
            btree_map::Entry::Occupied(entry) => {
                bail!("duplicate child key {:?}", entry.key().as_str())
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
    pub fn iter(&self) -> btree_map::Iter<'_, Key, WidgetBox> {
        self.0.iter()
    }

    /// Iterates over the keys in ascending order.
    pub fn keys(&self) -> btree_map::Keys<'_, Key, WidgetBox> {
        self.0.keys()
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.0.contains_key(key)
    }

    /// Returns the child with the specified key.
    pub fn get(&self, key: &Key) -> Option<&WidgetBox> {
        self.0.get(key)
    }

    /// Moves all children out, leaving `self` empty.
    pub fn take(&mut self) -> Self {
        mem::take(self)
    }
}

/// Formats as a map from keys to widgets.
impl Debug for Children {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.0.iter().map(|(key, widget)| (key.as_str(), widget)))
            .finish()
    }
}

impl IntoIterator for Children {
    type Item = (Key, WidgetBox);
    type IntoIter = btree_map::IntoIter<Key, WidgetBox>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a Children {
    type Item = (&'a Key, &'a WidgetBox);
    type IntoIter = btree_map::Iter<'a, Key, WidgetBox>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
