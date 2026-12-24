use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
                WidgetWithAccessibility,
            },
            build_context::BuildContext,
            build_output::BuildOutput,
            children::Children,
            event::{Event, EventEmitter, Handler},
            input::{MouseEvents, WidgetWithMouseEvents},
            key::Key,
            property::Property,
            style::{
                PseudoClasses, Style, WidgetWithBackground, WidgetWithLayoutStyle, WidgetWithStyle,
            },
            system::System,
            widget::{
                Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon,
            },
        },
        types::{Rect, Size},
    },
    anyhow::bail,
    std::sync::Arc,
    tracing::info,
    winit::{
        dpi::{PhysicalPosition, PhysicalSize},
        window::{WindowAttributes, WindowId},
    },
};

#[cfg(test)]
mod tests;

/// Difference between the scale of a `Window` and the scale factor of its OS window
/// that makes the widget take the scale of the OS window.
const SCALE_TOLERANCE: f32 = 0.1;

/// OS window of a `Window` that is in a tree. A clone doesn't have it.
#[derive(Debug, Default)]
struct NativeWindow {
    /// It's shared with the surface that the window is drawn on.
    window: Option<Arc<winit::window::Window>>,
    /// Whether creating the window has failed. It's not attempted again.
    creation_failed: bool,
    /// Whether the input method is enabled in the window (see `Window::sync_ime`).
    /// A new window has it disabled.
    is_ime_allowed: bool,
    /// The area that the window was told to show the input method next to.
    ime_cursor_area: Option<Rect>,
}

impl Clone for NativeWindow {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// A widget that displays an OS window.
///
/// The children are arranged like the children of a `Layout`.
///
/// The OS window exists while the widget is in the tree of an application
/// that is running in an event loop (see `AppBuilder::run`). It's created
/// with the preferred size of the widget and displays the widgets in it
/// (see `Ui::draw_window`). When the size of the OS window changes
/// (e.g. the user resizes it), the widget takes that size and keeps it
/// (see `Ui::set_window_size`). The window is closed when the widget
/// is removed from the tree. The close button of the window only emits
/// the `close_requested` event: to close the window, the widget that builds
/// it must handle the event and stop building it.
///
/// The widget has the `:active` pseudo-class while its OS window is the active window
/// of the OS: the one that receives the keyboard input.
#[derive(Debug, Clone)]
pub struct Window {
    title: Property<String>,
    children: Children,
    close_requested: EventEmitter<()>,
    mouse_events: MouseEvents,
    style: Style,
    accessibility: Accessibility,
    common: WidgetCommon,
    /// Number of physical pixels in a logical pixel in this window.
    /// It's a state of a persistent widget: it's set by `added`.
    scale: f32,
    /// Whether the OS window is the active window of the OS.
    is_active: bool,
    native: NativeWindow,
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: Property::specified(title.into()),
            children: Children::new(),
            close_requested: EventEmitter::default(),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
            scale: 1.0,
            is_active: false,
            native: NativeWindow::default(),
        }
    }

    /// Registers a handler of the `close_requested` event: the user has asked
    /// to close the window (e.g. with its close button).
    ///
    /// The window is not closed by this: it's closed when it's no longer built.
    pub fn on_close_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self {
        self.close_requested.add_handler(ctx, handler);
        self
    }

    pub(crate) fn close_requested(&self) -> &EventEmitter<()> {
        &self.close_requested
    }

    /// Number of physical pixels in a logical pixel in this window. The sizes
    /// of the content of the window are multiplied by it.
    ///
    /// It's the scale factor that the OS uses for the window, or the scale
    /// set with `AppBuilder::with_scale`. It's 1.0 for a widget that is not in a tree.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Whether the OS window is the active window of the OS: the one that receives
    /// the keyboard input. The widget has the `:active` pseudo-class while the window is active.
    ///
    /// It's `false` for a widget that is not in a tree and until the OS reports
    /// that the window is active (see `Ui::window_focus_changed`).
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    pub(crate) fn set_active(&mut self, is_active: bool) {
        self.is_active = is_active;
    }

    /// Returns the id of the OS window, if it exists.
    pub(crate) fn winit_id(&self) -> Option<WindowId> {
        Some(self.native.window.as_ref()?.id())
    }

    /// Returns the OS window, if it exists.
    pub(crate) fn native_window(&self) -> Option<Arc<winit::window::Window>> {
        self.native.window.clone()
    }

    /// Requests the OS window to be drawn again, if it exists.
    pub(crate) fn request_redraw(&self) {
        if let Some(window) = &self.native.window {
            window.request_redraw();
        }
    }

    /// Brings the input method of the OS window up to date, if the window exists.
    /// Only what has changed is passed to the OS.
    ///
    /// - `is_allowed`: whether the input method is enabled: a widget that accepts
    ///   its events has the keyboard focus.
    /// - `cursor_area`: where the input method should show its window,
    ///   in the coordinates of the window. `None` keeps the previous area.
    /// - `reset`: whether the input method must discard the text that
    ///   is being composed. It's done by disabling the input method and enabling it again.
    pub(crate) fn sync_ime(&mut self, is_allowed: bool, cursor_area: Option<Rect>, reset: bool) {
        let native = &mut self.native;
        let Some(window) = &native.window else {
            return;
        };
        if is_allowed != native.is_ime_allowed {
            window.set_ime_allowed(is_allowed);
            native.is_ime_allowed = is_allowed;
            // The area is passed again to the input method that is enabled.
            native.ime_cursor_area = None;
        } else if reset && is_allowed {
            window.set_ime_allowed(false);
            window.set_ime_allowed(true);
            native.ime_cursor_area = None;
        }
        if !is_allowed {
            return;
        }
        if let Some(area) = cursor_area {
            if native.ime_cursor_area != Some(area) {
                window.set_ime_cursor_area(
                    PhysicalPosition::from(area.top_left()),
                    PhysicalSize::from(area.size()),
                );
                native.ime_cursor_area = Some(area);
            }
        }
    }

    /// Returns `true` if the OS window doesn't exist and can be created.
    pub(crate) fn needs_native(&self) -> bool {
        self.native.window.is_none() && !self.native.creation_failed
    }

    /// Creates the OS window with the inner size `size`, if it doesn't exist.
    /// Nothing is created if the application is not running in an event loop.
    ///
    /// The window is created hidden: the accessibility adapter of a window
    /// must be created before the window is shown for the first time. The event loop
    /// shows the window after that.
    ///
    /// Returns `true` if the scale of the widget has been replaced by the scale
    /// factor of the new window: it was not what `added` had expected.
    pub(crate) fn init_native(&mut self, system: &mut System, size: Size) -> anyhow::Result<bool> {
        if !self.needs_native() {
            return Ok(false);
        }
        let attributes = WindowAttributes::default()
            .with_title(self.title())
            .with_inner_size(PhysicalSize::<u32>::from(size))
            .with_visible(false);
        let window = match system.create_window(attributes) {
            Ok(Some(window)) => window,
            Ok(None) => return Ok(false),
            Err(error) => {
                self.native.creation_failed = true;
                return Err(error);
            }
        };
        let real_scale = window.scale_factor() as f32;
        self.native.window = Some(Arc::new(window));
        if system.fixed_scale().is_none() && (self.scale - real_scale).abs() >= SCALE_TOLERANCE {
            info!(
                "rescaling window after creating it: {} -> {real_scale}",
                self.scale
            );
            self.scale = real_scale;
            return Ok(true);
        }
        Ok(false)
    }

    /// Requests the OS window to have the inner size `size`, if it exists.
    pub(crate) fn request_native_size(&self, size: Size) {
        if let Some(window) = &self.native.window {
            // The new size is reported with an event if it's applied later.
            let _ = window.request_inner_size(PhysicalSize::<u32>::from(size));
        }
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn title(&self) -> &str {
        self.title.get()
    }
}

impl Build for Window {
    /// Returns the children.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Window {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            title,
            children,
            close_requested,
            mouse_events,
            style,
            accessibility,
            common,
            scale: _,
            is_active: _,
            native: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        let title_flags = self.title.update(title);
        if title_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_title(self.title.get());
            }
        }
        flags |= title_flags;
        flags |= self.children.update(children);
        flags |= self.close_requested.update(close_requested);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// Sets the scale to the one that the OS window is expected to have,
    /// so that the preferred size of the window is calculated for it.
    fn added(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        self.scale = event.system().guess_window_scale();
        Ok(())
    }

    /// Releases the OS window. It's closed when its surface is dropped as well,
    /// which the event loop does after the pending events are handled.
    fn removed(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.native = NativeWindow::default();
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        if self.is_active {
            PseudoClasses::ACTIVE
        } else {
            PseudoClasses::empty()
        }
    }

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn as_widget_with_accessibility(&self) -> Option<&dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn as_widget_with_accessibility_mut(&mut self) -> Option<&mut dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<MouseEvents> for Window {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Window {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Window {}

impl AsRef<Accessibility> for Window {
    fn as_ref(&self) -> &Accessibility {
        &self.accessibility
    }
}

impl AsMut<Accessibility> for Window {
    fn as_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }
}

impl WidgetWithAccessibility for Window {
    /// Returns a node with the role of a window and the title as its label.
    /// It's the root of the accessibility tree of the window.
    fn accessibility_nodes(
        &mut self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::Window);
        node.set_label(self.title());
        Ok(Some(node.into()))
    }

    /// Returns an error: the node has no actions.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        bail!("unsupported action of a window: {:?}", event.data().action)
    }
}

impl AsRef<Style> for Window {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Window {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Window {}

impl WidgetWithBackground for Window {}
impl WidgetWithLayoutStyle for Window {}
