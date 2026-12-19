//! Entry point: owns the persistent widget tree and runs the event loop.

use {
    crate::declarative::{
        event::{DEFAULT_EVENT_QUEUE_CAPACITY, EventQueueReceiver, event_queue},
        input::{KeyboardInput, MouseInput},
        key::KeyPath,
        style::{StyleSheet, Theme},
        system::DEFAULT_LOCALE,
        tree::{Tree, WidgetId},
        widget::{Widget, WidgetBox},
    },
    crate::text::use_first_font_as_default_family,
    anyhow::Context,
    cosmic_text::{FontSystem, fontdb},
    std::{path::PathBuf, sync::Arc},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// An application: the root widget and everything rendered from it.
#[derive(Debug)]
pub struct App {
    tree: Tree,
    /// Pending event handler calls for the widgets of the tree.
    event_receiver: EventQueueReceiver,
}

/// Options of a new application. Created by `App::builder`.
#[derive(Debug)]
pub struct AppBuilder {
    root: WidgetBox,
    theme: Theme,
    style_sheets: Vec<Arc<StyleSheet>>,
    system_fonts: bool,
    custom_font_paths: Vec<PathBuf>,
}

impl AppBuilder {
    /// Sets whether the fonts installed in the OS are available to the application.
    /// Default is `true`.
    ///
    /// Without them, only the fonts added with `with_font` are available,
    /// and the first of them is the default font.
    pub fn with_system_fonts(mut self, enable: bool) -> Self {
        self.system_fonts = enable;
        self
    }

    /// Makes the fonts from a font file available to the application.
    ///
    /// The file is loaded by `build`. If that fails, a warning is logged.
    pub fn with_font(mut self, path: impl Into<PathBuf>) -> Self {
        self.custom_font_paths.push(path.into());
        self
    }

    /// Loads the fonts.
    fn create_font_system(&self) -> FontSystem {
        let mut db = fontdb::Database::new();
        for path in &self.custom_font_paths {
            if let Err(error) = db.load_font_file(path) {
                warn!("failed to load font from {path:?}: {error}");
            }
        }
        if self.system_fonts {
            db.load_system_fonts();
        } else {
            use_first_font_as_default_family(&mut db);
        }
        let locale = sys_locale::get_locale().unwrap_or_else(|| {
            warn!("failed to get system locale, falling back to {DEFAULT_LOCALE}");
            DEFAULT_LOCALE.into()
        });
        FontSystem::new_with_locale_and_db(locale, db)
    }

    /// Replaces the built-in theme. Use `Theme::empty()` to have no theme.
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Parses a stylesheet and adds it to the application. It takes priority over the theme
    /// and the stylesheets added before it.
    ///
    /// Returns an error if `css` is not valid CSS.
    pub fn with_css(self, css: &str) -> anyhow::Result<Self> {
        Ok(self.with_style_sheet(Arc::new(StyleSheet::parse(css)?)))
    }

    /// Adds a stylesheet to the application. It takes priority over the theme
    /// and the stylesheets added before it.
    pub fn with_style_sheet(mut self, sheet: Arc<StyleSheet>) -> Self {
        self.style_sheets.push(sheet);
        self
    }

    /// Creates the application, loads the fonts, expands the widget tree
    /// and calculates the styles.
    pub fn build(self) -> anyhow::Result<App> {
        let (sender, event_receiver) = event_queue(DEFAULT_EVENT_QUEUE_CAPACITY);
        let font_system = self.create_font_system();
        let mut tree = Tree::new(self.root, sender);
        let system = tree.system_mut();
        system.set_font_system(font_system);
        for sheet in self.theme.style_sheets() {
            system.add_style_sheet(Arc::clone(sheet));
        }
        for sheet in self.style_sheets {
            system.add_style_sheet(sheet);
        }
        let root = tree.root();
        tree.expand(root)?;
        tree.update_styles();
        Ok(App {
            tree,
            event_receiver,
        })
    }
}

impl App {
    /// Creates an application with the specified root widget and the built-in theme,
    /// expands the widget tree and calculates the styles.
    ///
    /// Use `builder` to choose another theme or to add stylesheets.
    pub fn new(root: impl Widget) -> anyhow::Result<Self> {
        Self::builder(root).build()
    }

    /// Starts creating an application with the specified root widget.
    pub fn builder(root: impl Widget) -> AppBuilder {
        AppBuilder {
            root: root.boxed(),
            theme: Theme::default(),
            style_sheets: Vec::new(),
            system_fonts: true,
            custom_font_paths: Vec::new(),
        }
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Emits the `mouse_input` event of the atomic widget at `path` and processes all events.
    ///
    /// Returns an error if there is no such widget or it does not have mouse events.
    pub fn mouse_input(&mut self, path: &KeyPath, input: MouseInput) -> anyhow::Result<()> {
        let id = self.find(path)?;
        let widget = self
            .tree
            .widget(id)?
            .as_widget_with_mouse_events()
            .with_context(|| format!("widget at {path} does not have mouse events"))?;
        widget.mouse_events().mouse_input.emit(input);
        self.process_events()
    }

    /// Emits the `keyboard_input` event of the atomic widget at `path` and processes all events.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    pub fn keyboard_input(&mut self, path: &KeyPath, input: KeyboardInput) -> anyhow::Result<()> {
        let id = self.find(path)?;
        let widget = self
            .tree
            .widget(id)?
            .as_widget_with_key_events()
            .with_context(|| format!("widget at {path} does not have keyboard events"))?;
        widget.key_events().keyboard_input.emit(input);
        self.process_events()
    }

    /// Calls the handlers of all pending events, including the events emitted by the handlers,
    /// then brings the tree up to date with the widgets that have handled an event
    /// and calculates the styles.
    pub fn process_events(&mut self) -> anyhow::Result<()> {
        let result = self.handle_events_and_expand_changed();
        // Whatever was expanded successfully must be styled.
        self.tree.update_styles();
        result
    }

    fn handle_events_and_expand_changed(&mut self) -> anyhow::Result<()> {
        loop {
            let mut changed = Vec::new();
            while let Some(call) = self.event_receiver.pop() {
                changed.extend(self.tree.handle_event(call));
            }
            if changed.is_empty() {
                return Ok(());
            }
            self.tree.expand_many(changed)?;
        }
    }

    fn find(&self, path: &KeyPath) -> anyhow::Result<WidgetId> {
        self.tree
            .find(path)
            .with_context(|| format!("no widget at {path}"))
    }
}
