//! Global state of an application that event handlers have access to.

use {
    crate::{
        event::{Event, EventEmitter, EventQueueSender, Handler, erase_handler},
        event_loop::with_active_event_loop,
        input::KeyboardInput,
        monitor::MonitorExt,
        pixmap::Pixmap,
        shortcut::KeyCombinations,
        style::{
            StyleUrl,
            sheet::{StyleSheet, StyleSheets},
        },
        timer::{Timer, Timers},
        tree::WidgetId,
        types::{Point, Rect},
        widget::Widget,
        widget_ref::{DynWidgetRef, WidgetRef},
    },
    anyhow::{Context, bail},
    cosmic_text::{FontSystem, SwashCache, fontdb},
    std::{
        any::type_name,
        collections::HashMap,
        fmt::{self, Debug},
        mem,
        ops::{Deref, DerefMut},
        sync::Arc,
        time::{Duration, Instant},
    },
    tracing::{debug, error, warn},
    winit::{monitor::MonitorHandle, window::WindowAttributes},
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
    /// See `auto_repeat_delay`.
    auto_repeat_delay: Duration,
    /// See `auto_repeat_interval`.
    auto_repeat_interval: Duration,
    clipboard: Clipboard,
    /// Whether `cancel_ime_preedit` has been called and the tree has not handled it yet.
    ime_preedit_cancelled: bool,
    /// See `request_scroll`.
    scroll_requests: Vec<ScrollRequest>,
    /// See `SystemContext::request_focus`.
    focus_requests: Vec<WidgetId>,
    /// See `cursor_pos_on_desktop`.
    cursor_pos_on_desktop: Option<Point>,
    clock: Clock,
    timers: Timers,
    style_images: StyleImages,
    /// See `set_event_sender`.
    event_sender: Option<EventQueueSender>,
    /// See `SystemContext::on_shortcut`.
    shortcuts: Vec<ShortcutEntry>,
    next_shortcut_id: u64,
}

/// A handle of a shortcut of the application (see `SystemContext::on_shortcut`).
/// It's only needed to remove the shortcut with `System::remove_shortcut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut(u64);

/// A shortcut of the application.
struct ShortcutEntry {
    id: Shortcut,
    /// The widget that has registered the shortcut.
    widget: WidgetId,
    combinations: KeyCombinations,
    triggered: EventEmitter<()>,
}

impl Debug for ShortcutEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShortcutEntry")
            .field("id", &self.id)
            .field("widget", &self.widget)
            .field("combinations", &self.combinations)
            .finish_non_exhaustive()
    }
}

/// An image referenced from a stylesheet or an inline style that has been loaded.
#[derive(Debug)]
struct StyleImage {
    url: StyleUrl,
    /// `None` if the image couldn't be loaded.
    pixmap: Option<Pixmap>,
}

/// Images referenced from stylesheets and inline styles that have been loaded
/// (see `System::style_image`), grouped by the path of the URL and the bits of the scale.
#[derive(Debug, Default)]
struct StyleImages(HashMap<(String, u32), Vec<StyleImage>>);

fn load_style_image(url: &StyleUrl, scale: f32) -> anyhow::Result<Pixmap> {
    if !url.path().ends_with(".svg") {
        bail!("only SVG images are supported");
    }
    Pixmap::from_svg(&url.load()?, scale)
}

/// Source of the current time.
#[derive(Debug)]
enum Clock {
    /// The clock of the OS.
    Real,
    /// A clock that shows the same time until it's changed with `System::advance_clock`.
    /// It's used in unit tests, so they don't depend on how fast they run.
    Manual(Instant),
}

impl Default for Clock {
    fn default() -> Self {
        if cfg!(test) {
            Self::Manual(Instant::now())
        } else {
            Self::Real
        }
    }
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
            auto_repeat_delay: DEFAULT_AUTO_REPEAT_DELAY,
            auto_repeat_interval: DEFAULT_AUTO_REPEAT_INTERVAL,
            clipboard: Clipboard::default(),
            ime_preedit_cancelled: false,
            scroll_requests: Vec::new(),
            focus_requests: Vec::new(),
            cursor_pos_on_desktop: None,
            clock: Clock::default(),
            timers: Timers::new(),
            style_images: StyleImages::default(),
            event_sender: None,
            shortcuts: Vec::new(),
            next_shortcut_id: 0,
        }
    }
}

/// How long a `Button` with `auto_repeat` has to be held down
/// before it starts emitting `triggered` repeatedly, unless it's changed
/// with `AppBuilder::with_auto_repeat_delay`.
pub(crate) const DEFAULT_AUTO_REPEAT_DELAY: Duration = Duration::from_millis(500);

/// Time between the `triggered` events that a `Button` with `auto_repeat`
/// emits while it's held down, unless it's changed
/// with `AppBuilder::with_auto_repeat_interval`.
pub(crate) const DEFAULT_AUTO_REPEAT_INTERVAL: Duration = Duration::from_millis(50);

/// Locale of the font system that is used when the locale of the OS is not known.
pub(crate) const DEFAULT_LOCALE: &str = "en-US";

impl System {
    /// Creates a state without stylesheets and without fonts.
    ///
    /// `AppBuilder::build` loads the fonts. A state that is created in another way
    /// has no fonts until `set_font_system` is called, and texts cannot be measured
    /// without fonts.
    #[cfg(test)]
    pub(crate) fn new() -> Self {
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
    pub(crate) fn new_with_font_system(font_system: FontSystem) -> Self {
        Self {
            font_system,
            ..Self::default()
        }
    }

    /// Returns the image referenced from a stylesheet or an inline style with `url`,
    /// rendered with `scale` pixels in a logical pixel. Only SVG images are supported.
    ///
    /// The image is loaded when it's requested for the first time and kept
    /// until a stylesheet is added (see `add_style_sheet`), so it's cheap to request it
    /// each time it's needed. The returned pixmap shares its pixels with the stored one.
    ///
    /// Returns `None` if the image cannot be loaded. The failure is logged
    /// as a warning, and loading is not attempted again while the result is kept.
    pub fn style_image(&mut self, url: &StyleUrl, scale: f32) -> Option<Pixmap> {
        let key = (url.path().to_owned(), scale.to_bits());
        let images = self.style_images.0.entry(key).or_default();
        // The key doesn't include the origin of the URL (it cannot be hashed),
        // and the same path can refer to different files of different origins.
        if let Some(image) = images.iter().find(|image| image.url == *url) {
            return image.pixmap.clone();
        }
        let pixmap = match load_style_image(url, scale) {
            Ok(pixmap) => Some(pixmap),
            Err(error) => {
                warn!("failed to load image {:?}: {error:#}", url.path());
                None
            }
        };
        images.push(StyleImage {
            url: url.clone(),
            pixmap: pixmap.clone(),
        });
        pixmap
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
    ///
    /// The images loaded for the styles (see `style_image`) are forgotten:
    /// they are loaded again when they are requested.
    pub fn add_style_sheet(&mut self, sheet: Arc<StyleSheet>) {
        self.style_sheets.add(sheet);
        self.style_sheets_changed = true;
        self.style_images = StyleImages::default();
    }

    /// All stylesheets of the application.
    pub(crate) fn style_sheets(&self) -> &StyleSheets {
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

    /// Removes a shortcut of the application (see `SystemContext::on_shortcut`).
    /// Nothing is done if it's already removed.
    pub fn remove_shortcut(&mut self, shortcut: Shortcut) {
        self.shortcuts.retain(|entry| entry.id != shortcut);
    }

    /// Number of the shortcuts of the application.
    #[cfg(test)]
    pub(crate) fn shortcut_count(&self) -> usize {
        self.shortcuts.len()
    }

    /// Removes the shortcuts of the application registered by the widget.
    pub(crate) fn remove_shortcuts_of_widget(&mut self, widget: WidgetId) {
        self.shortcuts.retain(|entry| entry.widget != widget);
    }

    /// Calls the handlers of the shortcuts of the application that the key event matches
    /// (see `SystemContext::on_shortcut`). Returns whether there is such a shortcut.
    pub(crate) fn trigger_shortcuts(&self, input: &KeyboardInput) -> bool {
        let mut is_triggered = false;
        for entry in &self.shortcuts {
            if input.matches(&entry.combinations) {
                entry.triggered.emit(());
                is_triggered = true;
            }
        }
        is_triggered
    }

    /// The monitor that the OS considers the main one, if there is one and the OS
    /// tells which it is. `None` if the application is not running in an event loop.
    pub fn primary_monitor(&self) -> Option<MonitorHandle> {
        with_active_event_loop(|event_loop| event_loop.primary_monitor()).flatten()
    }

    /// Position of the mouse pointer on the desktop, in physical pixels, as of its
    /// last movement in a window of the application.
    ///
    /// Returns `None` if the pointer has not moved in a window yet or if the position
    /// of that window on the desktop is not known (see `Window::inner_position`).
    pub fn cursor_pos_on_desktop(&self) -> Option<Point> {
        self.cursor_pos_on_desktop
    }

    /// See `App::cursor_moved`.
    pub(crate) fn set_cursor_pos_on_desktop(&mut self, pos: Option<Point>) {
        self.cursor_pos_on_desktop = pos;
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

    /// Stores a request to show a widget or a part of it. `App` delivers it
    /// to the widgets that contain the widget when the layout is calculated.
    pub(crate) fn request_scroll(&mut self, request: ScrollRequest) {
        self.scroll_requests.push(request);
    }

    /// Whether there are requests that `take_scroll_requests` would return.
    pub(crate) fn has_scroll_requests(&self) -> bool {
        !self.scroll_requests.is_empty()
    }

    /// Returns the requests made with `request_scroll` since the previous call,
    /// in the order they were made.
    pub(crate) fn take_scroll_requests(&mut self) -> Vec<ScrollRequest> {
        mem::take(&mut self.scroll_requests)
    }

    /// Returns the widgets that have asked for the keyboard focus since the previous call
    /// (see `SystemContext::request_focus`), in the order of the requests.
    pub(crate) fn take_focus_requests(&mut self) -> Vec<WidgetId> {
        mem::take(&mut self.focus_requests)
    }

    /// Returns whether `cancel_ime_preedit` has been called since the previous call.
    pub(crate) fn take_ime_preedit_cancelled(&mut self) -> bool {
        mem::take(&mut self.ime_preedit_cancelled)
    }

    /// The current time, as the timers of the application see it.
    pub fn now(&self) -> Instant {
        match self.clock {
            Clock::Real => Instant::now(),
            Clock::Manual(now) => now,
        }
    }

    /// Moves the clock used in unit tests forward. The timers don't tick until
    /// the application processes the events (see `App::process_events`).
    #[cfg(test)]
    pub(crate) fn advance_clock(&mut self, duration: Duration) {
        self.clock = Clock::Manual(self.now() + duration);
    }

    /// Makes the next tick of the timer happen after its duration, counting from now:
    /// the duration it was created with or the one set with `set_interval`
    /// (for a timer created with `SystemContext::add_timer_at`, the time that was left
    /// until the tick when it was created).
    ///
    /// This also starts a timer that is not waiting for a tick: it has been cancelled,
    /// or it has ticked and it's not repeating.
    ///
    /// Like all changes of a timer, this applies immediately: the timer cannot tick
    /// earlier than requested. Nothing is done if the timer doesn't exist anymore
    /// because its widget has been removed.
    pub fn reset_timer(&mut self, timer: &Timer) {
        let now = self.now();
        self.timers.reset(timer, now);
    }

    /// Makes the next tick of the timer happen at `instant`. See `reset_timer`.
    pub fn reset_timer_to(&mut self, timer: &Timer, instant: Instant) {
        self.timers.reset_to(timer, instant);
    }

    /// Changes the duration of the timer (for a repeating timer, the time between
    /// its ticks) and resets it, so its next tick happens after `duration`,
    /// counting from now. See `reset_timer`.
    pub fn set_interval(&mut self, timer: &Timer, duration: Duration) {
        let now = self.now();
        self.timers.set_interval(timer, duration, now);
    }

    /// Stops the timer: it doesn't tick again until it's reset (see `reset_timer`).
    pub fn cancel_timer(&mut self, timer: &Timer) {
        self.timers.cancel(timer);
    }

    pub(crate) fn timers_mut(&mut self) -> &mut Timers {
        &mut self.timers
    }

    /// Time of the earliest tick of a timer. `None` if no timer is waiting for a tick.
    pub(crate) fn next_timer_deadline(&self) -> Option<Instant> {
        self.timers.next_deadline()
    }

    /// Sets the event queue of the tree that this state is used with: the queue
    /// that receives the calls of the handlers registered through `SystemContext`
    /// (see `EventEmitter::with_handler`).
    ///
    /// `Tree::new` does it, so the state should only be used with one tree.
    pub(crate) fn set_event_sender(&mut self, sender: EventQueueSender) {
        self.event_sender = Some(sender);
    }

    pub(crate) fn set_fixed_scale(&mut self, scale: Option<f32>) {
        self.fixed_scale = scale;
    }

    /// Scale of all windows, if it's set with `AppBuilder::with_scale`.
    pub(crate) fn fixed_scale(&self) -> Option<f32> {
        self.fixed_scale
    }

    /// How long a widget that repeats its action while it's held down
    /// (e.g. a `Button` with `auto_repeat`) has to be held down before it starts repeating.
    /// See `AppBuilder::with_auto_repeat_delay`.
    pub fn auto_repeat_delay(&self) -> Duration {
        self.auto_repeat_delay
    }

    pub(crate) fn set_auto_repeat_delay(&mut self, delay: Duration) {
        self.auto_repeat_delay = delay;
    }

    /// Time between the repetitions of the action of a widget that repeats it
    /// while it's held down. See `AppBuilder::with_auto_repeat_interval`.
    pub fn auto_repeat_interval(&self) -> Duration {
        self.auto_repeat_interval
    }

    pub(crate) fn set_auto_repeat_interval(&mut self, interval: Duration) {
        self.auto_repeat_interval = interval;
    }

    /// Returns the monitors that are connected to the system.
    /// Use `MonitorExt` to get the area of a monitor on the desktop.
    ///
    /// It's empty if the application is not running in an event loop (e.g. in tests).
    pub fn available_monitors(&self) -> Vec<MonitorHandle> {
        with_active_event_loop(|event_loop| event_loop.available_monitors().collect())
            .unwrap_or_default()
    }

    /// Returns the area that a new window should be in: the part of a monitor that is not
    /// taken by the panels of the OS (see `MonitorExt::work_area`). It's the monitor
    /// that contains `position` (the position of the new window, if it's specified),
    /// or else the primary monitor, or else the first monitor.
    ///
    /// Returns `None` if there are no monitors or the application is not running
    /// in an event loop (e.g. in tests).
    pub(crate) fn work_area(&self, position: Option<Point>) -> Option<Rect> {
        with_active_event_loop(|event_loop| {
            let monitor = position
                .and_then(|position| {
                    event_loop
                        .available_monitors()
                        .find(|monitor| monitor.rect().contains(position))
                })
                .or_else(|| event_loop.primary_monitor())
                .or_else(|| event_loop.available_monitors().next())?;
            Some(monitor.work_area())
        })
        .flatten()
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

/// A request to show a part of a widget that can be hidden because the widget
/// is in a widget that shows only a part of its content, e.g. in a `ScrollArea`
/// (see `SystemContext::scroll_to_rect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScrollRequest {
    /// The widget that should be shown.
    pub widget: WidgetId,
    /// The part of the widget that should be shown, in the coordinates of the widget.
    /// `None` if it's the whole widget.
    pub rect: Option<Rect>,
    /// Whether only the closest widget that handles such requests gets the request,
    /// instead of every widget that contains `widget`
    /// (see `ArrangeContext::scroll_to_rect_in_closest`).
    pub only_closest: bool,
}

/// Global state of an application as it's available to a widget that handles an event
/// (see `Event::system`).
///
/// It gives access to everything in `System` and adds the functions that need to know
/// the widget they are called by, such as creating a timer.
#[derive(Debug)]
pub struct SystemContext<'a> {
    system: &'a mut System,
    widget_id: WidgetId,
}

impl<'a> SystemContext<'a> {
    pub(crate) fn new(system: &'a mut System, widget_id: WidgetId) -> Self {
        Self { system, widget_id }
    }

    /// The widget that handles the event.
    pub fn widget_id(&self) -> WidgetId {
        self.widget_id
    }

    /// The event queue of the tree that the widget is in.
    /// `None` if the state is not used with a tree (see `System::set_event_sender`).
    pub(crate) fn event_sender(&self) -> Option<&EventQueueSender> {
        self.system.event_sender.as_ref()
    }

    /// Asks the widgets that contain the widget that handles the event to show
    /// `rect`, a part of that widget in its coordinates: every `ScrollArea`
    /// that the widget is in moves its content as little as it's needed
    /// for `rect` to be shown, starting with the closest one. If `rect` is larger
    /// than what a scroll area can show, as much of it as possible is shown.
    ///
    /// This is done after the handlers have returned and the layout is calculated,
    /// so `rect` is a part of the widget as it will be then. Nothing is done
    /// if the widget is not in the layout then.
    pub fn scroll_to_rect(&mut self, rect: Rect) {
        self.system.request_scroll(ScrollRequest {
            widget: self.widget_id,
            rect: Some(rect),
            only_closest: false,
        });
    }

    /// Asks for the keyboard focus for the widget that handles the event.
    ///
    /// The focus moves after the handlers have returned and the styles are calculated:
    /// the widget receives `FocusEvent::In` with `FocusReason::Request`, and the widgets
    /// that contain it are asked to show it. Nothing is done if the widget cannot receive
    /// the focus then (it's not focusable, it's not in a window, or it's disabled or hidden).
    ///
    /// A parent that wants one of its children to have the focus uses
    /// `Widget::with_current` instead.
    pub fn request_focus(&mut self) {
        self.system.focus_requests.push(self.widget_id);
    }

    /// Registers a shortcut of the application: `handler` is called on the widget
    /// that handles the event when one of the key combinations is pressed in any
    /// window of the application. `handler` is normally a method of the widget
    /// (`Self::handler`, taking `Event<'_, ()>` and returning `anyhow::Result<()>`).
    ///
    /// Like a shortcut of a window (see `Window::on_shortcut`), it works whichever
    /// widget has the focus, even if that widget consumes the key press itself,
    /// and it's triggered each time the key press is repeated. The shortcuts
    /// of the window are triggered before the shortcuts of the application.
    ///
    /// Unlike the handlers registered in `Build::build`, the shortcut is not replaced
    /// when the widget is built again, so it should be registered once
    /// (e.g. in `Widget::added`). It belongs to the widget and is removed together
    /// with it. The returned handle is only needed to remove it earlier
    /// (see `System::remove_shortcut`).
    pub fn on_shortcut<W: Widget>(
        &mut self,
        combinations: KeyCombinations,
        handler: impl Handler<W, ()>,
    ) -> Shortcut {
        let triggered = EventEmitter::new().with_handler(self, handler);
        let id = Shortcut(self.system.next_shortcut_id);
        self.system.next_shortcut_id += 1;
        self.system.shortcuts.push(ShortcutEntry {
            id,
            widget: self.widget_id,
            combinations,
            triggered,
        });
        id
    }

    /// Creates a timer that ticks once after `duration`: `callback` is called
    /// on the widget that handles the event. `callback` is normally a method of the widget
    /// (`Self::handler`, taking `Event<'_, ()>` and returning `anyhow::Result<()>`).
    ///
    /// The timer belongs to the widget and is removed together with it.
    /// See `Timer` for how long it exists otherwise. The returned handle is only needed
    /// to change the timer later.
    pub fn add_timer<W: Widget>(
        &mut self,
        duration: Duration,
        callback: impl Handler<W, ()>,
    ) -> Timer {
        let deadline = self.system.now() + duration;
        self.add(deadline, duration, false, callback)
    }

    /// Creates a timer that ticks once at `instant`. See `add_timer`.
    pub fn add_timer_at<W: Widget>(
        &mut self,
        instant: Instant,
        callback: impl Handler<W, ()>,
    ) -> Timer {
        let duration = instant.saturating_duration_since(self.system.now());
        self.add(instant, duration, false, callback)
    }

    /// Creates a timer that ticks repeatedly: for the first time after `duration`,
    /// then every `duration` after the previous tick. See `add_timer`.
    ///
    /// If the application is late by a whole interval or more, the ticks
    /// that should have happened in the meantime are skipped.
    pub fn add_interval<W: Widget>(
        &mut self,
        duration: Duration,
        callback: impl Handler<W, ()>,
    ) -> Timer {
        let deadline = self.system.now() + duration;
        self.add(deadline, duration, true, callback)
    }

    /// Creates a timer that ticks repeatedly: for the first time at `instant`,
    /// then every `duration` after the previous tick. See `add_interval`.
    pub fn add_interval_at<W: Widget>(
        &mut self,
        instant: Instant,
        duration: Duration,
        callback: impl Handler<W, ()>,
    ) -> Timer {
        self.add(instant, duration, true, callback)
    }

    /// Sends a call to the widget that the reference is attached to
    /// (see `Widget::with_ref`): `handler` is called on that widget with an event
    /// that contains `payload`. The handler is normally a method of that widget,
    /// taking `Event<'_, E>` and returning `anyhow::Result<()>`:
    ///
    /// ```ignore
    /// event.system().call_widget(self.buddy_ref, Buddy::hello, payload);
    /// // ...
    /// impl Buddy {
    ///     pub fn hello(&mut self, event: Event<'_, MyPayload>) -> anyhow::Result<()> { .. }
    /// }
    /// ```
    ///
    /// The call is not made immediately: it is scheduled like a call of a handler
    /// of an emitted event (see `EventEmitter::emit`). The event gives the handler
    /// access to the style and the geometry of the widget that it's called on.
    /// If the handler returns an error, it is logged as a warning.
    ///
    /// The reference is looked up when the call is made. If it's not attached
    /// to a widget, the call is discarded. If it's attached to multiple widgets,
    /// a warning is logged and the handler is called on the first of them
    /// (the one that was added first). If the type of the widget is not `W`,
    /// an error is logged and the handler is not called.
    pub fn call_widget<W: Widget, E: Send + 'static>(
        &self,
        target: WidgetRef<W>,
        handler: impl FnOnce(&mut W, Event<'_, E>) -> anyhow::Result<()> + Send + 'static,
        payload: E,
    ) {
        self.call_dyn_widget(
            target,
            move |widget: &mut dyn Widget, event: Event<'_, E>| {
                let Some(widget) = widget.downcast_mut::<W>() else {
                    error!(
                        "widget reference expects a widget of type {}, got {widget:?}",
                        type_name::<W>()
                    );
                    return Ok(());
                };
                handler(widget, event)
            },
            payload,
        );
    }

    /// Sends a call to the widget that the reference is attached to,
    /// whatever its type is. See `call_widget`.
    pub fn call_dyn_widget<E: Send + 'static>(
        &self,
        target: impl Into<DynWidgetRef>,
        handler: impl FnOnce(&mut dyn Widget, Event<'_, E>) -> anyhow::Result<()> + Send + 'static,
        payload: E,
    ) {
        // If `system` is not used with a tree (which only happens in tests),
        // a warning is logged and nothing is called.
        match self.event_sender() {
            Some(queue) => queue.push_ref_call(target.into().id(), payload, handler),
            None => warn!(id = %self.widget_id, "no event queue, widget call is discarded"),
        }
    }

    fn add<W: Widget>(
        &mut self,
        deadline: Instant,
        duration: Duration,
        is_repeating: bool,
        callback: impl Handler<W, ()>,
    ) -> Timer {
        let callback = erase_handler(self.widget_id, callback);
        self.system
            .timers
            .add(self.widget_id, deadline, duration, is_repeating, callback)
    }
}

impl Deref for SystemContext<'_> {
    type Target = System;

    fn deref(&self) -> &System {
        self.system
    }
}

impl DerefMut for SystemContext<'_> {
    fn deref_mut(&mut self) -> &mut System {
        self.system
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
