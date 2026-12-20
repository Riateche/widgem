//! The winit event loop of an application.

use {
    crate::declarative::{
        app::{App, AppBuilder},
        event::{EventQueueSender, QueuedCall},
    },
    scoped_tls::scoped_thread_local,
    tracing::warn,
    winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
        window::WindowId,
    },
};

/// Event that is delivered to the application through the event loop.
#[derive(Debug)]
pub(crate) enum UserEvent {
    /// A pending call of an event handler.
    Call(QueuedCall),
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
        let sender = EventQueueSender::from_event_loop_proxy(self.proxy.clone());
        match builder.build_with_sender(sender, None) {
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
        if self.exit_status.is_none() {
            if let Some(status) = app.exit_status() {
                self.exit_status = Some(status);
                event_loop.exit();
            }
        }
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
        ACTIVE_EVENT_LOOP.set(event_loop, || {
            let Some(app) = &mut self.app else {
                warn!("cannot dispatch event when application doesn't exist: {event:?}");
                return;
            };
            match event {
                UserEvent::Call(call) => {
                    if let Err(error) = app.handle_call(call) {
                        warn!("failed to update the widgets after an event: {error:#}");
                    }
                }
            }
            self.needs_update = true;
        })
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
            let result = match event {
                WindowEvent::CloseRequested => app.close_requested(window),
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    app.set_window_scale(window, scale_factor as f32)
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
        ACTIVE_EVENT_LOOP.set(event_loop, || self.update(event_loop))
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        // The widgets are removed while the event loop still exists,
        // so the windows are closed properly.
        ACTIVE_EVENT_LOOP.set(event_loop, || self.app = None)
    }
}

/// Runs an application in an event loop until it quits. Returns the exit status.
pub(crate) fn run(builder: AppBuilder) -> anyhow::Result<i32> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut handler = Handler {
        builder: Some(builder),
        proxy: event_loop.create_proxy(),
        app: None,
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
