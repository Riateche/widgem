//! Keyed list of child widgets.

use {
    crate::declarative::{key::Key, widget::WidgetBox},
    anyhow::bail,
    std::{
        collections::{hash_map::Entry, HashMap},
        mem, slice, vec,
    },
};

#[cfg(test)]
mod tests;

/// Ordered list of child widgets with unique keys.
///
/// This is a plain value stored in a property of a container widget.
#[derive(Debug, Clone, Default)]
pub struct Children {
    items: Vec<(Key, WidgetBox)>,
    /// Position of each key in `items`.
    index: HashMap<Key, usize>,
}

impl Children {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a child. Returns an error if a child with this key already exists.
    pub fn add(&mut self, key: impl Into<Key>, widget: WidgetBox) -> anyhow::Result<()> {
        let key = key.into();
        match self.index.entry(key.clone()) {
            Entry::Occupied(_) => bail!("duplicate child key {:?}", key.as_str()),
            Entry::Vacant(entry) => {
                entry.insert(self.items.len());
            }
        }
        self.items.push((key, widget));
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> slice::Iter<'_, (Key, WidgetBox)> {
        self.items.iter()
    }

    pub fn keys(&self) -> impl Iterator<Item = &Key> {
        self.items.iter().map(|(key, _)| key)
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.index.contains_key(key)
    }

    /// Returns the child with the specified key.
    pub fn get(&self, key: &Key) -> Option<&WidgetBox> {
        let position = *self.index.get(key)?;
        self.items.get(position).map(|(_, widget)| widget)
    }

    /// Moves all children out, leaving `self` empty.
    pub fn take(&mut self) -> Self {
        mem::take(self)
    }
}

impl IntoIterator for Children {
    type Item = (Key, WidgetBox);
    type IntoIter = vec::IntoIter<(Key, WidgetBox)>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a> IntoIterator for &'a Children {
    type Item = &'a (Key, WidgetBox);
    type IntoIter = slice::Iter<'a, (Key, WidgetBox)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
