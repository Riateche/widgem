//! The winit event loop of an application.

use {
    crate::{
        declarative::{
            app::{App, AppBuilder},
            event::{DEFAULT_EVENT_QUEUE_CAPACITY, event_queue_with_waker},
            input::{InputMethodEvent, KeyboardInput},
            surface::WindowSurface,
            tree::WidgetId,
        },
        types::{PhysicalPixels, Point},
    },
    accesskit_winit::Adapter,
    scoped_tls::scoped_thread_local,
    std::{
        collections::{HashMap, hash_map},
        panic::{AssertUnwindSafe, catch_unwind},
    },
    tracing::{trace, warn},
    winit::{
        application::ApplicationHandler,
        event::{ElementState, WindowEvent},
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
        window::WindowId,
    },
};

/// Event that is delivered to the application through the event loop.
#[derive(Debug)]
pub(crate) enum UserEvent {
    /// An event handler call has been added to the event queue of the application.
    Wake,
    /// An assistive technology has requested something from a window.
    Accesskit(accesskit_winit::Event),
}

/// The accessibility adapters of the windows send their events with this.
impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accesskit(event)
    }
}

scoped_thread_local!(static ACTIVE_EVENT_LOOP: ActiveEventLoop);

/// Calls `f` with the event loop if the current thread is handling an event
/// of the event loop. Otherwise, returns `None`: the application is not running
/// in an event loop (e.g. in tests) or it's not started yet.
pub(crate) fn with_active_event_loop<R>(f: impl FnOnce(&ActiveEventLoop) -> R) -> Option<R> {
    if ACTIVE_EVENT_LOOP.is_set() {
        Some(ACTIVE_EVENT_LOOP.with(f))
    } else {
        None
    }
}

struct Handler {
    /// Options of the application until it's created.
    builder: Option<AppBuilder>,
    proxy: EventLoopProxy<UserEvent>,
    app: Option<App>,
    /// Surfaces of the OS windows that have been drawn on. A surface keeps
    /// its window open.
    surfaces: HashMap<WindowId, WindowSurface>,
    /// What connects the OS windows to the assistive technologies. `None` for a window
    /// whose adapter has failed: such a window has no accessibility.
    accesskit_adapters: HashMap<WindowId, Option<Adapter>>,
    /// Whether something has happened since the styles, the layout and the windows
    /// were brought up to date.
    needs_update: bool,
    exit_status: Option<i32>,
    /// The error that made the event loop quit.
    error: Option<anyhow::Error>,
}

impl Handler {
    /// Creates the application when the event loop starts.
    ///
    /// It cannot be done earlier: the widgets need the event loop to find out
    /// the scale of the monitor and to create windows.
    fn init(&mut self, event_loop: &ActiveEventLoop) {
        let Some(builder) = self.builder.take() else {
            return;
        };
        let proxy = self.proxy.clone();
        let (sender, receiver) = event_queue_with_waker(DEFAULT_EVENT_QUEUE_CAPACITY, move || {
            if proxy.send_event(UserEvent::Wake).is_err() {
                warn!("event loop is closed, pending events will not be handled");
            }
        });
        match builder.build_with_sender(sender, receiver) {
            Ok(app) => {
                self.app = Some(app);
                self.needs_update = true;
            }
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    /// Brings the application up to date and quits the event loop if it's time to.
    fn update(&mut self, event_loop: &ActiveEventLoop) {
        if !self.needs_update {
            return;
        }
        self.needs_update = false;
        let Some(app) = &mut self.app else {
            return;
        };
        if let Err(error) = app.process_events() {
            warn!("failed to update the application: {error:#}");
        }
        // The windows of the removed widgets are closed by this.
        self.surfaces
            .retain(|id, _| app.window_by_winit_id(*id).is_some());
        self.accesskit_adapters
            .retain(|id, _| app.window_by_winit_id(*id).is_some());
        sync_accessibility(app, &mut self.accesskit_adapters, &self.proxy, event_loop);
        // Anything could have changed. The request must stay after `sync_accessibility`:
        // on Windows, a new window is not drawn unless a redraw is requested again
        // after its accessibility adapter is created.
        app.request_redraw();
        if self.exit_status.is_none() {
            if let Some(status) = app.exit_status() {
                self.exit_status = Some(status);
                event_loop.exit();
            }
        }
    }

    /// Handles a request of an assistive technology.
    fn handle_accesskit_event(&mut self, event: accesskit_winit::Event) {
        let Some(app) = &mut self.app else {
            return;
        };
        let Some(window) = app.window_by_winit_id(event.window_id) else {
            return;
        };
        let result = match event.window_event {
            // The tree is passed to the adapter by the update that follows.
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                app.set_accessibility_active(window, true)
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                trace!(%window, ?request, "accessibility action");
                app.accessibility_action(window, request)
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                app.set_accessibility_active(window, false)
            }
        };
        if let Err(error) = result {
            warn!("failed to handle accessibility event: {error:#}");
        }
        self.needs_update = true;
    }

    /// Draws the widgets of a window on its OS window.
    fn draw(&mut self, winit_id: WindowId, window: WidgetId) -> anyhow::Result<()> {
        let Some(app) = &mut self.app else {
            return Ok(());
        };
        let surface = match self.surfaces.entry(winit_id) {
            hash_map::Entry::Occupied(entry) => entry.into_mut(),
            hash_map::Entry::Vacant(entry) => {
                let Some(native_window) = app.native_window(window) else {
                    return Ok(());
                };
                entry.insert(WindowSurface::new(native_window)?)
            }
        };
        surface.draw(app, window)
    }
}

impl ApplicationHandler<UserEvent> for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        ACTIVE_EVENT_LOOP.set(event_loop, || {
            event_loop.set_control_flow(ControlFlow::Wait);
            self.init(event_loop);
        })
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            // The call is already in the event queue of the application (see
            // `event_queue_with_waker`). It's handled by `update` along with the calls
            // added by other events.
            UserEvent::Wake => self.needs_update = true,
            UserEvent::Accesskit(event) => {
                ACTIVE_EVENT_LOOP.set(event_loop, || self.handle_accesskit_event(event));
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        ACTIVE_EVENT_LOOP.set(event_loop, || {
            let Some(app) = &mut self.app else {
                return;
            };
            let Some(window) = app.window_by_winit_id(window_id) else {
                if !matches!(event, WindowEvent::Destroyed | WindowEvent::RedrawRequested) {
                    warn!("missing window widget when dispatching event: {event:?}");
                }
                return;
            };
            if let Some(Some(adapter)) = self.accesskit_adapters.get_mut(&window_id) {
                if let Some(native_window) = app.native_window(window) {
                    adapter.process_event(&native_window, &event);
                }
            }
            let result = match event {
                WindowEvent::RedrawRequested => {
                    if let Err(error) = self.draw(window_id, window) {
                        warn!("failed to draw a window: {error:#}");
                    }
                    // Nothing is changed by drawing, and an update requests
                    // the windows to be drawn again.
                    return;
                }
                WindowEvent::CloseRequested => app.close_requested(window),
                // The widgets are arranged in the new size, and the update
                // that follows requests the window to be drawn again.
                WindowEvent::Resized(size) => app.resized(window, Some(size.into())),
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    app.scale_factor_changed(window, scale_factor as f32)
                }
                WindowEvent::CursorMoved {
                    device_id,
                    position,
                    ..
                } => {
                    // At least on macOS, the position has to be rounded down to match
                    // the way the mouse pointer is displayed.
                    let pos = Point::new(
                        PhysicalPixels::from_i32(position.x.floor() as i32),
                        PhysicalPixels::from_i32(position.y.floor() as i32),
                    );
                    app.cursor_moved(window, device_id, pos)
                }
                // The event has the position of the window with its decorations.
                WindowEvent::Moved(_) => {
                    let native_window = app.native_window(window);
                    let inner_position =
                        native_window.and_then(|native_window| native_window.inner_position().ok());
                    app.window_moved(window, inner_position.map(Point::from))
                }
                WindowEvent::CursorLeft { .. } => app.cursor_left(window),
                WindowEvent::MouseInput {
                    device_id,
                    state,
                    button,
                } => app.mouse_input(window, device_id, state, button),
                WindowEvent::MouseWheel {
                    device_id,
                    delta,
                    phase,
                } => app.mouse_wheel(window, device_id, delta, phase),
                WindowEvent::Focused(is_focused) => app.window_focus_changed(window, is_focused),
                WindowEvent::ModifiersChanged(modifiers) => {
                    app.modifiers_changed(window, modifiers.state())
                }
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                } => {
                    // The OS reports the keys that are already held down when the window
                    // becomes active as synthetic presses: the user has pressed them
                    // for another window. Synthetic releases are handled, so a widget
                    // doesn't stay pressed.
                    if is_synthetic && event.state == ElementState::Pressed {
                        return;
                    }
                    let modifiers = app.ui().modifiers(window);
                    let input = KeyboardInput::from_winit(&event, modifiers);
                    trace!(%window, ?input, "keyboard input");
                    app.window_keyboard_input(window, input)
                }
                WindowEvent::Ime(ime) => {
                    app.window_input_method_event(window, InputMethodEvent::new(ime))
                }
                _ => return,
            };
            if let Err(error) = result {
                warn!("failed to handle window event: {error:#}");
            }
            self.needs_update = true;
        })
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        ACTIVE_EVENT_LOOP.set(event_loop, || {
            let is_timer_ready = self.app.as_ref().is_some_and(|app| {
                app.next_timer_deadline()
                    .is_some_and(|deadline| deadline <= app.system().now())
            });
            if is_timer_ready {
                self.needs_update = true;
            }
            self.update(event_loop);
            // The event loop wakes up for the next tick of a timer.
            let deadline = self.app.as_ref().and_then(App::next_timer_deadline);
            event_loop.set_control_flow(match deadline {
                Some(deadline) => ControlFlow::WaitUntil(deadline),
                None => ControlFlow::Wait,
            });
        })
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        // The widgets are removed while the event loop still exists,
        // so the windows are closed properly.
        ACTIVE_EVENT_LOOP.set(event_loop, || {
            self.surfaces.clear();
            self.accesskit_adapters.clear();
            self.app = None;
        })
    }
}

/// Connects the OS windows to the assistive technologies: creates the accessibility
/// adapters of the new windows and shows these windows, then passes the changes
/// of the accessibility trees to the adapters. The windows whose widgets are hidden
/// by the style are hidden as well (see `App::sync_native_visibility`).
///
/// A window is created hidden (see `Window::init_native`), because its adapter
/// must be created before the window is shown for the first time.
fn sync_accessibility(
    app: &mut App,
    adapters: &mut HashMap<WindowId, Option<Adapter>>,
    proxy: &EventLoopProxy<UserEvent>,
    event_loop: &ActiveEventLoop,
) {
    let windows: Vec<WidgetId> = app.ui().windows().collect();
    for window in windows {
        let Some(native_window) = app.native_window(window) else {
            continue;
        };
        let adapter = match adapters.entry(native_window.id()) {
            hash_map::Entry::Occupied(entry) => entry.into_mut(),
            hash_map::Entry::Vacant(entry) => {
                let adapter =
                    Adapter::with_event_loop_proxy(event_loop, &native_window, proxy.clone());
                entry.insert(Some(adapter))
            }
        };
        // The adapter exists, so the window can be shown. A window whose widget
        // is hidden by the style is hidden, and shown again when the widget is.
        app.sync_native_visibility(window);
        let Some(active_adapter) = adapter else {
            continue;
        };
        // Nothing is returned for a window that no assistive technology works with.
        let Some(update) = app.accessibility_update(window) else {
            continue;
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            active_adapter.update_if_active(|| update);
        }));
        if result.is_err() {
            warn!(%window, "accesskit panicked, disabling the accessibility of the window");
            *adapter = None;
            if let Err(error) = app.set_accessibility_active(window, false) {
                warn!("failed to deactivate accessibility: {error:#}");
            }
        }
    }
}

/// Runs an application in an event loop until it quits. Returns the exit status.
pub(crate) fn run(builder: AppBuilder) -> anyhow::Result<i32> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut handler = Handler {
        builder: Some(builder),
        proxy: event_loop.create_proxy(),
        app: None,
        surfaces: HashMap::new(),
        accesskit_adapters: HashMap::new(),
        needs_update: false,
        exit_status: None,
        error: None,
    };
    event_loop.run_app(&mut handler)?;
    if let Some(error) = handler.error {
        return Err(error);
    }
    Ok(handler.exit_status.unwrap_or(0))
}
