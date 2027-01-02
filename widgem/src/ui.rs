//! The widget tree together with the subsystems that work on it.

#[cfg(test)]
use {
    crate::{
        build_output::BuildOutput,
        key::{Key, KeyPath},
        style::{CommonStyle, ComputedStyle, ItemStyle},
        tree::{LifecycleAction, NodeChildren},
    },
    anyhow::Context,
};
use {
    crate::{
        event::{CallTarget, Event, EventContext, EventQueueSender, QueuedCall, ReceiverFn},
        input::{FocusReason, InputMethodEvent, KeyboardInput},
        style::InheritedStyle,
        system::{ScrollRequest, System},
        tree::{Change, Tree, WidgetId},
        types::{PhysicalPixels, Point, Rect, Size},
        ui::{
            accessibility::{AccessibilityTrees, ResolvedAction, UpdateContext},
            dispatch::{
                ImeResets, InputContext, LayoutGeometry, UiView, ViewPosition, call_input_handler,
                deliver,
            },
            focus::Focus,
            labels::Labels,
            layout::{Layout, LayoutContext},
            mouse::Mouse,
            refs::Refs,
            style::Styles,
        },
        widget::WidgetBox,
        widget_ref::DynWidgetRef,
    },
    anyhow::bail,
    std::{ops::Deref, sync::Arc},
    tiny_skia::Pixmap,
    tracing::{debug, warn},
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

mod accessibility;
mod dispatch;
mod draw;
mod focus;
mod keyboard;
mod labels;
mod layout;
mod mouse;
mod refs;
mod style;

#[cfg(test)]
pub(crate) use layout::SizeHintKind;
pub(crate) use layout::{Geometry, SizeHints};

/// The user interface: the persistent widget tree and the state of everything
/// that works on it (styles, layout, mouse, keyboard focus, references to widgets,
/// links between labels and the widgets that they describe, accessibility).
///
/// The tree can be read through `Deref`. Everything that changes the tree
/// or the state around it is done with the methods of this type.
#[derive(Debug)]
pub(crate) struct Ui {
    tree: Tree,
    styles: Styles,
    layout: Layout,
    mouse: Mouse,
    focus: Focus,
    refs: Refs,
    labels: Labels,
    ime_resets: ImeResets,
    accessibility: AccessibilityTrees,
}

impl Ui {
    /// Creates a user interface whose tree contains only the root widget (see `Tree::new`).
    pub(crate) fn new(
        system: &mut System,
        root: WidgetBox,
        event_sender: EventQueueSender,
    ) -> Self {
        let mut ui = Self {
            tree: Tree::new(system, root, event_sender),
            styles: Styles::default(),
            layout: Layout::default(),
            mouse: Mouse::default(),
            focus: Focus::default(),
            refs: Refs::default(),
            labels: Labels::default(),
            ime_resets: ImeResets::default(),
            accessibility: AccessibilityTrees::default(),
        };
        ui.apply_changes(system);
        ui
    }

    /// Brings everything that keeps data about the widgets up to date
    /// with what has happened in the tree (see `Tree::take_changes`).
    ///
    /// It's done before anything that uses that data and after the tree is changed.
    fn apply_changes(&mut self, system: &mut System) {
        let changes = self.tree.take_changes();
        self.styles.apply_changes(&self.tree, &changes);
        self.layout.apply_changes(&changes);
        self.mouse.apply_changes(&changes);
        self.focus.apply_changes(&self.tree, &self.styles, &changes);
        self.refs.apply_changes(&self.tree, &changes);
        self.labels.apply_changes(&self.tree, &self.refs, &changes);
        self.ime_resets.apply_changes(&changes);
        self.accessibility.apply_changes(&self.tree, &changes);
        for change in &changes {
            match change {
                Change::Added { .. } | Change::Modified { .. } | Change::Moved { .. } => {}
                Change::Removed { id, .. } => {
                    // Including the timers created by the `removed` handler.
                    system.timers_mut().remove_widget(*id);
                    system.remove_shortcuts_of_widget(*id);
                }
            }
        }
    }

    /// See `Tree::on_build`.
    #[cfg(test)]
    pub(crate) fn on_build(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_build(hook);
    }

    /// See `Tree::on_event`.
    #[cfg(test)]
    pub(crate) fn on_event(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_event(hook);
    }

    /// Sets a function that is called with the id of a widget each time
    /// its style is calculated. It replaces the previous one.
    /// Intended for tests and debugging.
    #[cfg(test)]
    pub(crate) fn on_style(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.styles.on_style(hook);
    }

    /// See `Tree::on_lifecycle`.
    #[cfg(test)]
    pub(crate) fn on_lifecycle(
        &mut self,
        hook: impl FnMut(WidgetId, LifecycleAction) + Send + 'static,
    ) {
        self.tree.on_lifecycle(hook);
    }

    /// Sets a function that is called with the id of a widget and the kind of the hint
    /// each time a size hint of the widget is calculated.
    /// It replaces the previous one. Intended for tests and debugging.
    #[cfg(test)]
    pub(crate) fn on_size_hint(
        &mut self,
        hook: impl FnMut(WidgetId, SizeHintKind) + Send + 'static,
    ) {
        self.layout.on_size_hint(hook);
    }

    /// Sets a function that is called with the id of a widget each time
    /// the content of the widget is arranged: the widgets it contains, if there are any.
    /// It replaces the previous one.
    /// Intended for tests and debugging.
    #[cfg(test)]
    pub(crate) fn on_layout(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.layout.on_layout(hook);
    }

    /// Calls a pending event handler on its target widget.
    /// The style and the geometry of the widget are available from the event
    /// (see `Event::style` and `Event::geometry`).
    ///
    /// A call that was sent to a reference (see `SystemContext::call_widget`)
    /// is made on the widget that the reference is attached to. If there are
    /// multiple such widgets, a warning is logged and the first of them is called.
    ///
    /// Returns the target. If the target has been removed since the event was emitted,
    /// or if the reference is not attached to a widget,
    /// the call is discarded and `None` is returned.
    pub(crate) fn handle_event(
        &mut self,
        system: &mut System,
        call: QueuedCall,
    ) -> Option<WidgetId> {
        self.apply_changes(system);
        let id = match call.target() {
            CallTarget::Widget(id) => id,
            CallTarget::Ref(widget_ref) => {
                let mut widgets = self.refs.widgets_of(widget_ref);
                let Some(id) = widgets.next() else {
                    debug!("call for a widget reference without a widget discarded");
                    return None;
                };
                if widgets.next().is_some() {
                    warn!(
                        %id,
                        "widget reference is attached to multiple widgets, \
                         the first of them is called"
                    );
                }
                id
            }
        };
        let (styles, layout) = (&self.styles, &self.layout);
        let position = ViewPosition::new(&self.tree, layout, id);
        let result = self.tree.call_event_handler(id, |widget, children| {
            let view = UiView {
                id,
                children,
                styles,
                layout,
                position,
            };
            let context = EventContext {
                system,
                view: Some(&view),
            };
            call.invoke_in(widget, context, id);
        });
        if result.is_none() {
            debug!(%id, "event for a removed widget discarded");
        }
        result
    }

    /// Calls the callback of a timer that has ticked on the widget the timer belongs to
    /// (see `SystemContext::add_timer`).
    ///
    /// Returns the widget: it must be brought up to date with `expand_many`.
    /// Returns `None` if there is no such widget.
    pub(crate) fn handle_timer(
        &mut self,
        system: &mut System,
        id: WidgetId,
        callback: &ReceiverFn<()>,
    ) -> Option<WidgetId> {
        self.apply_changes(system);
        let (styles, layout) = (&self.styles, &self.layout);
        let position = ViewPosition::new(&self.tree, layout, id);
        let result = self.tree.call_event_handler(id, |widget, children| {
            let view = UiView {
                id,
                children,
                styles,
                layout,
                position,
            };
            let context = EventContext {
                system,
                view: Some(&view),
            };
            callback(widget, Event::with_context((), context, id));
        });
        if result.is_none() {
            // The timers are removed together with the widget, so this is not expected.
            warn!(%id, "timer of a removed widget discarded");
            system.timers_mut().remove_widget(id);
        }
        result
    }

    /// See `Tree::widget_mut`.
    pub(crate) fn widget_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut WidgetBox> {
        self.tree.widget_mut(id)
    }

    /// See `Tree::reconcile_built`.
    #[cfg(test)]
    pub(crate) fn reconcile_built(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        output: &BuildOutput,
    ) -> anyhow::Result<&NodeChildren> {
        self.tree.reconcile_built(system, parent, output)?;
        self.apply_changes(system);
        self.tree.children(parent)
    }

    /// See `Tree::add_child`.
    #[cfg(test)]
    pub(crate) fn add_child(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        key: impl Into<Key>,
        widget: WidgetBox,
    ) -> anyhow::Result<WidgetId> {
        let result = self.tree.add_child(system, parent, key, widget);
        self.apply_changes(system);
        result
    }

    /// See `Tree::remove_subtree`.
    #[cfg(test)]
    pub(crate) fn remove_subtree(
        &mut self,
        system: &mut System,
        id: WidgetId,
    ) -> anyhow::Result<()> {
        let result = self.tree.remove_subtree(system, id);
        self.apply_changes(system);
        result
    }

    /// See `Tree::clear`.
    pub(crate) fn clear(&mut self, system: &mut System) {
        self.tree.clear(system);
        self.apply_changes(system);
    }

    /// Brings the part of the tree below `start` up to date with the current state of `start`
    /// (see `Tree::expand_many_with_geometry`). `build` of a widget can read the geometry
    /// of the widget (see `BuildContext::geometry`).
    ///
    /// An error is returned only if `start` does not exist.
    pub(crate) fn expand(&mut self, system: &mut System, start: WidgetId) -> anyhow::Result<()> {
        self.tree.node(start)?;
        self.expand_many(system, [start])
    }

    /// Brings the parts of the tree below the specified widgets up to date
    /// (see `Tree::expand_many_with_geometry`). `build` of a widget can read the geometry
    /// of the widget (see `BuildContext::geometry`).
    pub(crate) fn expand_many(
        &mut self,
        system: &mut System,
        starts: impl IntoIterator<Item = WidgetId>,
    ) -> anyhow::Result<()> {
        let geometry = LayoutGeometry {
            styles: &self.styles,
            layout: &self.layout,
        };
        let result = self
            .tree
            .expand_many_with_geometry(system, starts, &geometry);
        self.apply_changes(system);
        result
    }

    /// Returns the widgets that have to be built again because of the layout:
    /// `build` of such a widget has read its geometry (see `BuildContext::geometry`),
    /// and what it has read is different now. They must be brought up to date
    /// with `expand_many`, and then the styles and the layout must be calculated again.
    ///
    /// The layout should be up to date (see `update_layout`).
    pub(crate) fn widgets_with_stale_geometry(&self) -> Vec<WidgetId> {
        let geometry = LayoutGeometry {
            styles: &self.styles,
            layout: &self.layout,
        };
        self.tree.stale_geometry_users(&geometry)
    }

    /// Brings the styles of all widgets up to date.
    ///
    /// This should be called after the tree is expanded, so that all widgets
    /// that are going to be displayed exist.
    ///
    /// Only the styles that can be affected by what has happened since the previous call
    /// are calculated: styles of new widgets, of widgets whose classes, inline style,
    /// pseudo-classes or enabled state have changed, and of their descendants
    /// if the change can affect them. After a stylesheet is added,
    /// all styles are calculated again.
    ///
    /// The widgets are not notified: a widget gets its style in everything that happens
    /// after the styles are calculated (see `Event::style`).
    pub(crate) fn update_styles(&mut self, system: &mut System) {
        self.apply_changes(system);
        // A widget could have been enabled, disabled, shown or hidden,
        // or it could have changed itself.
        let style_updates = self.styles.update(&self.tree, system);
        self.layout.styles_updated(&self.tree, &style_updates);
        self.accessibility
            .styles_updated(&self.tree, &style_updates);
        for checked in &style_updates {
            self.focus
                .refresh_focusable(&self.tree, &self.styles, checked.id);
        }
    }

    /// Returns the style properties of the widget that propagate to its descendants.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    pub(crate) fn inherited_style(&self, id: WidgetId) -> anyhow::Result<&Arc<InheritedStyle>> {
        self.tree.node(id)?;
        self.styles.inherited(id)
    }

    /// Returns the style of the widget as an item of the layout.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    #[cfg(test)]
    pub(crate) fn item_style(&self, id: WidgetId) -> anyhow::Result<&ItemStyle> {
        self.tree.node(id)?;
        self.styles.item(id)
    }

    /// Returns the style of the widget as a container of other widgets.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    #[cfg(test)]
    pub(crate) fn common_style(&self, id: WidgetId) -> anyhow::Result<&CommonStyle> {
        self.tree.node(id)?;
        self.styles.common(id)
    }

    /// Returns the style of the widget that is specific to its type,
    /// e.g. `TextStyle` for a `Text`.
    ///
    /// Returns an error if the style of the widget has not been calculated yet
    /// or if the widget doesn't have a style of type `S`.
    #[cfg(test)]
    pub(crate) fn style<S: ComputedStyle>(&self, id: WidgetId) -> anyhow::Result<&S> {
        self.tree.node(id)?;
        self.styles.computed(id)
    }

    /// Returns the style of the widget at the specified path. See `style`.
    #[cfg(test)]
    pub(crate) fn style_at<S: ComputedStyle>(&self, path: &KeyPath) -> anyhow::Result<&S> {
        let id = self
            .tree
            .find(path)
            .with_context(|| format!("no widget at {path}"))?;
        self.style(id)
    }

    /// Returns `false` if the widget or any of its ancestors is explicitly disabled.
    /// A disabled widget has the `:disabled` pseudo-class.
    ///
    /// Returns an error if the style of the widget has not been calculated yet.
    #[cfg(test)]
    pub(crate) fn is_enabled(&self, id: WidgetId) -> anyhow::Result<bool> {
        self.tree.node(id)?;
        self.styles.is_enabled(id)
    }

    /// Returns whether the mouse pointer has entered the widget and not left it:
    /// whether the widget has the `:hover` pseudo-class.
    #[cfg(test)]
    pub(crate) fn is_hovered(&self, id: WidgetId) -> anyhow::Result<bool> {
        self.tree.node(id)?;
        Ok(self.styles.is_hovered(id))
    }

    /// Returns whether the widget has the `:focus` pseudo-class: it has the keyboard focus
    /// of its window, or it's a key event delegate of the widget that has it.
    #[cfg(test)]
    pub(crate) fn is_focused(&self, id: WidgetId) -> anyhow::Result<bool> {
        self.tree.node(id)?;
        Ok(self.styles.is_focused(id))
    }

    /// Brings the sizes and the positions of all widgets up to date.
    ///
    /// Only what could have changed since the previous call is calculated:
    ///
    /// - The size hints of the widgets that were changed are calculated again.
    ///   The hints of a widget that contains them are calculated again only
    ///   if their hints have become different.
    /// - A widget arranges the widgets it contains again if their hints have become
    ///   different, if they were added, removed, shown or hidden, if their styles
    ///   that the layout uses were changed, or if its own size or the part of it
    ///   that is shown was changed.
    ///
    /// The layout depends on the styles, so the styles should be up to date
    /// (see `update_styles`). A widget whose style is not calculated yet
    /// is not included in the layout.
    pub(crate) fn update_layout(&mut self, system: &mut System) {
        self.apply_changes(system);
        let mut cx = LayoutContext {
            tree: &self.tree,
            styles: &self.styles,
            system,
        };
        self.layout.update(&mut cx);
        if self.layout.take_geometry_changed() {
            self.accessibility.geometry_changed();
        }
    }

    /// Makes the next `update_layout` calculate everything again.
    ///
    /// This is needed after a change that the tree doesn't know about, e.g. when a font
    /// is added to the application.
    #[cfg(test)]
    fn invalidate_layout(&mut self) {
        self.layout.invalidate();
    }

    /// Sets the size of a `Window`. The layout doesn't change it: if the size
    /// is too small, the content doesn't fit. `None` makes the window have its
    /// preferred size, like a window whose size has never been set.
    ///
    /// The widgets are arranged in the new size by the next `update_layout`.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub(crate) fn set_window_size(
        &mut self,
        id: WidgetId,
        size: Option<Size>,
    ) -> anyhow::Result<()> {
        self.layout.set_window_size(&self.tree, id, size)
    }

    /// Returns the size and the position of the widget calculated by `update_layout`.
    ///
    /// Returns `None` if the widget is not in the layout: it's not in a window
    /// or it's hidden.
    pub(crate) fn geometry(&self, id: WidgetId) -> anyhow::Result<Option<&Geometry>> {
        self.tree.node(id)?;
        Ok(self.layout.geometry(id))
    }

    /// Returns the position and the size, in the coordinates of `window`, of the widget
    /// of that window that the reference is attached to (see `Widget::with_ref`).
    /// If it's attached to multiple widgets, the first one is used.
    ///
    /// Returns `None` if there is no such widget in the layout (see `geometry`).
    pub(crate) fn ref_rect_in_window(
        &self,
        window: WidgetId,
        widget_ref: DynWidgetRef,
    ) -> Option<Rect> {
        let mut widgets = self.refs.widgets_of(widget_ref.id());
        widgets.find_map(|id| {
            let node = self.tree.get(id)?;
            if node.window() != Some(window) {
                return None;
            }
            self.layout.rect_in_window(&self.tree, id)
        })
    }

    /// Returns the position and the size of the widget in the coordinates of its window.
    ///
    /// Returns `None` if the widget is not in the layout (see `geometry`).
    #[cfg(test)]
    pub(crate) fn rect_in_window(&self, id: WidgetId) -> anyhow::Result<Option<Rect>> {
        self.tree.node(id)?;
        Ok(self.layout.rect_in_window(&self.tree, id))
    }

    /// Returns a text representation of the layout for debugging and tests.
    ///
    /// Contains one line for each widget that has a geometry, in the order of `dump`:
    /// the key path, the position in the parent and the size. If a part of the widget
    /// is cut off, the line also contains the part that is shown.
    #[cfg(test)]
    pub(crate) fn layout_dump(&self) -> String {
        self.layout.dump(&self.tree)
    }

    /// Returns the size hints of the widget.
    ///
    /// If `width` is specified, the vertical hints are for a widget of that width.
    /// Otherwise, they are for a widget of the preferred width.
    ///
    /// The hints depend on the styles, so the styles should be up to date
    /// (see `update_styles`).
    ///
    /// Returns an error if there is no such widget or if it doesn't take part
    /// in the layout: its style is not calculated yet or it's hidden.
    pub(crate) fn size_hint(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<SizeHints> {
        self.apply_changes(system);
        let mut cx = LayoutContext {
            tree: &self.tree,
            styles: &self.styles,
            system,
        };
        self.layout.size_hint(&mut cx, id, width)
    }

    /// Draws a `Window` and the widgets in it into `pixmap`, which has
    /// the top left corner of the window in its top left corner.
    ///
    /// The whole pixmap is filled first: with the background of the window
    /// if it's a color, over white. Then each widget draws its background
    /// and its border and its own content
    /// (see `WidgetWithDraw`), and the widgets it builds are drawn over it
    /// in their order (see `Widget::with_sorting_key`). Everything that a widget draws is cut off
    /// by the boundary of its parent, and so by the boundaries of all its ancestors.
    /// A parent can show a smaller part of a widget (see `ArrangeContext::set_clip`):
    /// then the widget and the widgets it builds are cut off by that part as well.
    ///
    /// The widgets are drawn where the layout has put them, so the styles
    /// and the layout should be up to date (see `update_styles` and `update_layout`).
    /// A widget that is not in the layout is not drawn, as well as the widgets
    /// in a `Window` inside this window.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub(crate) fn draw_window(
        &mut self,
        system: &mut System,
        window: WidgetId,
        pixmap: &mut Pixmap,
    ) -> anyhow::Result<()> {
        self.apply_changes(system);
        let ime_cursor_area = draw::draw_window(
            &self.tree,
            &self.styles,
            &self.layout,
            system,
            window,
            pixmap,
        )?;
        self.focus.set_ime_cursor_area(window, ime_cursor_area);
        Ok(())
    }

    /// Handles a movement of the mouse pointer to `pos` in the `Window` with id `window`:
    /// dispatches `mouse_leave` to the widgets that the pointer has left,
    /// then `mouse_move` (and `mouse_enter`) to the widgets under the pointer
    /// or to the mouse grabber.
    ///
    /// Like the other functions that dispatch mouse events, returns the widgets
    /// that the event was dispatched to. They could have changed, so they must be expanded
    /// (see `expand_many`). The layout should be up to date.
    ///
    /// While a mouse button that was pressed in the window is held down, the OS reports
    /// the movements to this window wherever the pointer is. If the pointer has been
    /// dragged over another window that accepts it (see `Window::with_mouse_popup`),
    /// the movement is dispatched to that window instead, at the position that the pointer
    /// has in it. When the pointer leaves that window, it's handled as in `cursor_left`.
    /// This window still remembers where the pointer is, so its widgets that the pointer
    /// has left receive `mouse_leave` (the mouse grabber receives it when the grab ends).
    /// The drag has to move the pointer by more than a few pixels first,
    /// so a click doesn't count. It requires the positions of both windows on the desktop
    /// to be known (see `Window::inner_position`).
    ///
    /// Returns an error if `window` is not a `Window` of the tree.
    pub(crate) fn cursor_moved(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        pos: Point,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse.cursor_moved(&mut cx, window, device_id, pos)?;
        Ok(touched)
    }

    /// Handles the mouse pointer leaving a `Window`: dispatches `mouse_leave`
    /// to the widgets that the pointer has entered, except the mouse grabber.
    /// See `cursor_moved`.
    pub(crate) fn cursor_left(
        &mut self,
        system: &mut System,
        window: WidgetId,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse.cursor_left(&mut cx, window)?;
        Ok(touched)
    }

    /// Handles a press or a release of a mouse button in a `Window`: dispatches
    /// `mouse_input` to the widgets under the pointer or to the mouse grabber.
    /// The widget that consumes a press becomes the mouse grabber. The grab ends
    /// when all buttons are released: `mouse_grab_lost` is dispatched to the mouse grabber,
    /// then `mouse_leave` to the widgets that the pointer has left in the meantime.
    /// See `cursor_moved`.
    ///
    /// A press also moves the keyboard focus of the window, unless there is a mouse
    /// grabber: the widget that consumes the press receives the focus,
    /// or else the topmost widget under the pointer does (the widget
    /// that the press is offered to first). If that widget cannot
    /// receive the focus, its closest ancestor that can receives it. A label
    /// passes the focus on: if the widget or an ancestor that is reached before
    /// a widget that can receive the focus is a label
    /// (see `WidgetWithAccessibility::with_labelled_by`),
    /// the widget of the same window that the label describes receives the focus,
    /// if it can. The focus doesn't change if there is no such widget.
    ///
    /// A release of a button that was pressed in this window is dispatched
    /// to another window if the pointer has been dragged over it and it accepts that
    /// (see `cursor_moved`): the widgets of that window receive the release
    /// without a press, and the mouse grab of this window ends as if the grabber
    /// couldn't receive the release (see `window_focus_changed`), if no other button
    /// is held down.
    ///
    /// Nothing is dispatched if the position of the pointer is not known.
    pub(crate) fn mouse_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse.mouse_input(
            &mut cx,
            &mut self.focus,
            self.labels.links(&self.refs),
            window,
            device_id,
            state,
            button,
        )?;
        Ok(touched)
    }

    /// Handles scrolling with the mouse wheel or a touchpad in a `Window`: dispatches
    /// `mouse_scroll` to the widgets under the pointer or to the mouse grabber.
    /// See `cursor_moved`.
    ///
    /// Nothing is dispatched if the position of the pointer is not known.
    pub(crate) fn mouse_wheel(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse
            .mouse_wheel(&mut cx, window, device_id, delta, touch_phase)?;
        Ok(touched)
    }

    /// Handles a `Window` getting or losing the input focus. When the focus is lost,
    /// the mouse grab ends: `mouse_grab_lost` is dispatched to the mouse grabber,
    /// then `mouse_leave` to the widgets that the pointer has left in the meantime.
    /// See `cursor_moved`.
    ///
    /// The widget of the window that has the keyboard focus keeps it and is notified
    /// (see `FocusEvent::WindowFocusChanged`).
    pub(crate) fn window_focus_changed(
        &mut self,
        system: &mut System,
        window: WidgetId,
        is_focused: bool,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse
            .window_focus_changed(&mut cx, &mut self.focus, window, is_focused)?;
        Ok(touched)
    }

    /// Ends the mouse grab when the widget that initiated it can no longer
    /// receive mouse events because
    /// they are disabled or hidden: dispatches `mouse_grab_lost` to them, then `mouse_leave`
    /// to the widgets that the pointer has left in the meantime. The styles should be
    /// up to date.
    ///
    /// Returns the widgets that have been notified: they must be brought up to date
    /// with `expand_many`.
    pub(crate) fn update_mouse_grab(&mut self, system: &mut System) -> Vec<WidgetId> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.mouse.update_grab(&mut cx);
        touched
    }

    /// Returns the shape that the mouse pointer should have in a `Window`:
    /// the shape requested by a widget under the pointer or by the mouse grabber
    /// when the pointer moved last (see `WidgetWithMouseEvents::cursor_icon`),
    /// or the default one if there is no such widget.
    pub(crate) fn cursor_icon(&self, window: WidgetId) -> winit::window::CursorIcon {
        self.mouse.cursor_icon(&self.tree, window)
    }

    /// Returns the widget that receives all mouse events of a `Window`
    /// until all mouse buttons are released, if there is one.
    #[cfg(test)]
    pub(crate) fn mouse_grabber(&self, window: WidgetId) -> Option<WidgetId> {
        self.mouse.grabber(window)
    }

    /// Delivers a press or a release of a mouse button to the widget only: calls
    /// the before handlers registered for its `mouse_input`, then its `mouse_input`,
    /// then the after handlers (see `DeliveredEvent`).
    ///
    /// Unlike `mouse_input`, it doesn't offer the event to other widgets and has
    /// no other effects (the mouse grab, the focus), and the widget doesn't have
    /// to be in a `Window`.
    ///
    /// Returns the widgets whose handlers were called: they must be brought up to date
    /// with `expand_many`. Returns an error if there is no such widget or it does not
    /// have mouse events.
    #[cfg(test)]
    pub(crate) fn deliver_mouse_input(
        &mut self,
        system: &mut System,
        id: WidgetId,
        event: crate::input::MouseInputEvent,
    ) -> anyhow::Result<Vec<WidgetId>> {
        if self.widget(id)?.as_widget_with_mouse_events().is_none() {
            bail!("widget {id} does not have mouse events");
        }
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        mouse::deliver_mouse_event(
            &mut cx,
            id,
            "mouse_input",
            event,
            |events| &events.mouse_input,
            |widget, event| widget.mouse_input(event),
        );
        Ok(touched)
    }

    /// Dispatches a key press or release to the widget: calls the before handlers
    /// registered for its `keyboard_input`, then its `keyboard_input` callback,
    /// then the after handlers (see `DeliveredEvent`). If the event is not consumed,
    /// the same is done for the key event delegate of the widget, then for the delegate
    /// of the delegate, and so on.
    ///
    /// Returns whether the event was consumed, and the widgets that have received it:
    /// they must be brought up to date with `expand_many`.
    /// An error of a callback is logged, and the event is considered not consumed by it.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    #[cfg(test)]
    pub(crate) fn keyboard_input(
        &mut self,
        system: &mut System,
        id: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        let is_consumed = keyboard::keyboard_input(&mut cx, id, input)?;
        Ok((is_consumed, touched))
    }

    /// Dispatches an input method event to the widget: calls the before handlers
    /// registered for its `input_method_event`, then its `input_method_event` callback,
    /// then the after handlers. If the event is not consumed, the same is done
    /// for its key event delegates (see `keyboard_input`).
    ///
    /// Returns whether the event was consumed, and the widgets that have received it:
    /// they must be brought up to date with `expand_many`.
    /// An error of a callback is logged, and the event is considered not consumed by it.
    ///
    /// Returns an error if there is no such widget or it does not have keyboard events.
    #[cfg(test)]
    pub(crate) fn input_method_event(
        &mut self,
        system: &mut System,
        id: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        let is_consumed = keyboard::input_method_event(&mut cx, id, event)?;
        Ok((is_consumed, touched))
    }

    /// Brings the focus of all windows up to date with the tree and the styles,
    /// which should be up to date:
    ///
    /// - The widgets that have asked for the focus (see `SystemContext::request_focus`)
    ///   receive it if they can.
    /// - If the focused widget of a window can no longer receive the focus
    ///   (it's removed, disabled, hidden or made not focusable), it loses the focus.
    /// - If a window has no focused widget, its first focusable widget
    ///   receives the focus.
    /// - If the key event delegates of a focused widget have changed,
    ///   they are notified.
    ///
    /// Returns the widgets that have been notified of a focus change:
    /// they must be brought up to date with `expand_many`.
    pub(crate) fn update_focus(&mut self, system: &mut System) -> Vec<WidgetId> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.focus.update(&mut cx);
        touched
    }

    /// Delivers a request to show a widget or a part of it to the closest widget
    /// that contains `below` and handles such requests (see `WidgetWithScrollRequests`):
    /// it gets the requested rect in its own coordinates. `below` is the widget
    /// of the request or a widget that contains it and has already got the request.
    /// Only the widgets of the window of the widget are considered.
    ///
    /// The layout should be up to date. Returns the widget that has got the request
    /// and the widgets whose handlers have been called: they must be brought up to date
    /// with `expand_many`, and the layout must be calculated before the request
    /// is delivered again. Returns `None` if there is no widget to deliver the request to
    /// or if the widget of the request is not in the layout.
    pub(crate) fn deliver_scroll_request(
        &mut self,
        system: &mut System,
        request: ScrollRequest,
        below: WidgetId,
    ) -> Option<(WidgetId, Vec<WidgetId>)> {
        self.apply_changes(system);
        let window = self.tree.get(request.widget)?.window()?;
        let widget_rect = self.layout.rect_in_window(&self.tree, request.widget)?;
        let whole = Rect::from_pos_size(Point::default(), widget_rect.size());
        let rect_in_window = request
            .rect
            .unwrap_or(whole)
            .translate(widget_rect.top_left());

        let mut touched = Vec::new();
        let mut next = self.tree.get(below)?.parent();
        while let Some(id) = next {
            let node = self.tree.get(id)?;
            // A window in a window is shown separately.
            if node.window() != Some(window) {
                break;
            }
            next = node.parent();
            let Some(container_rect) = self.layout.rect_in_window(&self.tree, id) else {
                continue;
            };
            let rect = rect_in_window.translate(-container_rect.top_left());
            let mut cx = InputContext {
                tree: &mut self.tree,
                styles: &mut self.styles,
                layout: &self.layout,
                system,
                ime_resets: &mut self.ime_resets,
                touched: &mut touched,
            };
            call_input_handler(&mut cx, id, "scroll_to_rect", |widget, context| {
                let widget = widget.as_widget_with_scroll_requests_mut()?;
                Some(widget.scroll_to_rect(Event::with_context(rect, context, id)))
            });
            if !touched.is_empty() {
                return Some((id, touched));
            }
        }
        None
    }

    /// Gives the focus of its window to the widget.
    ///
    /// Returns the widgets that have been notified of the focus change:
    /// they must be brought up to date with `expand_many`.
    ///
    /// Returns an error if there is no such widget or it cannot receive the focus
    /// (see `focusable_widgets`).
    #[cfg(test)]
    pub(crate) fn set_focus(
        &mut self,
        system: &mut System,
        id: WidgetId,
        reason: FocusReason,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.focus.set_focus(&mut cx, id, reason)?;
        Ok(touched)
    }

    /// Returns the widget of a `Window` that has the keyboard focus, if there is one.
    #[cfg(test)]
    pub(crate) fn focused_widget(&self, window: WidgetId) -> Option<WidgetId> {
        self.focus.focused_widget(window)
    }

    /// Returns the widgets of a `Window` that can receive the focus, in the order
    /// in which the Tab key goes through them: the order of the widgets in the tree
    /// (a widget goes before the widgets it contains, which go in their order).
    ///
    /// These are the widgets that are focusable (see `WidgetWithKeyEvents::is_focusable`)
    /// and are not disabled or hidden, as of the last calculation of the styles.
    /// The widgets of a nested `Window` belong to that window.
    #[cfg(test)]
    pub(crate) fn focusable_widgets(
        &self,
        window: WidgetId,
    ) -> impl Iterator<Item = WidgetId> + '_ {
        self.focus.focusable_widgets(window)
    }

    /// Returns the modifier keys that are held down in a `Window`
    /// (see `set_modifiers`).
    pub(crate) fn modifiers(&self, window: WidgetId) -> ModifiersState {
        self.focus.modifiers(window)
    }

    /// Returns whether a `Window` is the active window of the OS,
    /// as reported to `window_focus_changed`.
    #[cfg(test)]
    fn is_window_focused(&self, window: WidgetId) -> bool {
        self.focus.is_window_focused(window)
    }

    /// Returns whether the input method should be enabled in a `Window`: the focused widget
    /// of the window or one of its key event delegates accepts its events
    /// (see `WidgetWithKeyEvents::accepts_input_method`).
    #[cfg(test)]
    pub(crate) fn is_ime_allowed(&self, window: WidgetId) -> bool {
        self.focus.is_ime_allowed(&self.tree, window)
    }

    /// Returns where the input method of a `Window` should show its window,
    /// in the coordinates of the window: the area that a widget reported with
    /// `DrawContext::set_ime_cursor_area` when the window was drawn last.
    #[cfg(test)]
    pub(crate) fn ime_cursor_area(&self, window: WidgetId) -> Option<Rect> {
        self.focus.ime_cursor_area(window)
    }

    /// Stores the modifier keys that are held down in a `Window`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub(crate) fn set_modifiers(
        &mut self,
        window: WidgetId,
        modifiers: ModifiersState,
    ) -> anyhow::Result<()> {
        self.focus.set_modifiers(&self.tree, window, modifiers)
    }

    /// Returns whether a widget of a `Window` has called `System::cancel_ime_preedit`
    /// since the previous call. The input method of the OS window must be reset then.
    #[cfg(test)]
    pub(crate) fn take_ime_reset_request(&mut self, window: WidgetId) -> bool {
        self.ime_resets.take(window)
    }

    /// Brings the input methods of the OS windows up to date with the focus
    /// (see `is_ime_allowed`, `take_ime_reset_request` and `ime_cursor_area`).
    /// It must be called after the focus could have changed and after
    /// a window is drawn.
    pub(crate) fn sync_native_ime(&mut self) {
        self.focus.sync_native_ime(&self.tree, &mut self.ime_resets);
    }

    /// Handles a key press or release in a `Window`.
    ///
    /// The event is dispatched to the focused widget of the window (see
    /// `keyboard_input`). Then the shortcuts of the window that the event matches
    /// are triggered (see `Window::on_shortcut`), then the shortcuts of the application
    /// (see `SystemContext::on_shortcut`), whether the event was consumed or not.
    /// If nobody has consumed it and it's a press of the Tab key,
    /// the focus moves to the next focusable widget of the window, or to the previous one
    /// if Shift is held down. The first widget follows the last one.
    ///
    /// Returns the widgets that have received an event: they must be brought
    /// up to date with `expand_many`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub(crate) fn window_keyboard_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.focus.window_keyboard_input(&mut cx, window, input)?;
        Ok(touched)
    }

    /// Handles an input method event in a `Window`: dispatches it to the focused widget
    /// of the window (see `input_method_event`).
    ///
    /// Returns the widgets that have received the event: they must be brought
    /// up to date with `expand_many`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub(crate) fn window_input_method_event(
        &mut self,
        system: &mut System,
        window: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.apply_changes(system);
        let mut touched = Vec::new();
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        self.focus
            .window_input_method_event(&mut cx, window, event)?;
        Ok(touched)
    }

    /// Sets whether the accessibility tree of a `Window` is requested: whether
    /// an assistive technology works with the window.
    ///
    /// While it's not requested, the widgets of the window are not asked
    /// for their accessibility nodes (see `WidgetWithAccessibility`), and nothing
    /// is stored about them. When it's requested (even if it already is),
    /// the next `accessibility_update` returns the whole tree.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub(crate) fn set_accessibility_active(
        &mut self,
        window: WidgetId,
        is_active: bool,
    ) -> anyhow::Result<()> {
        if !self.tree.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        self.accessibility.set_active(window, is_active);
        Ok(())
    }

    /// Returns whether the accessibility tree of a `Window` is requested
    /// (see `set_accessibility_active`).
    #[cfg(test)]
    fn is_accessibility_active(&self, window: WidgetId) -> bool {
        self.accessibility.is_active(window)
    }

    /// Returns what has changed in the accessibility tree of a `Window` since
    /// the previous call: the nodes that are new or different, and the node
    /// that has the focus. The first update after the tree is requested contains
    /// the whole tree.
    ///
    /// The tree consists of the nodes that the widgets of the window report
    /// (see `WidgetWithAccessibility::accessibility_nodes`), with the properties
    /// that the system adds to them. The id of the primary node of a widget
    /// is the number of the id of the widget. The root of the tree is the node
    /// of the `Window`. A node of a widget is a child of the node of its closest
    /// ancestor that has one. The widgets of a `Window` inside the window
    /// are in the tree of that window.
    ///
    /// The widgets are asked for their nodes only when they could have changed.
    /// The styles and the layout should be up to date.
    ///
    /// Returns `None` if nothing has changed or if the tree is not requested
    /// (see `set_accessibility_active`).
    pub(crate) fn accessibility_update(
        &mut self,
        system: &mut System,
        window: WidgetId,
    ) -> Option<accesskit::TreeUpdate> {
        self.apply_changes(system);
        let mut cx = UpdateContext {
            tree: &self.tree,
            styles: &self.styles,
            layout: &self.layout,
            focus: &self.focus,
            labels: self.labels.links(&self.refs),
            system,
        };
        self.accessibility.take_update(&mut cx, window)
    }

    /// Handles an action that an assistive technology has requested for a node
    /// of the accessibility tree of a `Window`.
    ///
    /// `accesskit::Action::Focus` gives the keyboard focus to the widget of the node,
    /// or to the widget that it's a key event delegate of. Any other action is passed
    /// to the widget (see `WidgetWithAccessibility::action_request`), together with
    /// the before and after handlers registered for it (see `DeliveredEvent`).
    ///
    /// A request that cannot be fulfilled is ignored and logged as a warning:
    /// the tree is not requested, there is no such node, or its widget is disabled
    /// or cannot receive the focus.
    ///
    /// Returns the widgets that have received an event: they must be brought
    /// up to date with `expand_many`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub(crate) fn accessibility_action(
        &mut self,
        system: &mut System,
        window: WidgetId,
        request: accesskit::ActionRequest,
    ) -> anyhow::Result<Vec<WidgetId>> {
        if !self.tree.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        self.apply_changes(system);
        let mut touched = Vec::new();
        let Some(action) = self.accessibility.resolve_action(window, request) else {
            return Ok(touched);
        };
        let mut cx = InputContext {
            tree: &mut self.tree,
            styles: &mut self.styles,
            layout: &self.layout,
            system,
            ime_resets: &mut self.ime_resets,
            touched: &mut touched,
        };
        match action {
            ResolvedAction::Focus(id) => {
                let reason = FocusReason::Accessibility;
                if let Err(error) = self.focus.set_focus(&mut cx, id, reason) {
                    warn!("failed to handle an accessibility action: {error:#}");
                }
            }
            ResolvedAction::Widget(id, request) => {
                if !cx.styles.is_enabled(id).unwrap_or(false) {
                    warn!(%id, "accessibility action for a disabled widget");
                    return Ok(touched);
                }
                deliver(
                    &mut cx,
                    id,
                    "action_request",
                    request,
                    |widget| {
                        let widget = widget.as_widget_with_accessibility()?;
                        Some(&widget.as_ref().action_request)
                    },
                    |widget, event| {
                        let widget = widget.as_widget_with_accessibility_mut()?;
                        Some(widget.action_request(event).map(|()| false))
                    },
                );
            }
        }
        Ok(touched)
    }
}

impl Deref for Ui {
    type Target = Tree;

    fn deref(&self) -> &Tree {
        &self.tree
    }
}
