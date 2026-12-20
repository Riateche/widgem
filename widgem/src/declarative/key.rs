//! Keys identifying child widgets and key paths identifying widgets in the persistent tree.

use {
    anyhow::bail,
    std::{fmt, str::FromStr},
};

#[cfg(test)]
mod tests;

/// Text form of the path of the root widget.
const ROOT_PATH: &str = "root";
const KEY_MARKER: char = '.';

/// Identifies a child among the children of its parent widget.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(String);

impl Key {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Key {
    fn from(key: &str) -> Self {
        Self::new(key)
    }
}

impl From<String> for Key {
    fn from(key: String) -> Self {
        Self::new(key)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Path of a widget in the persistent tree, starting from the root widget:
/// the keys of the widgets on the way from the root widget to that widget.
///
/// Intended for debugging and tests. The text form is `.<key>` for each key,
/// e.g. `.0.key1.key2`, and `root` for the root widget.
/// The text form is ambiguous for keys that are empty or contain `.`:
/// such paths can be displayed but will not parse back to the same value.
///
/// Paths are ordered key by key, so a widget goes before its descendants
/// and the root widget goes first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyPath(Vec<Key>);

impl KeyPath {
    /// Path of the root widget.
    pub fn root() -> Self {
        Self::default()
    }

    pub fn keys(&self) -> &[Key] {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, key: impl Into<Key>) {
        self.0.push(key.into());
    }

    /// Path of the child with the specified key of the widget at this path.
    pub fn child(mut self, key: impl Into<Key>) -> Self {
        self.push(key);
        self
    }
}

impl From<Vec<Key>> for KeyPath {
    fn from(keys: Vec<Key>) -> Self {
        Self(keys)
    }
}

impl FromIterator<Key> for KeyPath {
    fn from_iter<I: IntoIterator<Item = Key>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str(ROOT_PATH);
        }
        for key in &self.0 {
            write!(f, "{KEY_MARKER}{key}")?;
        }
        Ok(())
    }
}

impl FromStr for KeyPath {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == ROOT_PATH {
            return Ok(Self::root());
        }
        let Some(rest) = text.strip_prefix(KEY_MARKER) else {
            bail!("invalid key path {text:?}: must be {ROOT_PATH:?} or start with {KEY_MARKER:?}");
        };
        let mut keys = Vec::new();
        for key in rest.split(KEY_MARKER) {
            if key.is_empty() {
                bail!("invalid key path {text:?}: empty key");
            }
            keys.push(Key::new(key));
        }
        Ok(Self(keys))
    }
}
