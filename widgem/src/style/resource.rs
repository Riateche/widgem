//! Files referenced from stylesheets.

use {
    anyhow::{Context, Result, bail},
    std::{
        borrow::Cow,
        collections::HashMap,
        fmt::{self, Debug},
        path::{Component, Path, PathBuf},
        sync::Arc,
    },
};

#[cfg(test)]
mod tests;

/// The place where files referenced from a stylesheet (`content: url(..)`) are located.
#[derive(Clone, PartialEq, Eq)]
pub enum ResourceOrigin {
    /// A directory in the file system.
    Directory(PathBuf),
    /// Files embedded in the application, by relative path.
    Bundle(HashMap<&'static str, &'static [u8]>),
}

impl ResourceOrigin {
    /// Creates an origin from embedded files, specified as pairs of a relative path
    /// and the content.
    pub fn bundle(files: impl IntoIterator<Item = (&'static str, &'static [u8])>) -> Self {
        Self::Bundle(files.into_iter().collect())
    }

    /// Returns the content of the file at `path`, which is relative to the origin.
    ///
    /// The path must stay inside the origin: absolute paths and paths
    /// containing `..` are rejected.
    pub(crate) fn load(&self, path: &str) -> Result<Cow<'static, [u8]>> {
        let is_plain = Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
        if path.is_empty() || !is_plain {
            bail!("invalid resource path: {path:?}");
        }
        match self {
            Self::Directory(dir) => Ok(Cow::Owned(fs_err::read(dir.join(path))?)),
            Self::Bundle(files) => {
                let data = files
                    .get(path)
                    .with_context(|| format!("no such file in bundle: {path:?}"))?;
                Ok(Cow::Borrowed(data))
            }
        }
    }
}

/// Does not print the content of the files.
impl Debug for ResourceOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Directory(dir) => f.debug_tuple("Directory").field(dir).finish(),
            Self::Bundle(files) => {
                let mut paths: Vec<_> = files.keys().collect();
                paths.sort();
                f.debug_tuple("Bundle").field(&paths).finish()
            }
        }
    }
}

/// A file referenced from a stylesheet or an inline style with `url(..)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleUrl {
    path: String,
    origin: Option<Arc<ResourceOrigin>>,
}

impl StyleUrl {
    /// Creates a URL that does not have an origin yet.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            origin: None,
        }
    }

    /// Sets the place that the path is relative to.
    pub fn with_origin(mut self, origin: Arc<ResourceOrigin>) -> Self {
        self.origin = Some(origin);
        self
    }

    /// The path as written in the CSS.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The place that the path is relative to. It is the origin of the stylesheet
    /// that contains the URL. A stylesheet created from a string and an inline style
    /// don't have an origin.
    pub fn origin(&self) -> Option<&Arc<ResourceOrigin>> {
        self.origin.as_ref()
    }

    /// Returns the content of the file.
    pub(crate) fn load(&self) -> Result<Cow<'static, [u8]>> {
        let origin = self.origin.as_ref().with_context(|| {
            format!(
                "cannot load {:?}: the stylesheet does not have a resource origin",
                self.path
            )
        })?;
        origin.load(&self.path)
    }
}
