//! Global state of an application that event handlers have access to.

use {
    crate::declarative::style::sheet::{StyleSheet, StyleSheets},
    std::{mem, sync::Arc},
};

#[cfg(test)]
mod tests;

/// Global state of an application.
///
/// It is owned by the `Tree`. An event handler gets access to it through `Event::system`.
#[derive(Debug, Default)]
pub struct System {
    style_sheets: StyleSheets,
    /// Whether the stylesheets have changed since the styles were calculated.
    style_sheets_changed: bool,
}

impl System {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a stylesheet and adds it to the application. It takes priority over
    /// all previously added stylesheets. Variables defined in it apply to all stylesheets.
    ///
    /// Returns an error if `css` is not valid CSS; nothing is added in this case.
    /// Valid but unsupported selectors, properties and values are skipped with a warning.
    ///
    /// The stylesheet has no resource origin, so it cannot reference files.
    /// Use `add_style_sheet` for a stylesheet that does.
    ///
    /// The styles of the widgets are updated after all pending events are handled.
    pub fn add_css(&mut self, css: &str) -> anyhow::Result<()> {
        self.add_style_sheet(Arc::new(StyleSheet::parse(css)?));
        Ok(())
    }

    /// Adds a stylesheet to the application. See `add_css`.
    pub fn add_style_sheet(&mut self, sheet: Arc<StyleSheet>) {
        self.style_sheets.add(sheet);
        self.style_sheets_changed = true;
    }

    /// All stylesheets of the application.
    pub fn style_sheets(&self) -> &StyleSheets {
        &self.style_sheets
    }

    /// Returns `true` if the stylesheets have changed since the previous call.
    pub(crate) fn take_style_sheets_changed(&mut self) -> bool {
        mem::take(&mut self.style_sheets_changed)
    }
}
