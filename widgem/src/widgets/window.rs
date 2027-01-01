use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::{Event, EventEmitter, Handler},
        input::{KeyboardInput, MouseEvents, WidgetWithMouseEvents},
        property::Property,
        shortcut::KeyCombinations,
        style::{
            PseudoClasses, Style, WidgetWithBackground, WidgetWithLayoutStyle, WidgetWithStyle,
        },
        system::System,
        types::{PhysicalPixels, Point, Rect, Size},
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
        widget_ref::DynWidgetRef,
    },
    anyhow::bail,
    derive_more::Debug,
    std::{
        cmp::{max, min},
        sync::Arc,
    },
    tracing::{info, trace},
    winit::{
        dpi::{PhysicalPosition, PhysicalSize},
        window::{CursorIcon, WindowAttributes, WindowId, WindowLevel},
    },
};

#[cfg(target_os = "macos")]
use winit::platform::macos::{WindowAttributesExtMacOS, WindowExtMacOS};
#[cfg(windows)]
use winit::platform::windows::{WindowAttributesExtWindows, WindowExtWindows};
#[cfg(all(unix, not(target_vendor = "apple")))]
use winit::platform::x11::WindowAttributesExtX11;

#[cfg(test)]
mod tests;

/// Difference between the scale of a `Window` and the scale factor of its OS window
/// that makes the widget take the scale of the OS window.
const SCALE_TOLERANCE: f32 = 0.1;

/// Sizes of a `Window` that follow from its content, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowSizeHints {
    /// The smallest size that the content fits in. The user cannot make
    /// the OS window smaller.
    pub min: Size,
    /// The size that the content prefers.
    pub preferred: Size,
}

impl WindowSizeHints {
    /// Returns the size that a new OS window is created with: the preferred size,
    /// but not larger than `work_area` (the area of the monitor that is not taken
    /// by the panels of the OS, if it's known) and not smaller than the minimal size.
    pub(crate) fn initial_size(&self, work_area: Option<Rect>) -> Size {
        let Some(work_area) = work_area else {
            return Size::new(
                max(self.min.x(), self.preferred.x()),
                max(self.min.y(), self.preferred.y()),
            );
        };
        Size::new(
            max(self.min.x(), min(self.preferred.x(), work_area.size_x())),
            max(self.min.y(), min(self.preferred.y(), work_area.size_y())),
        )
    }

    /// Returns the size that an OS window of the size `current` should be asked
    /// to have, or `None` if it can stay as it is.
    ///
    /// A window grows to the preferred size when the hints change (`is_changed`),
    /// so new content is not cut off, and to the minimal size at any time.
    /// A window never shrinks: the user may have made it larger.
    ///
    /// `requested` is the size that the window has been asked to have before, if any.
    /// The OS may apply it later, so `current` can still be the old size. While the hints
    /// stay, the window is not asked again for a size that is not larger than that:
    /// a request for the minimal size would cancel the one for the preferred size.
    fn adjusted_size(
        &self,
        current: Size,
        requested: Option<Size>,
        is_changed: bool,
    ) -> Option<Size> {
        let (target, reached) = if is_changed {
            (self.preferred, current)
        } else {
            let requested = requested.unwrap_or(current);
            let reached = Size::new(
                max(current.x(), requested.x()),
                max(current.y(), requested.y()),
            );
            (self.min, reached)
        };
        if reached.x() >= target.x() && reached.y() >= target.y() {
            return None;
        }
        Some(Size::new(
            max(reached.x(), target.x()),
            max(reached.y(), target.y()),
        ))
    }
}

/// A request for another size of an OS window. The OS may apply it later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SizeRequest {
    /// The size of the window when the request was made.
    pub from: Size,
    /// The requested size.
    pub to: Size,
}

impl SizeRequest {
    /// Returns the requested size while the OS can still apply it: the window has
    /// the size `current`, which is the size it had when the request was made.
    ///
    /// Once the window has another size, the OS has reacted to the request
    /// or something else has resized the window (e.g. the user), so the request
    /// doesn't tell anything about the size that the window is going to have.
    fn pending(&self, current: Size) -> Option<Size> {
        if current == self.from {
            Some(self.to)
        } else {
            None
        }
    }
}

/// Moves `position` of a new OS window of the size `size` so that the window is inside
/// `work_area`. A window that doesn't fit starts at the top left corner of the area.
fn position_in_work_area(position: Point, size: Size, work_area: Rect) -> Point {
    Point::new(
        max(
            work_area.left(),
            min(position.x(), work_area.right() - size.x()),
        ),
        max(
            work_area.top(),
            min(position.y(), work_area.bottom() - size.y()),
        ),
    )
}

/// Where a new `Window` should be on the desktop (see `Window::with_initial_position`).
/// All coordinates are in physical pixels.
///
/// A new window is always moved inside the work area of its monitor
/// (the area that is not taken by the panels of the OS), if it's known.
/// A `Point` converts into `AtPoint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupPositionRequest {
    /// The top left corner of the window is at this point.
    AtPoint(Point),
    /// The window is directly below this rect, with the same left edge,
    /// or directly above it if it doesn't fit below in the work area.
    /// If it fits neither below nor above, it's on the side that has more space.
    AboveOrBelow(Rect),
    /// The window covers this rect, with the same left edge, so that a widget
    /// of the window is over the rect: e.g. the current item of the popup of a `Dropdown`
    /// is over the dropdown.
    ///
    /// `item` is a reference attached to that widget (see `Widget::with_ref`).
    /// The window is placed when its content is already arranged, so that the top
    /// of the widget is at the top of the rect. If the reference is not attached
    /// to a widget of the window, the top of the window is at the top of the rect.
    /// The window is at least as wide as the rect.
    OverRect { rect: Rect, item: DynWidgetRef },
}

impl From<Point> for PopupPositionRequest {
    fn from(point: Point) -> Self {
        Self::AtPoint(point)
    }
}

impl PopupPositionRequest {
    /// The point that chooses the monitor of the window.
    pub(crate) fn anchor(&self) -> Point {
        match self {
            Self::AtPoint(point) => *point,
            Self::AboveOrBelow(rect) => Point::new(rect.left(), rect.bottom()),
            Self::OverRect { rect, .. } => rect.top_left(),
        }
    }

    /// The smallest width that a new window should have, if the request has one.
    fn min_width(&self) -> Option<PhysicalPixels> {
        match self {
            Self::AtPoint(_) | Self::AboveOrBelow(_) => None,
            Self::OverRect { rect, .. } => Some(rect.size_x()),
        }
    }

    /// The reference to the widget of the window that the request is about, if it has one
    /// (see `OverRect`).
    pub(crate) fn item(&self) -> Option<DynWidgetRef> {
        match self {
            Self::AtPoint(_) | Self::AboveOrBelow(_) => None,
            Self::OverRect { item, .. } => Some(*item),
        }
    }

    /// Returns the position of the top left corner of a window of the size `size`.
    /// `item_rect` is the rect that the widget of `item` has in the window,
    /// if there is such a widget. If `work_area` is known, the window is moved inside it
    /// (see `position_in_work_area`).
    pub(crate) fn resolve(
        &self,
        size: Size,
        work_area: Option<Rect>,
        item_rect: Option<Rect>,
    ) -> Point {
        let position = match self {
            Self::AtPoint(point) => *point,
            Self::AboveOrBelow(rect) => {
                let below = Point::new(rect.left(), rect.bottom());
                let above = Point::new(rect.left(), rect.top() - size.y());
                match work_area {
                    Some(area) => {
                        let space_below = area.bottom() - rect.bottom();
                        let space_above = rect.top() - area.top();
                        if size.y() <= space_below || space_below >= space_above {
                            below
                        } else {
                            above
                        }
                    }
                    None => below,
                }
            }
            Self::OverRect { rect, .. } => {
                let offset = item_rect.map_or(PhysicalPixels::ZERO, |item_rect| item_rect.top());
                Point::new(rect.left(), rect.top() - offset)
            }
        };
        match work_area {
            Some(work_area) => position_in_work_area(position, size, work_area),
            None => position,
        }
    }
}

/// OS window of a `Window` that is in a tree. A clone doesn't have it.
#[derive(Debug, Default)]
struct NativeWindow {
    /// It's shared with the surface that the window is drawn on.
    window: Option<Arc<winit::window::Window>>,
    /// The hints that the OS window has been told about (see `Window::sync_native_size`).
    size_hints: Option<WindowSizeHints>,
    /// The last request for another size of the OS window made since these hints
    /// were set (see `WindowSizeHints::adjusted_size`).
    size_request: Option<SizeRequest>,
    /// Whether creating the window has failed. It's not attempted again.
    creation_failed: bool,
    /// Whether the OS window is shown. A new OS window is hidden.
    is_visible: bool,
    /// The shape of the mouse pointer that the OS window was told to show last.
    /// A new OS window shows the default one.
    cursor_icon: CursorIcon,
}

impl Clone for NativeWindow {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// What a window is for, as the X11 window manager is told
/// (see `Window::with_x11_window_type`). It affects how the window manager
/// decorates and places the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum X11WindowType {
    Desktop,
    Dock,
    Toolbar,
    Menu,
    Utility,
    Splash,
    Dialog,
    DropdownMenu,
    PopupMenu,
    Tooltip,
    Notification,
    Combo,
    Dnd,
    Normal,
}

#[cfg(all(unix, not(target_vendor = "apple")))]
impl From<X11WindowType> for winit::platform::x11::WindowType {
    fn from(value: X11WindowType) -> Self {
        use winit::platform::x11::WindowType;
        match value {
            X11WindowType::Desktop => WindowType::Desktop,
            X11WindowType::Dock => WindowType::Dock,
            X11WindowType::Toolbar => WindowType::Toolbar,
            X11WindowType::Menu => WindowType::Menu,
            X11WindowType::Utility => WindowType::Utility,
            X11WindowType::Splash => WindowType::Splash,
            X11WindowType::Dialog => WindowType::Dialog,
            X11WindowType::DropdownMenu => WindowType::DropdownMenu,
            X11WindowType::PopupMenu => WindowType::PopupMenu,
            X11WindowType::Tooltip => WindowType::Tooltip,
            X11WindowType::Notification => WindowType::Notification,
            X11WindowType::Combo => WindowType::Combo,
            X11WindowType::Dnd => WindowType::Dnd,
            X11WindowType::Normal => WindowType::Normal,
        }
    }
}

/// A shortcut of a `Window` (see `Window::on_shortcut`).
#[derive(Debug, Clone)]
struct Shortcut {
    combinations: KeyCombinations,
    /// Emitted when one of the key combinations is pressed.
    #[debug(skip)]
    triggered: EventEmitter<()>,
}

/// A widget that displays an OS window.
///
/// The children are arranged like the children of a `Block`.
///
/// The OS window exists while the widget is in the tree of an application
/// that is running in an event loop (see `AppBuilder::run`). It's created
/// with the preferred size of the widget and displays the widgets in it
/// (see `Ui::draw_window`). When the size of the OS window changes
/// (e.g. the user resizes it), the widget takes that size and keeps it
/// (see `Ui::set_window_size`). The window is closed when the widget
/// is removed from the tree. The close button of the window only emits
/// the `close_requested` event: to close the window, the widget that builds
/// it must handle the event and stop building it. If the window has no handler
/// of the event, the application quits instead
/// (see `AppBuilder::with_quit_on_window_close`).
///
/// The widget has the `:active` pseudo-class while its OS window is the active window
/// of the OS: the one that receives the keyboard input.
///
/// A window can have shortcuts: key combinations that work while the window
/// is active, whichever of its widgets has the focus (see `on_shortcut`).
///
/// A popup (e.g. a menu) is a window without decorations that is placed
/// at a position on the desktop and stays above other windows
/// (see `with_initial_position`, `with_decorations`, `with_always_on_top`).
#[derive(Debug, Clone)]
pub struct Window {
    title: Property<String>,
    initial_position: Property<Option<PopupPositionRequest>>,
    decorations: Property<bool>,
    is_resizable: Property<bool>,
    is_always_on_top: Property<bool>,
    x11_window_type: Property<Option<X11WindowType>>,
    skip_taskbar: Property<bool>,
    shadow: Property<bool>,
    is_mouse_popup: Property<bool>,
    children: Children,
    shortcuts: Vec<Shortcut>,
    #[debug(skip)]
    close_requested: EventEmitter<()>,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
    /// Number of physical pixels in a logical pixel in this window.
    /// It's a state of a persistent widget: it's set by `added`.
    scale: f32,
    /// Whether the OS window is the active window of the OS.
    is_active: bool,
    /// See `inner_position`.
    inner_position: Option<Point>,
    native: NativeWindow,
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: Property::specified(title.into()),
            initial_position: Property::unspecified(None),
            decorations: Property::unspecified(true),
            is_resizable: Property::unspecified(true),
            is_always_on_top: Property::unspecified(false),
            x11_window_type: Property::unspecified(None),
            skip_taskbar: Property::unspecified(false),
            shadow: Property::unspecified(true),
            is_mouse_popup: Property::unspecified(false),
            children: Children::new(),
            shortcuts: Vec::new(),
            close_requested: EventEmitter::default(),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
            scale: 1.0,
            is_active: false,
            inner_position: None,
            native: NativeWindow::default(),
        }
    }

    /// Sets where the OS window, including its decorations, is on the desktop
    /// when it's created: a `Point` is the position of its top left corner
    /// in physical pixels, and a `PopupPositionRequest` can also place the window
    /// next to a rect or over it.
    ///
    /// The window is not moved when the value changes afterwards.
    /// By default the OS chooses the position. Some systems (e.g. Wayland)
    /// don't allow to position a window.
    pub fn with_initial_position(mut self, position: impl Into<PopupPositionRequest>) -> Self {
        self.initial_position.specify(Some(position.into()));
        self
    }

    /// Where the OS window should be on the desktop when it's created,
    /// as set with `with_initial_position`.
    /// It's not the current position of the window (see `inner_position`).
    pub fn initial_position(&self) -> Option<PopupPositionRequest> {
        *self.initial_position.get()
    }

    /// Sets whether the window receives the mouse events of a drag that started
    /// in another window of the application. It doesn't by default.
    ///
    /// While a mouse button is held down, the OS keeps sending the mouse events
    /// to the window that the button was pressed in. If the pointer is over a window
    /// with this setting, the movements of the pointer and the release of the button
    /// are dispatched to that window instead. So the user can press a widget
    /// that opens a popup (e.g. a `Dropdown`), move the pointer to an item
    /// of the popup and release the button there.
    ///
    /// It only works if the OS tells where the windows are (see `inner_position`).
    pub fn with_mouse_popup(mut self, mouse_popup: bool) -> Self {
        self.is_mouse_popup.specify(mouse_popup);
        self
    }

    pub fn is_mouse_popup(&self) -> bool {
        *self.is_mouse_popup.get()
    }

    /// Returns the inner size that a new OS window is created with:
    /// `WindowSizeHints::initial_size`, made as wide as the position request asks for
    /// (see `PopupPositionRequest::OverRect`) if the work area has the space.
    pub(crate) fn initial_size(&self, hints: WindowSizeHints, work_area: Option<Rect>) -> Size {
        let size = hints.initial_size(work_area);
        let min_width = self
            .initial_position()
            .and_then(|request| request.min_width());
        let Some(mut width) = min_width.filter(|width| *width > size.x()) else {
            return size;
        };
        if let Some(work_area) = work_area {
            width = max(size.x(), min(width, work_area.size_x()));
        }
        Size::new(width, size.y())
    }

    /// Sets whether the OS window has decorations: a title bar and borders.
    /// It has them by default.
    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations.specify(decorations);
        self
    }

    pub fn decorations(&self) -> bool {
        *self.decorations.get()
    }

    /// Sets whether the user can resize the OS window. They can by default.
    /// The OS window is changed when the setting changes.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.is_resizable.specify(resizable);
        self
    }

    pub fn is_resizable(&self) -> bool {
        *self.is_resizable.get()
    }

    /// Sets whether the OS window stays above the other windows. It doesn't by default.
    pub fn with_always_on_top(mut self, always_on_top: bool) -> Self {
        self.is_always_on_top.specify(always_on_top);
        self
    }

    pub fn is_always_on_top(&self) -> bool {
        *self.is_always_on_top.get()
    }

    /// Tells the X11 window manager what the window is for. It only has an effect
    /// on X11 and only when the OS window is created.
    pub fn with_x11_window_type(mut self, window_type: X11WindowType) -> Self {
        self.x11_window_type.specify(Some(window_type));
        self
    }

    pub fn x11_window_type(&self) -> Option<X11WindowType> {
        *self.x11_window_type.get()
    }

    /// Sets whether the window is left out of the taskbar. It's shown there by default.
    /// It only has an effect on Windows.
    pub fn with_skip_taskbar(mut self, skip_taskbar: bool) -> Self {
        self.skip_taskbar.specify(skip_taskbar);
        self
    }

    pub fn skip_taskbar(&self) -> bool {
        *self.skip_taskbar.get()
    }

    /// Sets whether the OS draws a shadow around the window. It does by default.
    /// It only has an effect on macOS.
    pub fn with_shadow(mut self, shadow: bool) -> Self {
        self.shadow.specify(shadow);
        self
    }

    pub fn shadow(&self) -> bool {
        *self.shadow.get()
    }

    /// Position of the top left corner of the content area of the OS window
    /// (the area that the widgets are in) on the desktop, in physical pixels.
    ///
    /// It's `None` if there is no OS window or if the OS doesn't tell
    /// where the window is (e.g. Wayland).
    pub fn inner_position(&self) -> Option<Point> {
        self.inner_position
    }

    /// See `App::window_moved`.
    pub(crate) fn set_inner_position(&mut self, inner_position: Option<Point>) {
        self.inner_position = inner_position;
    }

    /// Registers a handler of the `close_requested` event: the user has asked
    /// to close the window (e.g. with its close button).
    ///
    /// The window is not closed by this: it's closed when it's no longer built.
    /// A window without a handler makes the application quit when the user asks
    /// to close it, unless that's turned off with `AppBuilder::with_quit_on_window_close`.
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

    /// Registers a shortcut of the window: `handler` is called when one of
    /// the key combinations is pressed while the window is active.
    ///
    /// The shortcut works whichever widget of the window has the focus, even if
    /// that widget consumes the key press itself, and when no widget has the focus.
    /// It's also triggered each time the key press is repeated because the keys
    /// are held down. A nested `Window` (e.g. a menu) has its own shortcuts.
    pub fn on_shortcut<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        combinations: KeyCombinations,
        handler: impl Handler<W, ()>,
    ) -> Self {
        let mut triggered = EventEmitter::default();
        triggered.add_handler(ctx, handler);
        self.shortcuts.push(Shortcut {
            combinations,
            triggered,
        });
        self
    }

    /// Calls the handlers of the shortcuts that the key event matches.
    /// Returns whether there is such a shortcut.
    pub(crate) fn trigger_shortcuts(&self, input: &KeyboardInput) -> bool {
        let mut is_triggered = false;
        for shortcut in &self.shortcuts {
            if input.matches(&shortcut.combinations) {
                shortcut.triggered.emit(());
                is_triggered = true;
            }
        }
        is_triggered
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

    /// Returns `true` if the OS window doesn't exist and can be created.
    pub(crate) fn needs_native(&self) -> bool {
        self.native.window.is_none() && !self.native.creation_failed
    }

    /// Returns the attributes that the OS window is created with:
    /// the properties of the widget, the inner size that follows from `hints`
    /// (see `initial_size`) and the minimal inner size.
    /// `work_area` is the area of the monitor of the window that is not taken
    /// by the panels of the OS, if it's known: a window that has a position is moved
    /// inside it. `item_rect` is the rect in the window of the widget
    /// that the position is about, if there is one (see `PopupPositionRequest::resolve`).
    ///
    /// The window is created hidden: the accessibility adapter of a window
    /// must be created before the window is shown for the first time. The event loop
    /// shows the window after that.
    fn native_attributes(
        &self,
        hints: WindowSizeHints,
        work_area: Option<Rect>,
        item_rect: Option<Rect>,
    ) -> WindowAttributes {
        let size = self.initial_size(hints, work_area);
        let level = self.window_level();
        let mut attributes = WindowAttributes::default()
            .with_title(self.title())
            .with_inner_size(PhysicalSize::<u32>::from(size))
            .with_min_inner_size(PhysicalSize::<u32>::from(hints.min))
            .with_decorations(self.decorations())
            .with_resizable(self.is_resizable())
            .with_window_level(level)
            .with_visible(false);
        if let Some(request) = self.initial_position() {
            let position = request.resolve(size, work_area, item_rect);
            attributes = attributes.with_position(PhysicalPosition::<i32>::from(position));
        }
        #[cfg(target_os = "macos")]
        {
            attributes = attributes.with_has_shadow(self.shadow());
        }
        #[cfg(all(unix, not(target_vendor = "apple")))]
        {
            if let Some(window_type) = self.x11_window_type() {
                attributes = attributes.with_x11_window_type(vec![window_type.into()]);
            }
        }
        #[cfg(windows)]
        {
            attributes = attributes.with_skip_taskbar(self.skip_taskbar());
        }
        attributes
    }

    /// The level of the OS window that follows from `is_always_on_top`.
    fn window_level(&self) -> WindowLevel {
        if self.is_always_on_top() {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }
    }

    /// Creates the OS window, if it doesn't exist.
    /// Nothing is created if the application is not running in an event loop.
    ///
    /// The window is created with `native_attributes` (see it for the arguments). Its position on the desktop
    /// is remembered (see `inner_position`).
    ///
    /// Returns `true` if the scale of the widget has been replaced by the scale
    /// factor of the new window: it was not what `added` had expected.
    pub(crate) fn init_native(
        &mut self,
        system: &mut System,
        hints: WindowSizeHints,
        work_area: Option<Rect>,
        item_rect: Option<Rect>,
    ) -> anyhow::Result<bool> {
        if !self.needs_native() {
            return Ok(false);
        }
        let window = match system.create_window(self.native_attributes(hints, work_area, item_rect))
        {
            Ok(Some(window)) => window,
            Ok(None) => return Ok(false),
            Err(error) => {
                self.native.creation_failed = true;
                return Err(error);
            }
        };
        let real_scale = window.scale_factor() as f32;
        self.inner_position = window.inner_position().ok().map(Point::from);
        self.native.window = Some(Arc::new(window));
        self.native.size_hints = Some(hints);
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

    /// Shows or hides the OS window, if it exists and it's not in that state already.
    ///
    /// A new OS window is hidden. The event loop shows it for the first time
    /// with this function after it creates its accessibility adapter.
    pub(crate) fn sync_native_visible(&mut self, is_visible: bool) {
        if let Some(window) = &self.native.window {
            if self.native.is_visible != is_visible {
                window.set_visible(is_visible);
                self.native.is_visible = is_visible;
            }
        }
    }

    /// Tells the OS window, if it exists, to show the mouse pointer with this shape
    /// while the pointer is in the window. Nothing is done if it's the shape
    /// that the window already shows.
    pub(crate) fn sync_native_cursor(&mut self, icon: CursorIcon) {
        if let Some(window) = &self.native.window {
            if self.native.cursor_icon != icon {
                window.set_cursor(icon);
                self.native.cursor_icon = icon;
            }
        }
    }

    /// Tells the OS window, if it exists, about the sizes that follow from the content
    /// of the widget: sets its minimal inner size and asks it to grow if its content
    /// may not fit (see `WindowSizeHints::adjusted_size`).
    ///
    /// Returns the new inner size if the OS window has been resized immediately.
    /// Otherwise, the new size is reported with an event if it's applied later.
    pub(crate) fn sync_native_size(&mut self, hints: WindowSizeHints) -> Option<Size> {
        let window = self.native.window.as_ref()?;
        let is_changed = self.native.size_hints != Some(hints);
        if is_changed {
            trace!("size hints of window changed: {hints:?}");
            window.set_min_inner_size(Some(PhysicalSize::<u32>::from(hints.min)));
            self.native.size_hints = Some(hints);
            self.native.size_request = None;
        }
        let current = Size::from(window.inner_size());
        let requested = self.native.size_request;
        let requested = requested.and_then(|request| request.pending(current));
        if requested.is_none() {
            self.native.size_request = None;
        }
        let size = hints.adjusted_size(current, requested, is_changed)?;
        trace!(
            "requesting resize: inner_size={current:?}, hints={hints:?}, \
             is_changed={is_changed}, new_size={size:?}"
        );
        self.native.size_request = Some(SizeRequest {
            from: current,
            to: size,
        });
        let applied = window.request_inner_size(PhysicalSize::<u32>::from(size))?;
        let applied = Size::from(applied);
        if applied == current {
            None
        } else {
            Some(applied)
        }
    }

    /// Adds a child with the key of `widget`, or with the next auto key
    /// if it has no key (see `Widget::with_key`).
    /// Returns an error if a child with this key already exists.
    pub fn with_child(mut self, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(widget)?;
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
            initial_position,
            decorations,
            is_resizable: resizable,
            is_always_on_top: always_on_top,
            x11_window_type,
            skip_taskbar,
            shadow,
            is_mouse_popup,
            children,
            shortcuts,
            close_requested,
            mouse_events,
            style,
            accessibility,
            common,
            scale: _,
            is_active: _,
            inner_position: _,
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
        // This is only used when the OS window is created.
        flags |= self.initial_position.update(initial_position);
        let resizable_flags = self.is_resizable.update(resizable);
        if resizable_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_resizable(self.is_resizable());
            }
        }
        flags |= resizable_flags;
        let decorations_flags = self.decorations.update(decorations);
        if decorations_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_decorations(self.decorations());
            }
        }
        flags |= decorations_flags;
        let always_on_top_flags = self.is_always_on_top.update(always_on_top);
        if always_on_top_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_window_level(self.window_level());
            }
        }
        flags |= always_on_top_flags;
        let skip_taskbar_flags = self.skip_taskbar.update(skip_taskbar);
        #[cfg(windows)]
        if skip_taskbar_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_skip_taskbar(self.skip_taskbar());
            }
        }
        flags |= skip_taskbar_flags;
        let shadow_flags = self.shadow.update(shadow);
        #[cfg(target_os = "macos")]
        if shadow_flags.contains(UpdateFlags::data_modified) {
            if let Some(window) = &self.native.window {
                window.set_has_shadow(self.shadow());
            }
        }
        flags |= shadow_flags;
        flags |= self.is_mouse_popup.update(is_mouse_popup);
        // This is only used when the OS window is created.
        flags |= self.x11_window_type.update(x11_window_type);
        flags |= self.children.update(children);
        // Like the receivers of an event, they don't affect the widget.
        self.shortcuts.clone_from(shortcuts);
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
        self.inner_position = None;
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
        &self,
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
