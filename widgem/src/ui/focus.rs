//! Keyboard focus of the windows.
//!
//! Each `Window` has at most one focused widget: the widget that receives
//! the keyboard events of the window first. See `WidgetWithKeyEvents`.

use {
    crate::{
        input::{FocusEvent, FocusReason, InputMethodEvent, KeyEvents, KeyboardInput},
        style::PseudoClasses,
        system::ScrollRequest,
        tree::{Change, OrderPath, Tree, WidgetId},
        types::Rect,
        ui::{
            dispatch::{ImeResets, InputContext, deliver},
            keyboard::{input_method_event, key_event_delegate, keyboard_input},
            labels::LabelLinks,
            style::Styles,
        },
        widget_ref::WidgetRefId,
        widgets::Window,
    },
    anyhow::bail,
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        mem,
        ops::Bound,
    },
    tracing::debug,
    winit::{
        dpi::{PhysicalPosition, PhysicalSize},
        event::Ime,
        keyboard::{Key, ModifiersState, NamedKey},
    },
};

#[cfg(test)]
mod tests;

/// State of the keyboard focus in the windows.
#[derive(Debug, Default)]
pub(super) struct Focus {
    /// The windows that have focusable widgets or have received keyboard events.
    windows: HashMap<WidgetId, FocusState>,
    /// The widgets that are in the lists of focusable widgets of their windows
    /// (see `FocusState::focusable`), with their keys in the lists.
    registered: HashMap<WidgetId, OrderPath>,
    /// The widgets that were current (see `Widget::with_current`) when they were
    /// checked last (see `Focus::refresh_current`).
    current: HashSet<WidgetId>,
}

/// What the OS window of a `Window` was told about the input method last.
/// A new OS window has the input method disabled.
#[derive(Debug, Default)]
struct NativeIme {
    is_allowed: bool,
    /// The area that the window was told to show the input method next to.
    cursor_area: Option<Rect>,
}

impl NativeIme {
    /// Brings the input method of the OS window up to date.
    /// Only what has changed is passed to the OS.
    ///
    /// - `is_allowed`: whether the input method is enabled: a widget that accepts
    ///   its events has the keyboard focus.
    /// - `cursor_area`: where the input method should show its window,
    ///   in the coordinates of the window. `None` keeps the previous area.
    /// - `reset`: whether the input method must discard the text that
    ///   is being composed. It's done by disabling the input method and enabling it again.
    fn sync(
        &mut self,
        window: &winit::window::Window,
        is_allowed: bool,
        cursor_area: Option<Rect>,
        reset: bool,
    ) {
        if is_allowed != self.is_allowed {
            window.set_ime_allowed(is_allowed);
            self.is_allowed = is_allowed;
            // The area is passed again to the input method that is enabled.
            self.cursor_area = None;
        } else if reset && is_allowed {
            window.set_ime_allowed(false);
            window.set_ime_allowed(true);
            self.cursor_area = None;
        }
        if !is_allowed {
            return;
        }
        if let Some(area) = cursor_area {
            if self.cursor_area != Some(area) {
                window.set_ime_cursor_area(
                    PhysicalPosition::from(area.top_left()),
                    PhysicalSize::from(area.size()),
                );
                self.cursor_area = Some(area);
            }
        }
    }
}

/// State of the keyboard focus in a `Window`.
#[derive(Debug, Default)]
struct FocusState {
    /// State of the input method of the OS window of the window.
    native_ime: NativeIme,
    /// The widgets of the window that can receive the focus, by their positions
    /// in the window (see `Tree::order_path`). The order of the positions is the order
    /// of the widgets in the tree, and it's the order in which the Tab key goes
    /// through them.
    ///
    /// The list is updated when a widget is added, changed or removed
    /// (see `Focus::refresh_focusable`): it's never rebuilt from the tree.
    /// When a widget of the window is moved, the positions are read again
    /// (see `Focus::refresh_order`).
    focusable: BTreeMap<OrderPath, WidgetId>,
    focused: Option<WidgetId>,
    /// The widget that has become current (see `Widget::with_current`) since
    /// the focus was brought up to date last: it receives the focus if it can.
    became_current: Option<WidgetId>,
    /// The widget that has stopped being current since the focus was brought
    /// up to date last. If it has the focus and no other widget receives it,
    /// the focus goes to the closest widget above it that can receive it.
    stopped_being_current: Option<WidgetId>,
    /// The focused widget followed by its key event delegate, the delegate
    /// of the delegate, and so on: the widgets that have the `:focus` pseudo-class
    /// and have received `FocusEvent::In`.
    focused_delegates: Vec<WidgetId>,
    /// The modifier keys that are held down in the window.
    modifiers: ModifiersState,
    /// Whether the window is the active window of the OS.
    is_window_focused: bool,
    /// Where the input method should show its window, in the coordinates of the window:
    /// the area that was reported when the window was drawn last.
    ime_cursor_area: Option<Rect>,
}

impl FocusState {
    /// Makes the widgets that have the focus (see `focused_delegates`) match
    /// `focused`: the widgets that are no longer among them are notified first,
    /// then the new ones are, with `reason`. If another widget has become focused
    /// because of the Tab key or an assistive technology, or because it has become
    /// current, the widgets that contain it are asked to show it
    /// (see `System::request_scroll`).
    fn apply_focus(&mut self, cx: &mut InputContext<'_>, reason: FocusReason) {
        let mut chain = Vec::new();
        let mut next = self.focused;
        while let Some(id) = next {
            chain.push(id);
            next = key_event_delegate(cx.tree, id);
        }
        if chain == self.focused_delegates {
            return;
        }
        let old_chain = mem::replace(&mut self.focused_delegates, chain);
        for id in &old_chain {
            if !self.focused_delegates.contains(id) {
                set_widget_focused(cx, *id, false, FocusEvent::Out);
            }
        }
        for id in &self.focused_delegates {
            if !old_chain.contains(id) {
                set_widget_focused(cx, *id, true, FocusEvent::In(reason));
            }
        }
        // A widget that has received the focus from the keyboard should be shown.
        // A mouse user scrolls with the mouse.
        let is_shown_on_focus = match reason {
            FocusReason::Keyboard
            | FocusReason::GroupNavigation
            | FocusReason::Accessibility
            | FocusReason::Current
            | FocusReason::Request => true,
            FocusReason::Mouse | FocusReason::Auto => false,
        };
        if let Some(focused) = self.focused {
            if is_shown_on_focus && old_chain.first() != Some(&focused) {
                cx.system.request_scroll(ScrollRequest {
                    widget: focused,
                    rect: None,
                    only_closest: false,
                });
            }
        }
    }
}

/// Returns whether the widget can receive the focus now: it's focusable (see
/// `WidgetWithKeyEvents::is_focusable`), it's in a window, it's not disabled or hidden,
/// and neither are its ancestors.
///
/// A widget whose style is not calculated yet cannot: it's not known
/// whether it's disabled or hidden.
fn can_receive_focus(tree: &Tree, styles: &Styles, id: WidgetId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    let Some(widget) = node.widget().as_widget_with_key_events() else {
        return false;
    };
    if !widget.is_focusable() || node.window().is_none() {
        return false;
    }
    let is_enabled = styles.is_enabled(id).unwrap_or(false);
    let is_shown = styles.inherited(id).is_ok_and(|style| !style.is_hidden);
    is_enabled && is_shown
}

/// Returns the closest widget above `id` in the window that can receive the focus
/// (one of `registered`).
fn focusable_ancestor(
    tree: &Tree,
    registered: &HashMap<WidgetId, OrderPath>,
    window: WidgetId,
    id: WidgetId,
) -> Option<WidgetId> {
    let mut node = tree.get(id)?;
    while node.id() != window {
        node = tree.get(node.parent()?)?;
        if registered.contains_key(&node.id()) {
            return Some(node.id());
        }
    }
    None
}

/// Sets whether the widget has the `:focus` pseudo-class and notifies it.
/// Nothing is done if the widget no longer exists.
fn set_widget_focused(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    is_focused: bool,
    event: FocusEvent,
) {
    if cx.styles.set_focused(id, is_focused) {
        send_focus_event(cx, id, event);
    }
}

/// Delivers a focus event to the widget: calls the before handlers registered for it,
/// then `focus_event` of the widget, then the after handlers (see `DeliveredEvent`).
fn send_focus_event(cx: &mut InputContext<'_>, id: WidgetId, event: FocusEvent) {
    deliver(
        cx,
        id,
        "focus_event",
        event,
        |widget| Some(&widget.as_widget_with_key_events()?.as_ref().focus_event),
        |widget, event| {
            let widget = widget.as_widget_with_key_events_mut()?;
            Some(widget.focus_event(event).map(|()| false))
        },
    );
}

impl Focus {
    /// Brings the lists of focusable widgets up to date with what has happened in the tree.
    pub(super) fn apply_changes(&mut self, tree: &Tree, styles: &Styles, changes: &[Change]) {
        // The windows that have moved widgets.
        let mut reordered = HashSet::new();
        for change in changes {
            match change {
                Change::Added { .. } => {
                    // The widget cannot receive the focus until its style is calculated.
                }
                Change::Modified { id, .. } => {
                    // The widget could have become focusable or not focusable,
                    // and its parent could have made it current.
                    self.refresh_focusable(tree, styles, *id);
                }
                Change::Removed { id, window, .. } => {
                    self.current.remove(id);
                    if let Some(path) = self.registered.remove(id) {
                        let state = window.and_then(|window| self.windows.get_mut(&window));
                        if let Some(state) = state {
                            state.focusable.remove(&path);
                        }
                    }
                    if *window == Some(*id) {
                        self.windows.remove(id);
                    }
                }
                Change::Moved { window, .. } => {
                    reordered.extend(*window);
                }
            }
        }
        for window in reordered {
            self.refresh_order(tree, window);
        }
    }

    /// Reads the positions of the focusable widgets of a window again:
    /// the positions of a moved widget and of the widgets inside it have changed
    /// (see `Change::Moved`). It's done once for all widgets moved at the same time.
    fn refresh_order(&mut self, tree: &Tree, window: WidgetId) {
        let Some(state) = self.windows.get_mut(&window) else {
            return;
        };
        for (_, id) in mem::take(&mut state.focusable) {
            match tree.order_path(id) {
                Ok(path) => {
                    state.focusable.insert(path.clone(), id);
                    self.registered.insert(id, path);
                }
                Err(_) => {
                    // Not expected: a removed widget is not in the list.
                    self.registered.remove(&id);
                }
            }
        }
    }

    /// Adds the widget to the list of focusable widgets of its window or removes it
    /// from the list, if whether it can receive the focus has changed.
    ///
    /// It must be called whenever that could have changed: when the widget is modified
    /// and when its style is calculated.
    ///
    /// It also notices that the widget has become current or has stopped being current
    /// (see `refresh_current`).
    pub(super) fn refresh_focusable(&mut self, tree: &Tree, styles: &Styles, id: WidgetId) {
        self.refresh_current(tree, id);
        let Some(node) = tree.get(id) else {
            return;
        };
        let can_receive_focus = can_receive_focus(tree, styles, id);
        if can_receive_focus == self.registered.contains_key(&id) {
            return;
        }
        let Some(window) = node.window() else {
            return;
        };
        let state = self.windows.entry(window).or_default();
        if can_receive_focus {
            let Ok(path) = tree.order_path(id) else {
                return;
            };
            state.focusable.insert(path.clone(), id);
            self.registered.insert(id, path);
        } else if let Some(path) = self.registered.remove(&id) {
            state.focusable.remove(&path);
        }
    }

    /// Notices that the parent of the widget has made it current or not current
    /// (see `Widget::with_current`) since the widget was checked last. The focus
    /// follows the current widget: it's moved when the focus is brought up to date
    /// (see `update`).
    fn refresh_current(&mut self, tree: &Tree, id: WidgetId) {
        let Some(node) = tree.get(id) else {
            return;
        };
        let is_current = node.widget().common().is_current();
        if is_current == self.current.contains(&id) {
            return;
        }
        if is_current {
            self.current.insert(id);
        } else {
            self.current.remove(&id);
        }
        let Some(window) = node.window() else {
            return;
        };
        let state = self.windows.entry(window).or_default();
        if is_current {
            state.became_current = Some(id);
        } else {
            if state.became_current == Some(id) {
                state.became_current = None;
            }
            state.stopped_being_current = Some(id);
        }
    }

    /// Returns the widget that receives the keyboard focus when `id` is pressed.
    ///
    /// The widget and then its ancestors in the same window are checked, starting
    /// from the closest one. A widget that can receive the focus is the result.
    /// A widget that is a label (see `WidgetWithAccessibility::with_labelled_by`)
    /// passes the focus on: the result is
    /// the first widget of the same window that it describes and that can receive
    /// the focus, if there is one.
    pub(super) fn focus_target_at_or_above(
        &self,
        tree: &Tree,
        labels: LabelLinks<'_>,
        id: WidgetId,
    ) -> Option<WidgetId> {
        let mut node = tree.get(id)?;
        let window = node.window()?;
        loop {
            if self.registered.contains_key(&node.id()) {
                return Some(node.id());
            }
            let target = labels.targets_of(node.id()).find(|target| {
                self.registered.contains_key(target)
                    && tree.get(*target).and_then(|node| node.window()) == Some(window)
            });
            if target.is_some() {
                return target;
            }
            if node.id() == window {
                return None;
            }
            node = tree.get(node.parent()?)?;
        }
    }

    /// Returns the state of the focus in a window, creating it if needed.
    ///
    /// Returns an error if the widget is not a `Window`.
    fn state_mut(&mut self, tree: &Tree, window: WidgetId) -> anyhow::Result<&mut FocusState> {
        if !tree.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        Ok(self.windows.entry(window).or_default())
    }

    /// See `Ui::update_focus`.
    pub(super) fn update(&mut self, cx: &mut InputContext<'_>) {
        // The widgets that have asked for the focus receive it first, in the order
        // of the requests. A widget that has become current since then takes it from them.
        for id in cx.system.take_focus_requests() {
            if let Err(error) = self.set_focus(cx, id, FocusReason::Request) {
                debug!("request for the focus is ignored: {error:#}");
            }
        }
        for (window, state) in &mut self.windows {
            let can_receive_focus =
                |id: WidgetId| cx.tree.contains(id) && self.registered.contains_key(&id);
            let mut reason = FocusReason::Auto;
            // The focus follows the current widget.
            let became_current = state.became_current.take();
            let stopped_being_current = state.stopped_being_current.take();
            let target = match became_current {
                Some(target) if can_receive_focus(target) => Some(target),
                Some(_) | None => {
                    // The focused widget is not current anymore, and the focus
                    // has not been given to another widget.
                    let abandoned = stopped_being_current
                        .filter(|id| state.focused == Some(*id) && !self.current.contains(id));
                    abandoned
                        .and_then(|id| focusable_ancestor(cx.tree, &self.registered, *window, id))
                }
            };
            if let Some(target) = target {
                if state.focused != Some(target) {
                    state.focused = Some(target);
                    reason = FocusReason::Current;
                }
            }
            let is_focused_valid = state.focused.is_some_and(can_receive_focus);
            if !is_focused_valid {
                state.focused = state.focusable.values().next().copied();
                reason = FocusReason::Auto;
            }
            // The delegates could have changed even if the focused widget is the same.
            state.apply_focus(cx, reason);
        }
    }

    /// See `Ui::set_focus`.
    pub(super) fn set_focus(
        &mut self,
        cx: &mut InputContext<'_>,
        id: WidgetId,
        reason: FocusReason,
    ) -> anyhow::Result<()> {
        let node = cx.tree.node(id)?;
        let Some(window) = node.window() else {
            bail!("widget {id} cannot receive the focus");
        };
        if !self.registered.contains_key(&id) {
            bail!("widget {id} cannot receive the focus");
        }
        let state = self.state_mut(cx.tree, window)?;
        state.focused = Some(id);
        state.apply_focus(cx, reason);
        Ok(())
    }

    /// See `Ui::focused_widget`.
    #[cfg(test)]
    pub(super) fn focused_widget(&self, window: WidgetId) -> Option<WidgetId> {
        self.windows.get(&window)?.focused
    }

    /// Returns the focused widget of a window followed by its key event delegates
    /// (see `FocusState::focused_delegates`).
    pub(super) fn focused_delegates(&self, window: WidgetId) -> &[WidgetId] {
        let state = self.windows.get(&window);
        state.map_or(&[], |state| &state.focused_delegates)
    }

    /// Returns whether the widget can receive the keyboard focus now
    /// (see `Ui::focusable_widgets`).
    pub(super) fn can_receive_focus(&self, id: WidgetId) -> bool {
        self.registered.contains_key(&id)
    }

    /// See `Ui::focusable_widgets`.
    #[cfg(test)]
    pub(super) fn focusable_widgets(
        &self,
        window: WidgetId,
    ) -> impl Iterator<Item = WidgetId> + '_ {
        let state = self.windows.get(&window);
        state
            .into_iter()
            .flat_map(|state| state.focusable.values().copied())
    }

    /// See `Ui::modifiers`.
    pub(super) fn modifiers(&self, window: WidgetId) -> ModifiersState {
        let state = self.windows.get(&window);
        state.map_or(ModifiersState::empty(), |state| state.modifiers)
    }

    /// See `Ui::set_modifiers`.
    pub(super) fn set_modifiers(
        &mut self,
        tree: &Tree,
        window: WidgetId,
        modifiers: ModifiersState,
    ) -> anyhow::Result<()> {
        self.state_mut(tree, window)?.modifiers = modifiers;
        Ok(())
    }

    /// See `Ui::is_window_focused`.
    #[cfg(test)]
    pub(super) fn is_window_focused(&self, window: WidgetId) -> bool {
        let state = self.windows.get(&window);
        state.is_some_and(|state| state.is_window_focused)
    }

    /// See `Ui::is_ime_allowed`.
    pub(super) fn is_ime_allowed(&self, tree: &Tree, window: WidgetId) -> bool {
        let Some(state) = self.windows.get(&window) else {
            return false;
        };
        state.focused_delegates.iter().any(|id| {
            let node = tree.get(*id);
            let widget = node.and_then(|node| node.widget().as_widget_with_key_events());
            widget.is_some_and(|widget| widget.accepts_input_method())
        })
    }

    /// See `Ui::ime_cursor_area`.
    #[cfg(test)]
    pub(super) fn ime_cursor_area(&self, window: WidgetId) -> Option<Rect> {
        self.windows.get(&window)?.ime_cursor_area
    }

    /// Stores where the input method should show its window (see `ime_cursor_area`):
    /// what was reported when `window` was drawn. `None` if nothing was reported.
    pub(super) fn set_ime_cursor_area(&mut self, window: WidgetId, area: Option<Rect>) {
        if area.is_some() || self.windows.contains_key(&window) {
            let state = self.windows.entry(window).or_default();
            state.ime_cursor_area = area;
        }
    }

    /// See `Ui::sync_native_ime`.
    pub(super) fn sync_native_ime(&mut self, tree: &Tree, ime_resets: &mut ImeResets) {
        for id in tree.windows() {
            let is_allowed = self.is_ime_allowed(tree, id);
            let reset = ime_resets.take(id);
            // A window without a state has the input method disabled, like a new OS window.
            let Some(state) = self.windows.get_mut(&id) else {
                continue;
            };
            let node = tree.get(id);
            let window = node.and_then(|node| node.widget().downcast_ref::<Window>());
            let Some(native_window) = window.and_then(Window::native_window) else {
                continue;
            };
            let cursor_area = state.ime_cursor_area;
            state
                .native_ime
                .sync(&native_window, is_allowed, cursor_area, reset);
        }
    }

    /// Stores whether a `Window` is the active window of the OS and notifies
    /// its focused widget and the delegates of that widget.
    /// The focused widget keeps the focus in an inactive window.
    ///
    /// The `Window` has the `:active` pseudo-class while it's active
    /// (see `Window::is_active`).
    pub(super) fn set_window_focused(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        is_window_focused: bool,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        if state.is_window_focused == is_window_focused {
            return Ok(());
        }
        state.is_window_focused = is_window_focused;
        // The window is recorded as modified: its pseudo-classes have changed.
        let is_changed = cx.tree.call_handler(window, |widget, _| {
            widget
                .downcast_mut::<Window>()?
                .set_active(is_window_focused);
            Some(())
        });
        if is_changed.is_some() {
            cx.touched.push(window);
        }
        for id in &state.focused_delegates {
            let event = FocusEvent::WindowFocusChanged(is_window_focused);
            send_focus_event(cx, *id, event);
        }
        Ok(())
    }

    /// See `Ui::window_keyboard_input`.
    pub(super) fn window_keyboard_input(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<()> {
        if !cx.tree.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        // Not `state_mut`: `registered` is read while the state is changed.
        let state = self.windows.entry(window).or_default();
        let is_consumed = match state.focused {
            Some(focused) => keyboard_input(cx, focused, input.clone())?,
            None => false,
        };
        let window_widget = cx.tree.get(window).map(|node| node.widget());
        if let Some(window_widget) =
            window_widget.and_then(|widget| widget.downcast_ref::<Window>())
        {
            window_widget.trigger_shortcuts(&input);
        }
        cx.system.trigger_shortcuts(&input);
        if is_consumed {
            return Ok(());
        }
        let next = next_focus_target(state, &self.registered, cx.tree, &input)
            .map(|next| (next, FocusReason::Keyboard))
            .or_else(|| {
                let next = next_in_focus_group(state, &self.registered, cx.tree, &input)?;
                Some((next, FocusReason::GroupNavigation))
            });
        let Some((next, reason)) = next else {
            return Ok(());
        };
        state.focused = Some(next);
        state.apply_focus(cx, reason);
        Ok(())
    }

    /// See `Ui::window_input_method_event`.
    pub(super) fn window_input_method_event(
        &mut self,
        cx: &mut InputContext<'_>,
        window: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<()> {
        let state = self.state_mut(cx.tree, window)?;
        if *event.ime() == Ime::Enabled {
            // The OS has created the context of the input method. The area that was set
            // before that may not have been applied, so it's passed again
            // (see `sync_native_ime`).
            state.native_ime.cursor_area = None;
        }
        let Some(focused) = state.focused else {
            return Ok(());
        };
        input_method_event(cx, focused, event)?;
        Ok(())
    }
}

/// Returns the widget that receives the focus when the input is not consumed:
/// the next or the previous focusable widget if it's a press of Tab or Shift+Tab.
/// Returns `None` if the focus doesn't move.
fn next_focus_target(
    state: &FocusState,
    registered: &HashMap<WidgetId, OrderPath>,
    tree: &Tree,
    input: &KeyboardInput,
) -> Option<WidgetId> {
    if !input.is_pressed() || input.logical_key != Key::Named(NamedKey::Tab) {
        return None;
    }
    let is_backward = if input.modifiers.is_empty() {
        false
    } else if input.modifiers == ModifiersState::SHIFT {
        true
    } else {
        // It's a shortcut of something else.
        return None;
    };
    other_focusable(state, registered, is_backward).find(|id| is_tab_stop(state, tree, *id))
}

/// Returns the widget that receives the focus when the input is not consumed
/// and the focused widget is in a focus group (see `WidgetWithKeyEvents::with_focus_group`):
/// the previous or the next widget of the group if it's a press of an arrow key
/// without modifiers. Returns `None` if the focus doesn't move.
fn next_in_focus_group(
    state: &FocusState,
    registered: &HashMap<WidgetId, OrderPath>,
    tree: &Tree,
    input: &KeyboardInput,
) -> Option<WidgetId> {
    if !input.is_pressed() || !input.modifiers.is_empty() {
        return None;
    }
    let is_backward = match input.logical_key {
        Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => true,
        Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => false,
        _ => return None,
    };
    let group = focus_group(tree, state.focused?)?;
    other_focusable(state, registered, is_backward).find(|id| focus_group(tree, *id) == Some(group))
}

/// Returns the widgets of the window that can receive the focus, except the focused one,
/// in the order in which the focus goes through them: starting with the one after
/// the focused widget (before it if `is_backward`) and continuing from the other end
/// of the list. If no widget has the focus, it's the whole list.
fn other_focusable<'a>(
    state: &'a FocusState,
    registered: &HashMap<WidgetId, OrderPath>,
    is_backward: bool,
) -> Box<dyn Iterator<Item = WidgetId> + 'a> {
    let list = &state.focusable;
    // A focused widget is in the list.
    let current = state.focused.and_then(|focused| registered.get(&focused));
    let Some(path) = current else {
        return if is_backward {
            Box::new(list.values().rev().copied())
        } else {
            Box::new(list.values().copied())
        };
    };
    let before = list.range(..path);
    let after = list.range((Bound::Excluded(path), Bound::Unbounded));
    if is_backward {
        Box::new(before.rev().chain(after.rev()).map(|(_, id)| *id))
    } else {
        Box::new(after.chain(before).map(|(_, id)| *id))
    }
}

/// Returns the focus group of the widget (see `WidgetWithKeyEvents::with_focus_group`).
fn focus_group(tree: &Tree, id: WidgetId) -> Option<WidgetRefId> {
    let widget = tree.get(id)?.widget().as_widget_with_key_events()?;
    AsRef::<KeyEvents>::as_ref(widget).focus_group()
}

/// Returns whether the Tab key stops at the widget: it's not in a focus group,
/// it has the `:checked` pseudo-class, or no other widget of its group
/// that can receive the focus has it.
fn is_tab_stop(state: &FocusState, tree: &Tree, id: WidgetId) -> bool {
    let Some(group) = focus_group(tree, id) else {
        return true;
    };
    let is_checked = |id: WidgetId| {
        tree.get(id).is_some_and(|node| {
            node.widget()
                .pseudoclasses()
                .contains(PseudoClasses::CHECKED)
        })
    };
    if is_checked(id) {
        return true;
    }
    !state
        .focusable
        .values()
        .any(|other| *other != id && focus_group(tree, *other) == Some(group) && is_checked(*other))
}
