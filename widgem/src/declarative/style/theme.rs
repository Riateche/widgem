//! Themes: the stylesheets that define the default look of the widgets.

use {
    super::sheet::StyleSheet,
    std::sync::{Arc, LazyLock},
};

#[cfg(test)]
mod tests;

/// The stylesheets that an application starts with. Stylesheets added to the application
/// take priority over the theme.
///
/// `Theme::default()` is the built-in theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    sheets: Vec<Arc<StyleSheet>>,
}

static BUILT_IN: LazyLock<Arc<StyleSheet>> = LazyLock::new(|| {
    let css = include_str!("../../../themes/declarative/theme.css");
    Arc::new(StyleSheet::parse(css).expect("built-in theme must be valid"))
});

impl Theme {
    /// A theme without any rules: only the initial values of the properties apply.
    pub fn empty() -> Self {
        Self { sheets: Vec::new() }
    }

    /// The built-in theme.
    pub fn built_in() -> Self {
        Self::empty().with_style_sheet(Arc::clone(&BUILT_IN))
    }

    /// Adds a stylesheet that takes priority over the stylesheets that are already in the theme.
    pub fn with_style_sheet(mut self, sheet: Arc<StyleSheet>) -> Self {
        self.sheets.push(sheet);
        self
    }

    /// Stylesheets of the theme in order of increasing priority.
    pub fn style_sheets(&self) -> &[Arc<StyleSheet>] {
        &self.sheets
    }
}

/// The built-in theme.
impl Default for Theme {
    fn default() -> Self {
        Self::built_in()
    }
}
