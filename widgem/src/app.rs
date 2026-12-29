//! Entry point: owns the persistent widget tree, keeps it up to date
//! and runs it in an event loop.

#[cfg(test)]
use {
    crate::{
        event::{DEFAULT_EVENT_QUEUE_CAPACITY, event_queue},
        input::FocusReason,
        key::KeyPath,
    },
    anyhow::bail,
};
use {
    crate::{
        event::{EventQueueReceiver, EventQueueSender},
        event_loop,
        input::{InputMethodEvent, KeyboardInput},
        style::{StyleSheet, Theme},
        system::{DEFAULT_AUTO_REPEAT_DELAY, DEFAULT_AUTO_REPEAT_INTERVAL, DEFAULT_LOCALE, System},
        text::use_first_font_as_default_family,
        tree::WidgetId,
        types::{Point, Rect, Size},
        ui::Ui,
        widget::{Widget, WidgetBox},
        widgets::{Window, WindowSizeHints},
    },
    anyhow::Context,
    cosmic_text::{FontSystem, fontdb},
    std::{
        mem,
        path::PathBuf,
        sync::Arc,
        time::{Duration, Instant},
    },
    tracing::warn,
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

#[cfg(test)]
mod tests;

/// How many times the layout is calculated in a row while widgets keep reading
/// a different geometry in `build` (see `BuildContext::geometry`).
const MAX_LAYOUT_PASSES: usize = 8;

/// How many times `App` handles the requests to show widgets that are made
/// while the previous ones are handled. See `App::update_styles_and_layout`.
const MAX_SCROLL_PASSES: usize = 8;

/// An application: the root widget and everything built from it.
#[derive(Debug)]
pub struct App {
    ui: Ui,
    /// Global state of the application, including the stylesheets and the fonts.
    system: System,
    /// Pending event handler calls for the widgets of the tree.
    event_receiver: EventQueueReceiver,
    /// Whether the tree has ever contained a `Window`.
    had_windows: bool,
    exit_after_last_window_closes: bool,
    quit_on_window_close: bool,
}

/// Options of a new application. Created by `App::builder`.
#[derive(Debug)]
pub struct AppBuilder {
    root: WidgetBox,
    theme: Theme,
    style_sheets: Vec<Arc<StyleSheet>>,
    system_fonts: bool,
    custom_font_paths: Vec<PathBuf>,
    fixed_scale: Option<f32>,
    auto_repeat_delay: Duration,
    auto_repeat_interval: Duration,
    exit_after_last_window_closes: bool,
    quit_on_window_close: bool,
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

    /// Sets the scale of all windows: the number of physical pixels in a logical pixel
    /// (see `Window::scale`). By default, each window get the scale factor from the OS.
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.fixed_scale = Some(scale);
        self
    }

    /// Sets how long a `Button` with `auto_repeat` (e.g. an arrow of a `ScrollBar`)
    /// has to be held down before it starts emitting `triggered` repeatedly.
    /// Default is 500 ms.
    pub fn with_auto_repeat_delay(mut self, delay: Duration) -> Self {
        self.auto_repeat_delay = delay;
        self
    }

    /// Sets the time between the `triggered` events that a `Button` with `auto_repeat`
    /// emits while it's held down. Default is 50 ms.
    pub fn with_auto_repeat_interval(mut self, interval: Duration) -> Self {
        self.auto_repeat_interval = interval;
        self
    }

    /// Sets whether the application quits when it no longer has any `Window` widgets,
    /// after having had at least one (see `run`). Default is `true`.
    pub fn with_exit_after_last_window_closes(mut self, enable: bool) -> Self {
        self.exit_after_last_window_closes = enable;
        self
    }

    /// Sets whether the application quits (with the status 0, see `System::exit`)
    /// when the user asks to close a `Window` that has no handler of `close_requested`
    /// (see `Window::on_close_requested`), e.g. with the close button of the window.
    /// Default is `true`.
    ///
    /// A window that has a handler only emits the event. The application doesn't quit
    /// because of this setting when a window is hidden or removed from the tree
    /// (see `with_exit_after_last_window_closes` for that).
    ///
    /// If it's `false`, a request to close a window without a handler has no effect.
    pub fn with_quit_on_window_close(mut self, enable: bool) -> Self {
        self.quit_on_window_close = enable;
        self
    }

    /// Creates the application, loads the fonts, expands the widget tree,
    /// calculates the styles and the layout.
    ///
    /// The application is not running in an event loop yet, so it has no OS windows.
    /// Use `run` to show it to the user.
    #[cfg(test)]
    pub(crate) fn build(self) -> anyhow::Result<App> {
        let (sender, receiver) = event_queue(DEFAULT_EVENT_QUEUE_CAPACITY);
        self.build_with_sender(sender, receiver)
    }

    /// Creates the application and runs it in an event loop: the `Window` widgets
    /// are shown as OS windows, and events are delivered to the widgets.
    ///
    /// It returns when the application quits: with the status passed to `System::exit`,
    /// or with 0 when the last window is closed
    /// (see `with_exit_after_last_window_closes`).
    ///
    /// Returns an error if the event loop or the application cannot be created.
    /// On some platforms, this function must be called from the main thread.
    pub fn run(self) -> anyhow::Result<i32> {
        event_loop::run(self)
    }

    /// Creates the application. `sender` adds event handler calls to a queue,
    /// `event_receiver` is the other side of that queue.
    pub(crate) fn build_with_sender(
        self,
        sender: EventQueueSender,
        event_receiver: EventQueueReceiver,
    ) -> anyhow::Result<App> {
        let mut system = System::new_with_font_system(self.create_font_system());
        system.set_fixed_scale(self.fixed_scale);
        system.set_auto_repeat_delay(self.auto_repeat_delay);
        system.set_auto_repeat_interval(self.auto_repeat_interval);
        for sheet in self.theme.style_sheets() {
            system.add_style_sheet(Arc::clone(sheet));
        }
        for sheet in self.style_sheets {
            system.add_style_sheet(sheet);
        }
        let ui = Ui::new(&mut system, self.root, sender);
        // The widgets are removed properly if an error is returned below.
        let mut app = App {
            ui,
            system,
            event_receiver,
            had_windows: false,
            exit_after_last_window_closes: self.exit_after_last_window_closes,
            quit_on_window_close: self.quit_on_window_close,
        };
        let root = app.ui.root();
        app.ui.expand(&mut app.system, root)?;
        app.update_all()?;
        Ok(app)
    }
}

impl App {
    /// Creates an application with the specified root widget and the built-in theme
    /// and runs it in an event loop until it quits. Returns the exit status.
    /// See `AppBuilder::run`.
    pub fn run(root: impl Widget) -> anyhow::Result<i32> {
        Self::builder(root).run()
    }

    /// Starts creating an application with the specified root widget.
    pub fn builder(root: impl Widget) -> AppBuilder {
        AppBuilder {
            root: root.boxed(),
            theme: Theme::default(),
            style_sheets: Vec::new(),
            system_fonts: true,
            custom_font_paths: Vec::new(),
            fixed_scale: None,
            auto_repeat_delay: DEFAULT_AUTO_REPEAT_DELAY,
            auto_repeat_interval: DEFAULT_AUTO_REPEAT_INTERVAL,
            exit_after_last_window_closes: true,
            quit_on_window_close: true,
        }
    }

    pub(crate) fn ui(&self) -> &Ui {
        &self.ui
    }

    #[cfg(test)]
    pub(crate) fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Global state of the application.
    pub(crate) fn system(&self) -> &System {
        &self.system
    }

    /// Global state of the application.
    #[cfg(test)]
    pub(crate) fn system_mut(&mut self) -> &mut System {
        &mut self.system
    }

    /// The user interface together with the global state that its methods require.
    #[cfg(test)]
    pub(crate) fn ui_and_system_mut(&mut self) -> (&mut Ui, &mut System) {
        (&mut self.ui, &mut self.system)
    }

    /// Brings the styles of all widgets up to date (see `Ui::update_styles`).
    pub(crate) fn update_styles(&mut self) {
        self.ui.update_styles(&mut self.system);
    }

    /// Brings the sizes and the positions of all widgets up to date
    /// (see `Ui::update_layout`). The styles should be up to date.
    pub(crate) fn update_layout(&mut self) {
        self.ui.update_layout(&mut self.system);
    }

    /// Sets the size of a `Window` and updates the layout (see `Ui::set_window_size`).
    /// The widgets that read their geometry in `build` are built again if it has changed.
    pub(crate) fn resized(&mut self, id: WidgetId, size: Option<Size>) -> anyhow::Result<()> {
        self.ui.set_window_size(id, size)?;
        self.update_layout_and_rebuild()
    }

    /// Draws a `Window` and the widgets in it into `pixmap` (see `Ui::draw_window`).
    /// The styles and the layout should be up to date.
    pub(crate) fn draw_window(
        &mut self,
        id: WidgetId,
        pixmap: &mut tiny_skia::Pixmap,
    ) -> anyhow::Result<()> {
        self.ui.draw_window(&mut self.system, id, pixmap)?;
        // The widgets tell where the input method should be shown when they are drawn.
        self.sync_native_ime();
        Ok(())
    }

    /// Brings the input methods of the OS windows up to date with the focus
    /// of the `Window` widgets (see `Ui::sync_native_ime`). Nothing is done
    /// if the application is not running in an event loop: there are no OS windows.
    fn sync_native_ime(&mut self) {
        if self.system.has_event_loop() {
            self.ui.sync_native_ime();
        }
    }

    /// Returns whether the OS window of a `Window` should be on the screen:
    /// the widget exists and neither it nor its ancestors are hidden by the style
    /// (`display: none`).
    fn is_window_shown(&self, id: WidgetId) -> bool {
        let style = self.ui.inherited_style(id);
        self.window(id).is_ok() && style.is_ok_and(|style| !style.is_hidden)
    }

    /// Shows the OS window of a `Window` if the widget is shown and hides it
    /// if the widget is hidden by the style (`display: none`). A window that is hidden
    /// keeps its OS window, so it's shown again at the same place.
    ///
    /// The event loop calls it for each window after `process_events`. A new OS window
    /// is hidden, and it must not be shown before its accessibility adapter is created,
    /// so this is not a part of `process_events`.
    pub(crate) fn sync_native_visibility(&mut self, id: WidgetId) {
        let is_shown = self.is_window_shown(id);
        let window = self.ui.widget_mut(id).ok();
        if let Some(window) = window.and_then(|widget| widget.downcast_mut::<Window>()) {
            window.sync_native_visible(is_shown);
        }
    }

    /// Gives the mouse pointer the shape that the widgets ask for in each OS window
    /// (see `Ui::cursor_icon`). Nothing is done if the application is not running
    /// in an event loop.
    fn sync_native_cursors(&mut self) {
        if !self.system.has_event_loop() {
            return;
        }
        let windows: Vec<WidgetId> = self.ui.windows().collect();
        for id in windows {
            let icon = self.ui.cursor_icon(id);
            let window = self.ui.widget_mut(id).ok();
            if let Some(window) = window.and_then(|widget| widget.downcast_mut::<Window>()) {
                window.sync_native_cursor(icon);
            }
        }
    }

    /// Sets the scale of a `Window` (see `Window::scale`) and updates the styles
    /// and the layout. Nothing is changed if the scale of all windows is set
    /// with `AppBuilder::with_scale`.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub(crate) fn scale_factor_changed(&mut self, id: WidgetId, scale: f32) -> anyhow::Result<()> {
        self.window(id)?;
        if self.system.fixed_scale().is_some() {
            return Ok(());
        }
        if let Some(window) = self.ui.widget_mut(id)?.downcast_mut::<Window>() {
            window.set_scale(scale);
        }
        self.update_styles();
        self.update_layout_and_rebuild()
    }

    /// Handles a request of the user to close a `Window` (this is what the close button
    /// of the window does) and processes all events. If the window has a handler
    /// of `close_requested`, the event is emitted. Otherwise, the application is asked
    /// to quit with the status 0, unless `AppBuilder::with_quit_on_window_close`
    /// has turned that off.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub(crate) fn close_requested(&mut self, id: WidgetId) -> anyhow::Result<()> {
        let close_requested = self.window(id)?.close_requested();
        if close_requested.has_receivers() {
            close_requested.emit(());
        } else if self.quit_on_window_close {
            self.system.exit(0);
        }
        self.process_events()
    }

    fn window(&self, id: WidgetId) -> anyhow::Result<&Window> {
        self.ui
            .widget(id)?
            .downcast_ref::<Window>()
            .with_context(|| format!("widget {id} is not a Window"))
    }

    /// Returns the `Window` that has the OS window with this id.
    pub(crate) fn window_by_winit_id(&self, id: winit::window::WindowId) -> Option<WidgetId> {
        self.ui.windows().find(|window| {
            self.window(*window)
                .is_ok_and(|window| window.winit_id() == Some(id))
        })
    }

    /// Returns the OS window of a `Window`, if it exists.
    pub(crate) fn native_window(&self, id: WidgetId) -> Option<Arc<winit::window::Window>> {
        self.window(id).ok()?.native_window()
    }

    /// Requests all OS windows to be drawn again.
    pub(crate) fn request_redraw(&self) {
        for id in self.ui.windows() {
            if let Ok(window) = self.window(id) {
                window.request_redraw();
            }
        }
    }

    /// Returns the status that the application should quit with, or `None`
    /// if it should keep running: the status passed to `System::exit`, or else 0
    /// if the tree has had `Window` widgets and has none of them now
    /// (unless it's turned off with `AppBuilder::with_exit_after_last_window_closes`).
    pub(crate) fn exit_status(&self) -> Option<i32> {
        if let Some(status) = self.system.exit_status() {
            return Some(status);
        }
        let all_closed = self.had_windows && self.ui.windows().next().is_none();
        if self.exit_after_last_window_closes && all_closed {
            return Some(0);
        }
        None
    }

    /// Dispatches a movement of the mouse pointer to `pos` in a `Window`
    /// (see `Ui::cursor_moved`) and processes all events. The position of the pointer
    /// on the desktop is remembered (see `System::cursor_pos_on_desktop`).
    ///
    /// Like the other functions that dispatch mouse events, returns an error
    /// if there is no such widget or if it's not a `Window`.
    pub(crate) fn cursor_moved(
        &mut self,
        window: WidgetId,
        device_id: DeviceId,
        pos: Point,
    ) -> anyhow::Result<()> {
        let inner_position = self.window(window)?.inner_position();
        self.system
            .set_cursor_pos_on_desktop(inner_position.map(|inner_position| inner_position + pos));
        let touched = self
            .ui
            .cursor_moved(&mut self.system, window, device_id, pos)?;
        self.expand_and_process_events(touched)
    }

    /// Remembers where the content area of the OS window of a `Window` is on the desktop
    /// (see `Window::inner_position`). To be called when the OS window is moved.
    /// `inner_position` is `None` if the OS doesn't tell where the window is.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub(crate) fn window_moved(
        &mut self,
        window: WidgetId,
        inner_position: Option<Point>,
    ) -> anyhow::Result<()> {
        let widget = self
            .ui
            .widget_mut(window)?
            .downcast_mut::<Window>()
            .with_context(|| format!("widget {window} is not a Window"))?;
        widget.set_inner_position(inner_position);
        Ok(())
    }

    /// Dispatches the mouse pointer leaving a `Window` (see `Ui::cursor_left`)
    /// and processes all events.
    pub(crate) fn cursor_left(&mut self, window: WidgetId) -> anyhow::Result<()> {
        let touched = self.ui.cursor_left(&mut self.system, window)?;
        self.expand_and_process_events(touched)
    }

    /// Dispatches a press or a release of a mouse button in a `Window`
    /// (see `Ui::mouse_input`) and processes all events.
    pub(crate) fn mouse_input(
        &mut self,
        window: WidgetId,
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
    ) -> anyhow::Result<()> {
        let touched = self
            .ui
            .mouse_input(&mut self.system, window, device_id, state, button)?;
        self.expand_and_process_events(touched)
    }

    /// Dispatches scrolling with the mouse wheel or a touchpad in a `Window`
    /// (see `Ui::mouse_wheel`) and processes all events.
    pub(crate) fn mouse_wheel(
        &mut self,
        window: WidgetId,
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    ) -> anyhow::Result<()> {
        let touched =
            self.ui
                .mouse_wheel(&mut self.system, window, device_id, delta, touch_phase)?;
        self.expand_and_process_events(touched)
    }

    /// Handles a `Window` getting or losing the input focus
    /// (see `Ui::window_focus_changed`) and processes all events.
    pub(crate) fn window_focus_changed(
        &mut self,
        window: WidgetId,
        is_focused: bool,
    ) -> anyhow::Result<()> {
        let touched = self
            .ui
            .window_focus_changed(&mut self.system, window, is_focused)?;
        self.expand_and_process_events(touched)
    }

    /// Brings the tree up to date with the widgets that have received an input event,
    /// then processes all events.
    fn expand_and_process_events(&mut self, touched: Vec<WidgetId>) -> anyhow::Result<()> {
        let result = self.ui.expand_many(&mut self.system, touched);
        self.process_events()?;
        result
    }

    /// Delivers a press or a release of a mouse button to the widget at `path` only
    /// (see `Ui::deliver_mouse_input`) and processes all events.
    ///
    /// Returns an error if there is no such widget or it does not have mouse events.
    #[cfg(test)]
    pub(crate) fn deliver_mouse_input(
        &mut self,
        path: &KeyPath,
        event: crate::input::MouseInputEvent,
    ) -> anyhow::Result<()> {
        let id = self.find(path)?;
        if self.ui.widget(id)?.as_widget_with_mouse_events().is_none() {
            bail!("widget at {path} does not have mouse events");
        }
        let touched = self.ui.deliver_mouse_input(&mut self.system, id, event)?;
        self.handle_events_and_update(touched)
    }

    /// Dispatches a key press or release to the widget at `path` and processes all events.
    /// The widget doesn't have to be focused.
    ///
    /// The before handlers registered for the `keyboard_input` of the widget are called,
    /// then its `keyboard_input` callback, then the after handlers (see `DeliveredEvent`).
    /// If the event is not consumed, the same is done for the key event delegate
    /// of the widget.
    ///
    /// Returns whether the event was consumed. Returns an error if there is no such widget
    /// or it does not have keyboard events.
    #[cfg(test)]
    pub(crate) fn keyboard_input(
        &mut self,
        path: &KeyPath,
        input: KeyboardInput,
    ) -> anyhow::Result<bool> {
        let id = self.find(path)?;
        if self.ui.widget(id)?.as_widget_with_key_events().is_none() {
            bail!("widget at {path} does not have keyboard events");
        }
        let (is_consumed, touched) = self.ui.keyboard_input(&mut self.system, id, input)?;
        self.handle_events_and_update(touched)?;
        Ok(is_consumed)
    }

    /// Handles a key press or release in a `Window` (see `Ui::window_keyboard_input`)
    /// and processes all events: the focused widget of the window receives the input,
    /// the shortcuts of the window are triggered, and an unconsumed Tab moves the focus.
    pub(crate) fn window_keyboard_input(
        &mut self,
        window: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<()> {
        let touched = self
            .ui
            .window_keyboard_input(&mut self.system, window, input)?;
        self.handle_events_and_update(touched)
    }

    /// Handles an input method event in a `Window`
    /// (see `Ui::window_input_method_event`) and processes all events.
    pub(crate) fn window_input_method_event(
        &mut self,
        window: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<()> {
        let touched = self
            .ui
            .window_input_method_event(&mut self.system, window, event)?;
        self.handle_events_and_update(touched)
    }

    /// Stores the modifier keys that are held down in a `Window`
    /// (see `Ui::set_modifiers`).
    pub(crate) fn modifiers_changed(
        &mut self,
        window: WidgetId,
        modifiers: ModifiersState,
    ) -> anyhow::Result<()> {
        self.ui.set_modifiers(window, modifiers)
    }

    /// Gives the keyboard focus of its window to the widget (see `Ui::set_focus`)
    /// and processes all events.
    #[cfg(test)]
    pub(crate) fn set_focus(&mut self, id: WidgetId, reason: FocusReason) -> anyhow::Result<()> {
        let touched = self.ui.set_focus(&mut self.system, id, reason)?;
        self.handle_events_and_update(touched)
    }

    /// Sets whether the accessibility tree of a `Window` is requested
    /// (see `Ui::set_accessibility_active`).
    pub(crate) fn set_accessibility_active(
        &mut self,
        window: WidgetId,
        is_active: bool,
    ) -> anyhow::Result<()> {
        self.ui.set_accessibility_active(window, is_active)
    }

    /// Returns what has changed in the accessibility tree of a `Window`
    /// (see `Ui::accessibility_update`). The application should be up to date
    /// (see `process_events`).
    pub(crate) fn accessibility_update(
        &mut self,
        window: WidgetId,
    ) -> Option<accesskit::TreeUpdate> {
        self.ui.accessibility_update(&mut self.system, window)
    }

    /// Handles an action that an assistive technology has requested for a node
    /// of the accessibility tree of a `Window` (see `Ui::accessibility_action`)
    /// and processes all events.
    pub(crate) fn accessibility_action(
        &mut self,
        window: WidgetId,
        request: accesskit::ActionRequest,
    ) -> anyhow::Result<()> {
        let touched = self
            .ui
            .accessibility_action(&mut self.system, window, request)?;
        self.handle_events_and_update(touched)
    }

    /// Calls the handlers of all pending events, including the events emitted by the handlers,
    /// and the callbacks of the timers whose time has come (see `System::now`),
    /// then brings the tree up to date with the widgets that have handled an event
    /// and calculates the styles and the layout. In an event loop, it also brings
    /// the OS windows up to date.
    ///
    /// Each timer ticks at most once per call.
    pub(crate) fn process_events(&mut self) -> anyhow::Result<()> {
        self.handle_events_and_update(Vec::new())
    }

    /// Does the same as `process_events` and also brings the tree up to date
    /// with the `touched` widgets, which have received an input event.
    ///
    /// The handlers of the pending events are called before that. So the events
    /// that the touched widgets have emitted while handling the input are handled
    /// by the time the widgets are built again.
    fn handle_events_and_update(&mut self, touched: Vec<WidgetId>) -> anyhow::Result<()> {
        let result = self.handle_events_and_expand_changed(touched);
        let timers_result = self.handle_timers();
        // Whatever was expanded successfully must be styled and arranged.
        let update_result = self.update_all();
        result.and(timers_result).and(update_result)
    }

    /// Calls the callbacks of the timers whose time has come, each timer at most once,
    /// then handles the events they have emitted and brings the tree up to date
    /// with the changed widgets.
    ///
    /// The timers are taken one by one, so a callback that resets or cancels
    /// another timer always prevents its tick.
    fn handle_timers(&mut self) -> anyhow::Result<()> {
        let now = self.system.now();
        self.system.timers_mut().start_pass();
        let mut changed = Vec::new();
        while let Some((id, callback)) = self.system.timers_mut().pop_ready(now) {
            changed.extend(self.ui.handle_timer(&mut self.system, id, &*callback));
        }
        self.handle_events_and_expand_changed(changed)
    }

    /// Time of the earliest tick of a timer: `process_events` should be called then.
    /// `None` if no timer is waiting for a tick.
    pub(crate) fn next_timer_deadline(&self) -> Option<Instant> {
        self.system.next_timer_deadline()
    }

    fn handle_events_and_expand_changed(
        &mut self,
        mut changed: Vec<WidgetId>,
    ) -> anyhow::Result<()> {
        loop {
            while let Some(call) = self.event_receiver.pop() {
                changed.extend(self.ui.handle_event(&mut self.system, call));
            }
            if changed.is_empty() {
                return Ok(());
            }
            self.ui
                .expand_many(&mut self.system, mem::take(&mut changed))?;
        }
    }

    /// Calculates the styles, brings the mouse grab and the keyboard focus up to date,
    /// calculates the layout, then creates the OS windows and brings their sizes
    /// up to date.
    ///
    /// The widgets that are notified of a change of the grab or the focus are built again, and the events
    /// they emit are handled, so this can return an error like `process_events`.
    fn update_all(&mut self) -> anyhow::Result<()> {
        let result = self.update_styles_and_layout();
        self.update_windows();
        self.sync_native_sizes();
        self.sync_native_ime();
        self.sync_native_cursors();
        if self.ui.windows().next().is_some() {
            self.had_windows = true;
        }
        result
    }

    /// Calculates the styles, brings the mouse grab and the keyboard focus up to date
    /// and calculates the layout.
    ///
    /// The widgets that are notified of a change of the grab or the focus are built again,
    /// as well as the widgets that have read their geometry in `build`
    /// (see `BuildContext::geometry`) when it's different after the layout is calculated.
    /// The events they emit are handled, and everything is calculated again.
    /// This is repeated until no widget has to be built again, but the layout
    /// is calculated at most `MAX_LAYOUT_PASSES` times.
    ///
    /// Then the requests to show widgets are handled (see `SystemContext::scroll_to_rect`):
    /// each request is delivered to the widgets that contain its widget, starting with
    /// the closest one (see `Ui::deliver_scroll_request`). Everything above is done
    /// after each of them, so the next one gets the request according to the new layout.
    fn update_styles_and_layout(&mut self) -> anyhow::Result<()> {
        let mut result = self.settle_styles_and_layout();
        let mut keep = |handled: anyhow::Result<()>| {
            if result.is_ok() {
                result = handled;
            }
        };
        for pass in 1.. {
            let requests = self.system.take_scroll_requests();
            if requests.is_empty() {
                break;
            }
            // A handler of a request can make another request.
            if pass > MAX_SCROLL_PASSES {
                warn!(
                    "requests to show widgets are made in response to each other: \
                     {requests:?} are not handled"
                );
                break;
            }
            for request in requests {
                let mut below = request.widget;
                while let Some((scrolled, touched)) =
                    self.ui
                        .deliver_scroll_request(&mut self.system, request, below)
                {
                    below = scrolled;
                    keep(self.handle_events_and_expand_changed(touched));
                    keep(self.settle_styles_and_layout());
                    if request.only_closest {
                        break;
                    }
                }
            }
        }
        result
    }

    /// Does what `update_styles_and_layout` does before the requests to show widgets
    /// are handled.
    fn settle_styles_and_layout(&mut self) -> anyhow::Result<()> {
        let mut result = Ok(());
        let mut keep = |handled: anyhow::Result<()>| {
            if result.is_ok() {
                result = handled;
            }
        };
        for pass in 1.. {
            loop {
                self.update_styles();
                // The styles tell which widgets can grab the mouse and which can be focused.
                let mut touched = self.ui.update_mouse_grab(&mut self.system);
                touched.extend(self.ui.update_focus(&mut self.system));
                if touched.is_empty() {
                    break;
                }
                keep(self.handle_events_and_expand_changed(touched));
            }
            self.update_layout();
            let stale = self.ui.widgets_with_stale_geometry();
            if stale.is_empty() {
                break;
            }
            if pass >= MAX_LAYOUT_PASSES {
                warn!(
                    "widgets {stale:?} read a different geometry in `build` \
                     after each of {pass} calculations of the layout"
                );
                break;
            }
            keep(self.handle_events_and_expand_changed(stale));
        }
        result
    }

    /// Calculates the layout. If a widget that has read its geometry in `build`
    /// has to be built again, does the same as `update_styles_and_layout`.
    fn update_layout_and_rebuild(&mut self) -> anyhow::Result<()> {
        self.update_layout();
        let is_settled = self.ui.widgets_with_stale_geometry().is_empty();
        if is_settled && !self.system.has_scroll_requests() {
            return Ok(());
        }
        self.update_styles_and_layout()
    }

    /// Creates the OS windows of the `Window` widgets that don't have them,
    /// with the sizes calculated by the layout. Nothing is done if the application
    /// is not running in an event loop.
    fn update_windows(&mut self) {
        if !self.system.has_event_loop() {
            return;
        }
        let new_windows: Vec<WidgetId> = self
            .ui
            .windows()
            .filter(|id| self.window(*id).is_ok_and(Window::needs_native))
            .collect();
        for id in new_windows {
            // A hidden window is created when it's shown.
            let Some(hints) = self.window_size_hints(id) else {
                continue;
            };
            let position = self.window(id).ok().and_then(Window::initial_position);
            let work_area = self
                .system
                .work_area(position.map(|request| request.anchor()));
            let size = match self.window(id) {
                Ok(window) => window.initial_size(hints, work_area),
                Err(_) => hints.initial_size(work_area),
            };
            if size != hints.preferred {
                // The layout gives the preferred size to a window whose size is not set.
                if let Err(error) = self.resized(id, Some(size)) {
                    warn!(%id, "failed to update a window after choosing its size: {error:#}");
                }
            }
            // The content of the window is arranged in its final size by now.
            let item_rect = position
                .and_then(|request| request.item())
                .and_then(|item| self.ui.ref_rect_in_window(id, item));
            let is_rescaled = match self.init_native_window(id, hints, work_area, item_rect) {
                Ok(is_rescaled) => is_rescaled,
                Err(error) => {
                    warn!(%id, "failed to create a window: {error:#}");
                    false
                }
            };
            if is_rescaled {
                // The preferred size was calculated for another scale.
                self.update_styles();
                if let Err(error) = self.update_layout_and_rebuild() {
                    warn!(%id, "failed to update a window after a change of the scale: {error:#}");
                }
                if let (Some(size), Ok(window)) = (self.window_size(id), self.window(id)) {
                    window.request_native_size(size);
                }
            }
        }
    }

    /// Size of a window calculated by the layout.
    fn window_size(&self, id: WidgetId) -> Option<Size> {
        Some(self.ui.geometry(id).ok()??.size)
    }

    /// Sizes of a window that follow from its content.
    ///
    /// Returns `None` if there is no such window or it doesn't take part
    /// in the layout: it's hidden.
    fn window_size_hints(&mut self, id: WidgetId) -> Option<WindowSizeHints> {
        let hints = self.ui.size_hint(&mut self.system, id, None).ok()?;
        let min_width = hints.min.x();
        // The content is the tallest when it has the minimal width.
        let narrow = self
            .ui
            .size_hint(&mut self.system, id, Some(min_width))
            .ok()?;
        Some(WindowSizeHints {
            min: Size::new(min_width, narrow.min.y()),
            preferred: hints.preferred,
        })
    }

    fn init_native_window(
        &mut self,
        id: WidgetId,
        hints: WindowSizeHints,
        work_area: Option<Rect>,
        item_rect: Option<Rect>,
    ) -> anyhow::Result<bool> {
        let window = self
            .ui
            .widget_mut(id)?
            .downcast_mut::<Window>()
            .with_context(|| format!("widget {id} is not a Window"))?;
        window.init_native(&mut self.system, hints, work_area, item_rect)
    }

    /// Tells the OS windows about the sizes that follow from the content
    /// of the `Window` widgets: the user cannot make a window smaller than
    /// its minimal size, and a window grows when its content needs more space
    /// (see `Window::sync_native_size`). Nothing is done if the application
    /// is not running in an event loop.
    fn sync_native_sizes(&mut self) {
        if !self.system.has_event_loop() {
            return;
        }
        let windows: Vec<WidgetId> = self
            .ui
            .windows()
            .filter(|id| {
                self.window(*id)
                    .is_ok_and(|window| window.native_window().is_some())
            })
            .collect();
        let mut is_resized = false;
        for id in windows {
            let Some(hints) = self.window_size_hints(id) else {
                continue;
            };
            let window = self
                .ui
                .widget_mut(id)
                .ok()
                .and_then(|widget| widget.downcast_mut::<Window>());
            let Some(size) = window.and_then(|window| window.sync_native_size(hints)) else {
                continue;
            };
            if self.ui.set_window_size(id, Some(size)).is_ok() {
                is_resized = true;
            }
        }
        if is_resized {
            if let Err(error) = self.update_layout_and_rebuild() {
                warn!("failed to update the windows after resizing them: {error:#}");
            }
        }
    }

    #[cfg(test)]
    fn find(&self, path: &KeyPath) -> anyhow::Result<WidgetId> {
        self.ui
            .find(path)
            .with_context(|| format!("no widget at {path}"))
    }
}

/// Removes all widgets, notifying each of them (see `Widget::removed`):
/// the successors of a widget before the widget itself, so the root widget is the last.
impl Drop for App {
    fn drop(&mut self) {
        self.ui.clear(&mut self.system);
    }
}
