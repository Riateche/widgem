//! Global state of an application that event handlers have access to.

use {
    crate::declarative::style::sheet::{StyleSheet, StyleSheets},
    cosmic_text::{FontSystem, SwashCache, fontdb},
    std::{mem, sync::Arc},
};

#[cfg(test)]
mod tests;

/// Global state of an application.
///
/// It is owned by the `App` and passed to the methods of the `Tree` that call the widgets.
/// An event handler gets access to it through `Event::system`.
#[derive(Debug)]
pub struct System {
    style_sheets: StyleSheets,
    /// Whether the stylesheets have changed since the styles were calculated.
    style_sheets_changed: bool,
    font_system: FontSystem,
    swash_cache: SwashCache,
}

impl Default for System {
    fn default() -> Self {
        Self {
            style_sheets: StyleSheets::default(),
            style_sheets_changed: false,
            font_system: FontSystem::new_with_locale_and_db(
                DEFAULT_LOCALE.into(),
                fontdb::Database::new(),
            ),
            swash_cache: SwashCache::new(),
        }
    }
}

/// Locale of the font system that is used when the locale of the OS is not known.
pub(crate) const DEFAULT_LOCALE: &str = "en-US";

impl System {
    /// Creates a state without stylesheets and without fonts.
    ///
    /// `AppBuilder::build` loads the fonts. A state that is created in another way
    /// has no fonts until `set_font_system` is called, and texts cannot be measured
    /// without fonts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Fonts of the application and the state needed to shape a text.
    pub fn font_system_mut(&mut self) -> &mut FontSystem {
        &mut self.font_system
    }

    /// Fonts of the application and the cache of glyph images.
    pub fn font_system_and_swash_cache_mut(&mut self) -> (&mut FontSystem, &mut SwashCache) {
        (&mut self.font_system, &mut self.swash_cache)
    }

    /// Replaces the fonts of the application. The cache of glyph images is cleared.
    ///
    /// Texts that are already shaped are not updated, so this should be done
    /// before the widgets are measured or drawn.
    pub fn new_with_font_system(font_system: FontSystem) -> Self {
        Self {
            font_system,
            ..Self::default()
        }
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
