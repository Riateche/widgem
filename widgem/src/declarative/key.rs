//! Keys identifying child widgets and key paths identifying widgets in the persistent tree.

use {
    anyhow::bail,
    std::{fmt, str::FromStr},
};

#[cfg(test)]
mod tests;

const ROOT_PREFIX: char = '/';
const RENDER_MARKER: char = '@';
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

/// A single step from a widget to one of its successors in the persistent tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyPathSegment {
    /// The widget returned by the `render` function of the current widget.
    Render,
    /// The child of the current widget with the specified key.
    Key(Key),
}

impl fmt::Display for KeyPathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Render => write!(f, "{RENDER_MARKER}"),
            Self::Key(key) => write!(f, "{KEY_MARKER}{key}"),
        }
    }
}

/// Rendering path of a widget in the persistent tree, starting from the root widget.
///
/// Intended for debugging and tests. The text form is `/` for the root widget,
/// followed by `@` for each render step and `.<key>` for each child step, e.g. `/@@.key1@`.
/// The text form is ambiguous for keys that are empty or contain `@` or `.`:
/// such paths can be displayed but will not parse back to the same value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct KeyPath(Vec<KeyPathSegment>);

impl KeyPath {
    /// Path of the root widget.
    pub fn root() -> Self {
        Self::default()
    }

    pub fn segments(&self) -> &[KeyPathSegment] {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, segment: KeyPathSegment) {
        self.0.push(segment);
    }

    /// Path of the widget rendered by the widget at this path.
    pub fn render(mut self) -> Self {
        self.push(KeyPathSegment::Render);
        self
    }

    /// Path of the child with the specified key of the widget at this path.
    pub fn child(mut self, key: impl Into<Key>) -> Self {
        self.push(KeyPathSegment::Key(key.into()));
        self
    }
}

impl From<Vec<KeyPathSegment>> for KeyPath {
    fn from(segments: Vec<KeyPathSegment>) -> Self {
        Self(segments)
    }
}

impl FromIterator<KeyPathSegment> for KeyPath {
    fn from_iter<I: IntoIterator<Item = KeyPathSegment>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ROOT_PREFIX}")?;
        for segment in &self.0 {
            write!(f, "{segment}")?;
        }
        Ok(())
    }
}

impl FromStr for KeyPath {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Some(mut rest) = text.strip_prefix(ROOT_PREFIX) else {
            bail!("invalid key path {text:?}: must start with {ROOT_PREFIX:?}");
        };
        let mut segments = Vec::new();
        while !rest.is_empty() {
            if let Some(tail) = rest.strip_prefix(RENDER_MARKER) {
                segments.push(KeyPathSegment::Render);
                rest = tail;
            } else if let Some(tail) = rest.strip_prefix(KEY_MARKER) {
                let (key, tail) = match tail.find([RENDER_MARKER, KEY_MARKER]) {
                    Some(end) => tail.split_at(end),
                    None => (tail, ""),
                };
                if key.is_empty() {
                    bail!("invalid key path {text:?}: empty key");
                }
                segments.push(KeyPathSegment::Key(Key::new(key)));
                rest = tail;
            } else {
                bail!(
                    "invalid key path {text:?}: expected {RENDER_MARKER:?} or {KEY_MARKER:?} \
                     at {rest:?}"
                );
            }
        }
        Ok(Self(segments))
    }
}
