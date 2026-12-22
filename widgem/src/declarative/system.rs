//! Global state of an application that event handlers have access to.

use {
    crate::declarative::{
        event_loop::with_active_event_loop,
        style::sheet::{StyleSheet, StyleSheets},
    },
    anyhow::{Context, bail},
    cosmic_text::{FontSystem, SwashCache, fontdb},
    std::{
        fmt::{self, Debug},
        mem,
        sync::Arc,
    },
    tracing::debug,
    winit::window::WindowAttributes,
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
    /// Status passed to the first call of `exit`.
    exit_status: Option<i32>,
    /// Scale of all windows, if it's set with `AppBuilder::with_scale`.
    fixed_scale: Option<f32>,
    clipboard: Clipboard,
    /// Whether `cancel_ime_preedit` has been called and the tree has not handled it yet.
    ime_preedit_cancelled: bool,
}

/// Access to the clipboard.
enum Clipboard {
    /// The clipboard of the OS that has not been used yet. The connection to it
    /// is created on first use, because it can be slow or impossible
    /// and most applications never need it.
    NotConnected,
    /// The clipboard of the OS.
    Os(arboard::Clipboard),
    /// A replacement of the clipboard that holds the texts itself. It's used in unit tests,
    /// so they don't depend on the clipboard of the OS and don't change it.
    /// It has the primary selection on all platforms.
    Memory {
        text: Option<String>,
        primary_selection: Option<String>,
    },
}

impl Default for Clipboard {
    fn default() -> Self {
        if cfg!(test) {
            Self::Memory {
                text: None,
                primary_selection: None,
            }
        } else {
            Self::NotConnected
        }
    }
}

impl Clipboard {
    /// Returns the clipboard of the OS, connecting to it first if needed.
    /// Returns `None` for the replacement used in unit tests.
    ///
    /// If the connection fails, an error is returned, and the next call tries again.
    fn os(&mut self) -> anyhow::Result<Option<&mut arboard::Clipboard>> {
        if let Self::NotConnected = self {
            let clipboard =
                arboard::Clipboard::new().context("failed to connect to the clipboard")?;
            *self = Self::Os(clipboard);
        }
        match self {
            Self::Os(clipboard) => Ok(Some(clipboard)),
            Self::NotConnected | Self::Memory { .. } => Ok(None),
        }
    }
}

impl Debug for Clipboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConnected => f.write_str("NotConnected"),
            Self::Os(_) => f.write_str("Os"),
            Self::Memory {
                text,
                primary_selection,
            } => f
                .debug_struct("Memory")
                .field("text", text)
                .field("primary_selection", primary_selection)
                .finish(),
        }
    }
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
            exit_status: None,
            fixed_scale: None,
            clipboard: Clipboard::default(),
            ime_preedit_cancelled: false,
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

    /// Requests the application to quit. The event loop stops after the pending
    /// events are handled, and `AppBuilder::run` returns `status`.
    ///
    /// If it's called more than once, the status of the first call is used.
    pub fn exit(&mut self, status: i32) {
        if let Some(old_status) = self.exit_status {
            debug!("exit({status}) ignored: exit({old_status}) was already requested");
        } else {
            self.exit_status = Some(status);
        }
    }

    /// Returns the status passed to `exit`, or `None` if it has not been called.
    pub fn exit_status(&self) -> Option<i32> {
        self.exit_status
    }

    /// Returns the text that is in the clipboard.
    ///
    /// Returns an error if the clipboard is empty, its content is not a text,
    /// or the clipboard is not available.
    pub fn clipboard_text(&mut self) -> anyhow::Result<String> {
        if let Some(clipboard) = self.clipboard.os()? {
            return clipboard
                .get_text()
                .context("failed to get text from the clipboard");
        }
        match &self.clipboard {
            Clipboard::Memory { text, .. } => text.clone().context("the clipboard is empty"),
            Clipboard::NotConnected | Clipboard::Os(_) => {
                bail!("the clipboard is not available")
            }
        }
    }

    /// Puts a text into the clipboard, replacing its content.
    ///
    /// Returns an error if the clipboard is not available.
    pub fn set_clipboard_text(&mut self, text: &str) -> anyhow::Result<()> {
        if let Some(clipboard) = self.clipboard.os()? {
            return clipboard
                .set_text(text)
                .context("failed to put text into the clipboard");
        }
        if let Clipboard::Memory { text: stored, .. } = &mut self.clipboard {
            *stored = Some(text.into());
        }
        Ok(())
    }

    /// Returns whether the platform has the primary selection: the text
    /// that is selected by the user and pasted with the middle mouse button.
    /// X11 and Wayland have it.
    pub fn supports_primary_selection(&self) -> bool {
        match &self.clipboard {
            Clipboard::Memory { .. } => true,
            Clipboard::NotConnected | Clipboard::Os(_) => cfg!(all(
                unix,
                not(any(
                    target_os = "macos",
                    target_os = "android",
                    target_os = "emscripten"
                ))
            )),
        }
    }

    /// Returns the text that is the primary selection.
    ///
    /// Returns an error if there is no primary selection, its content is not a text,
    /// the clipboard is not available or the platform doesn't have the primary selection
    /// (see `supports_primary_selection`).
    pub fn primary_selection_text(&mut self) -> anyhow::Result<String> {
        if let Some(clipboard) = self.clipboard.os()? {
            return os_primary_selection_text(clipboard);
        }
        match &self.clipboard {
            Clipboard::Memory {
                primary_selection, ..
            } => primary_selection
                .clone()
                .context("the primary selection is empty"),
            Clipboard::NotConnected | Clipboard::Os(_) => {
                bail!("the clipboard is not available")
            }
        }
    }

    /// Makes a text the primary selection, replacing its content.
    ///
    /// Returns an error if the clipboard is not available or the platform
    /// doesn't have the primary selection (see `supports_primary_selection`).
    pub fn set_primary_selection_text(&mut self, text: &str) -> anyhow::Result<()> {
        if let Some(clipboard) = self.clipboard.os()? {
            return set_os_primary_selection_text(clipboard, text);
        }
        if let Clipboard::Memory {
            primary_selection, ..
        } = &mut self.clipboard
        {
            *primary_selection = Some(text.into());
        }
        Ok(())
    }

    /// Asks the input method of the window to discard the text that is being composed
    /// (the preedit).
    ///
    /// A widget calls it from a handler of a keyboard, input method, focus or mouse event
    /// when it stops the composition itself: the window of that widget is affected.
    pub fn cancel_ime_preedit(&mut self) {
        self.ime_preedit_cancelled = true;
    }

    /// Returns whether `cancel_ime_preedit` has been called since the previous call.
    pub(crate) fn take_ime_preedit_cancelled(&mut self) -> bool {
        mem::take(&mut self.ime_preedit_cancelled)
    }

    pub(crate) fn set_fixed_scale(&mut self, scale: Option<f32>) {
        self.fixed_scale = scale;
    }

    /// Scale of all windows, if it's set with `AppBuilder::with_scale`.
    pub(crate) fn fixed_scale(&self) -> Option<f32> {
        self.fixed_scale
    }

    /// Returns `true` if the application is running in an event loop,
    /// so OS windows can be created.
    pub(crate) fn has_event_loop(&self) -> bool {
        with_active_event_loop(|_| ()).is_some()
    }

    /// Returns the scale that a new window is expected to have: the fixed scale,
    /// or else the scale factor of the primary monitor (of the first monitor
    /// if the primary one is not known). It's 1.0 if there is no event loop.
    pub(crate) fn guess_window_scale(&self) -> f32 {
        if let Some(scale) = self.fixed_scale {
            return scale;
        }
        let monitor_scale = with_active_event_loop(|event_loop| {
            let monitor = event_loop
                .primary_monitor()
                .or_else(|| event_loop.available_monitors().next())?;
            Some(monitor.scale_factor() as f32)
        });
        monitor_scale.flatten().unwrap_or(1.0)
    }

    /// Creates an OS window.
    ///
    /// Returns `None` if the application is not running in an event loop (e.g. in tests).
    pub(crate) fn create_window(
        &self,
        attributes: WindowAttributes,
    ) -> anyhow::Result<Option<winit::window::Window>> {
        with_active_event_loop(|event_loop| event_loop.create_window(attributes))
            .transpose()
            .context("failed to create a window")
    }
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
fn os_primary_selection_text(clipboard: &mut arboard::Clipboard) -> anyhow::Result<String> {
    use arboard::{GetExtLinux, LinuxClipboardKind};

    clipboard
        .get()
        .clipboard(LinuxClipboardKind::Primary)
        .text()
        .context("failed to get text from the primary selection")
}

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
)))]
fn os_primary_selection_text(_clipboard: &mut arboard::Clipboard) -> anyhow::Result<String> {
    bail!("the primary selection is not supported on this platform")
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
fn set_os_primary_selection_text(
    clipboard: &mut arboard::Clipboard,
    text: &str,
) -> anyhow::Result<()> {
    use arboard::{LinuxClipboardKind, SetExtLinux};

    clipboard
        .set()
        .clipboard(LinuxClipboardKind::Primary)
        .text(text)
        .context("failed to put text into the primary selection")
}

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
)))]
fn set_os_primary_selection_text(
    _clipboard: &mut arboard::Clipboard,
    _text: &str,
) -> anyhow::Result<()> {
    bail!("the primary selection is not supported on this platform")
}
