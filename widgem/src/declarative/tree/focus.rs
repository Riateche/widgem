//! Keyboard focus of the windows.
//!
//! Each `Window` has at most one focused widget: the widget that receives
//! the keyboard events of the window first. See `WidgetWithKeyEvents`.

use {
    super::{Node, Tree, WidgetId},
    crate::{
        declarative::{
            event::Event,
            input::{FocusEvent, FocusReason, InputMethodEvent, KeyboardInput},
            key::KeyPath,
            system::System,
            widgets::Window,
        },
        types::Rect,
    },
    anyhow::bail,
    std::{
        collections::{BTreeMap, HashMap},
        mem,
        ops::Bound,
    },
    winit::keyboard::{Key, ModifiersState, NamedKey},
};

#[cfg(test)]
mod tests;

/// State of the keyboard focus in a `Window`.
#[derive(Debug, Default)]
pub(super) struct FocusState {
    /// The widgets of the window that can receive the focus, by their paths in the tree.
    /// The order of the paths is the order of the widgets in the tree,
    /// and it's the order in which the Tab key goes through them.
    ///
    /// The list is updated when a widget is added, changed or removed
    /// (see `Tree::refresh_focusable`): it's never rebuilt from the tree.
    focusable: BTreeMap<KeyPath, WidgetId>,
    focused: Option<WidgetId>,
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

/// Returns whether the widget can receive the focus now: it's focusable (see
/// `WidgetWithKeyEvents::is_focusable`), it's in a window, it's not disabled or hidden,
/// and neither are its ancestors.
///
/// A widget whose style is not calculated yet cannot: it's not known
/// whether it's disabled or hidden.
fn can_receive_focus(node: &Node) -> bool {
    let Some(widget) = node.widget.as_widget_with_key_events() else {
        return false;
    };
    if !widget.is_focusable() || node.window.is_none() {
        return false;
    }
    node.style
        .as_ref()
        .is_some_and(|style| style.is_enabled() && !style.is_hidden())
}

impl Tree {
    /// Adds the widget to the list of focusable widgets of its window or removes it
    /// from the list, if whether it can receive the focus has changed.
    ///
    /// It must be called whenever that could have changed: when the widget is updated
    /// and when its style is calculated. A removed widget is handled
    /// by `forget_focusable`.
    pub(super) fn refresh_focusable(&mut self, id: WidgetId) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let can_receive_focus = can_receive_focus(node);
        if can_receive_focus == node.is_registered_focusable {
            return;
        }
        let Some(window) = node.window else {
            return;
        };
        // The list is ordered by path.
        let Ok(path) = self.path(id).cloned() else {
            return;
        };
        let state = self.focus.entry(window).or_default();
        if can_receive_focus {
            state.focusable.insert(path, id);
        } else {
            state.focusable.remove(&path);
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.is_registered_focusable = can_receive_focus;
        }
    }

    /// Removes a widget that is taken out of the tree from the list
    /// of focusable widgets of its window.
    pub(super) fn forget_focusable(&mut self, node: &Node) {
        if !node.is_registered_focusable {
            return;
        }
        let (Some(window), Some(path)) = (node.window, node.path.get()) else {
            return;
        };
        if let Some(state) = self.focus.get_mut(&window) {
            state.focusable.remove(path);
        }
    }

    /// Returns the widget if it can receive the keyboard focus, or else its closest
    /// ancestor in the same window that can.
    pub(in crate::declarative) fn focusable_at_or_above(&self, id: WidgetId) -> Option<WidgetId> {
        let mut node = self.nodes.get(&id)?;
        let window = node.window?;
        loop {
            if node.is_registered_focusable {
                return Some(node.id);
            }
            if node.id == window {
                return None;
            }
            node = self.nodes.get(&node.parent()?)?;
        }
    }

    /// Removes the state of the focus in a window that no longer exists.
    pub(super) fn forget_focus_state(&mut self, window: WidgetId) {
        self.focus.remove(&window);
        self.ime_reset_requests.remove(&window);
    }

    /// Returns the state of the focus in a window, creating it if needed.
    ///
    /// Returns an error if the widget is not a `Window`.
    fn focus_state_mut(&mut self, window: WidgetId) -> anyhow::Result<&mut FocusState> {
        if !self.is_window(window) {
            bail!("widget {window} is not a Window");
        }
        Ok(self.focus.entry(window).or_default())
    }

    /// Takes the state of the focus in a window out of the tree, for the functions
    /// that change it while calling the widgets. It must be put back
    /// with `self.focus.insert`, so nothing may return early in between.
    fn take_focus_state(&mut self, window: WidgetId) -> anyhow::Result<FocusState> {
        Ok(mem::take(self.focus_state_mut(window)?))
    }

    /// Brings the focus of all windows up to date with the tree and the styles,
    /// which should be up to date:
    ///
    /// - If the focused widget of a window can no longer receive the focus
    ///   (it's removed, disabled, hidden or made not focusable), it loses the focus.
    /// - If a window has no focused widget, its first focusable widget
    ///   receives the focus.
    /// - If the key event delegates of a focused widget have changed,
    ///   they are notified.
    ///
    /// Returns the widgets that have been notified of a focus change:
    /// they must be brought up to date with `expand_many`.
    pub fn update_focus(&mut self, system: &mut System) -> Vec<WidgetId> {
        let mut touched = Vec::new();
        let windows: Vec<WidgetId> = self.focus.keys().copied().collect();
        for window in windows {
            let Some(mut state) = self.focus.remove(&window) else {
                continue;
            };
            let is_focused_valid = state.focused.is_some_and(|focused| {
                let node = self.nodes.get(&focused);
                node.is_some_and(|node| node.is_registered_focusable)
            });
            if !is_focused_valid {
                state.focused = state.focusable.values().next().copied();
            }
            // The delegates could have changed even if the focused widget is the same.
            self.apply_focus(system, &mut state, FocusReason::Auto, &mut touched);
            self.focus.insert(window, state);
        }
        touched
    }

    /// Gives the focus of its window to the widget.
    ///
    /// Returns the widgets that have been notified of the focus change:
    /// they must be brought up to date with `expand_many`.
    ///
    /// Returns an error if there is no such widget or it cannot receive the focus
    /// (see `focusable_widgets`).
    pub fn set_focus(
        &mut self,
        system: &mut System,
        id: WidgetId,
        reason: FocusReason,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let node = self.node(id)?;
        let Some(window) = node.window else {
            bail!("widget {id} cannot receive the focus");
        };
        if !node.is_registered_focusable {
            bail!("widget {id} cannot receive the focus");
        }
        let mut state = self.take_focus_state(window)?;
        let mut touched = Vec::new();
        state.focused = Some(id);
        self.apply_focus(system, &mut state, reason, &mut touched);
        self.focus.insert(window, state);
        Ok(touched)
    }

    /// Makes the widgets that have the focus (see `FocusState::focused_delegates`) match
    /// `state.focused`: the widgets that are no longer among them are notified first,
    /// then the new ones are, with `reason`.
    fn apply_focus(
        &mut self,
        system: &mut System,
        state: &mut FocusState,
        reason: FocusReason,
        touched: &mut Vec<WidgetId>,
    ) {
        let mut chain = Vec::new();
        let mut next = state.focused;
        while let Some(id) = next {
            chain.push(id);
            next = self.key_event_delegate(id);
        }
        if chain == state.focused_delegates {
            return;
        }
        let old_chain = mem::replace(&mut state.focused_delegates, chain);
        for id in &old_chain {
            if !state.focused_delegates.contains(id) {
                self.set_node_focused(system, *id, false, FocusEvent::Out, touched);
            }
        }
        for id in &state.focused_delegates {
            if !old_chain.contains(id) {
                self.set_node_focused(system, *id, true, FocusEvent::In(reason), touched);
            }
        }
    }

    /// Sets whether the widget has the `:focus` pseudo-class and notifies it.
    /// Nothing is done if the widget no longer exists.
    fn set_node_focused(
        &mut self,
        system: &mut System,
        id: WidgetId,
        is_focused: bool,
        event: FocusEvent,
        touched: &mut Vec<WidgetId>,
    ) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        node.is_focused = is_focused;
        self.send_focus_event(system, id, event, touched);
    }

    fn send_focus_event(
        &mut self,
        system: &mut System,
        id: WidgetId,
        event: FocusEvent,
        touched: &mut Vec<WidgetId>,
    ) {
        self.call_key_handler(system, id, touched, "focus_event", |widget, system, id| {
            widget.focus_event(Event::new(event, system, id))
        });
    }

    /// Returns the widget of a `Window` that has the keyboard focus, if there is one.
    pub fn focused_widget(&self, window: WidgetId) -> Option<WidgetId> {
        self.focus.get(&window)?.focused
    }

    /// Returns the widgets of a `Window` that can receive the focus, in the order
    /// in which the Tab key goes through them: the order of the widgets in the tree.
    ///
    /// These are the widgets that are focusable (see `WidgetWithKeyEvents::is_focusable`)
    /// and are not disabled or hidden, as of the last calculation of the styles.
    /// The widgets of a nested `Window` belong to that window.
    pub fn focusable_widgets(&self, window: WidgetId) -> impl Iterator<Item = WidgetId> + '_ {
        let state = self.focus.get(&window);
        state
            .into_iter()
            .flat_map(|state| state.focusable.values().copied())
    }

    /// Returns whether the widget has the `:focus` pseudo-class: it has the keyboard focus
    /// of its window, or it's a key event delegate of the widget that has it.
    pub fn is_focused(&self, id: WidgetId) -> anyhow::Result<bool> {
        Ok(self.node(id)?.is_focused)
    }

    /// Returns the modifier keys that are held down in a `Window`
    /// (see `set_modifiers`).
    pub fn modifiers(&self, window: WidgetId) -> ModifiersState {
        let state = self.focus.get(&window);
        state.map_or(ModifiersState::empty(), |state| state.modifiers)
    }

    /// Stores the modifier keys that are held down in a `Window`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub fn set_modifiers(
        &mut self,
        window: WidgetId,
        modifiers: ModifiersState,
    ) -> anyhow::Result<()> {
        self.focus_state_mut(window)?.modifiers = modifiers;
        Ok(())
    }

    /// Returns whether a `Window` is the active window of the OS,
    /// as reported to `window_focus_changed`.
    pub fn is_window_focused(&self, window: WidgetId) -> bool {
        let state = self.focus.get(&window);
        state.is_some_and(|state| state.is_window_focused)
    }

    /// Returns whether the input method should be enabled in a `Window`: the focused widget
    /// of the window or one of its key event delegates accepts its events
    /// (see `WidgetWithKeyEvents::accepts_input_method`).
    pub fn is_ime_allowed(&self, window: WidgetId) -> bool {
        let Some(state) = self.focus.get(&window) else {
            return false;
        };
        state.focused_delegates.iter().any(|id| {
            let node = self.nodes.get(id);
            let widget = node.and_then(|node| node.widget.as_widget_with_key_events());
            widget.is_some_and(|widget| widget.accepts_input_method())
        })
    }

    /// Returns whether a widget of a `Window` has called `System::cancel_ime_preedit`
    /// since the previous call. The input method of the OS window must be reset then.
    pub fn take_ime_reset_request(&mut self, window: WidgetId) -> bool {
        self.ime_reset_requests.remove(&window)
    }

    /// Returns where the input method of a `Window` should show its window,
    /// in the coordinates of the window: the area that a widget reported with
    /// `DrawContext::set_ime_cursor_area` when the window was drawn last.
    pub fn ime_cursor_area(&self, window: WidgetId) -> Option<Rect> {
        self.focus.get(&window)?.ime_cursor_area
    }

    /// Stores where the input method should show its window (see `ime_cursor_area`):
    /// what was reported when `window` was drawn. `None` if nothing was reported.
    pub(in crate::declarative) fn set_ime_cursor_area(
        &mut self,
        window: WidgetId,
        area: Option<Rect>,
    ) {
        if area.is_some() || self.focus.contains_key(&window) {
            let state = self.focus.entry(window).or_default();
            state.ime_cursor_area = area;
        }
    }

    /// Brings the input methods of the OS windows up to date with the focus
    /// (see `is_ime_allowed`, `take_ime_reset_request` and `ime_cursor_area`).
    /// It must be called after the focus could have changed and after
    /// a window is drawn.
    pub(crate) fn sync_native_ime(&mut self) {
        let windows: Vec<WidgetId> = self.windows().collect();
        for id in windows {
            let is_allowed = self.is_ime_allowed(id);
            let reset = self.take_ime_reset_request(id);
            let cursor_area = self.ime_cursor_area(id);
            // The widget is not changed by this, so it's not accessed with `widget_mut`.
            let node = self.nodes.get_mut(&id);
            let window = node.and_then(|node| node.widget.downcast_mut::<Window>());
            if let Some(window) = window {
                window.sync_ime(is_allowed, cursor_area, reset);
            }
        }
    }

    /// Stores whether a `Window` is the active window of the OS and notifies
    /// its focused widget and the delegates of that widget.
    /// The focused widget keeps the focus in an inactive window.
    ///
    /// The `Window` has the `:active` pseudo-class while it's active
    /// (see `Window::is_active`).
    pub(in crate::declarative) fn set_window_focused(
        &mut self,
        system: &mut System,
        window: WidgetId,
        is_window_focused: bool,
        touched: &mut Vec<WidgetId>,
    ) -> anyhow::Result<()> {
        let state = self.focus_state_mut(window)?;
        if state.is_window_focused == is_window_focused {
            return Ok(());
        }
        state.is_window_focused = is_window_focused;
        let delegates = state.focused_delegates.clone();
        let widget = self.nodes.get_mut(&window);
        if let Some(widget) = widget.and_then(|node| node.widget.downcast_mut::<Window>()) {
            widget.set_active(is_window_focused);
            // Its pseudo-classes have changed.
            self.restyle_queue.add(window);
        }
        for id in delegates {
            let event = FocusEvent::WindowFocusChanged(is_window_focused);
            self.send_focus_event(system, id, event, touched);
        }
        Ok(())
    }

    /// Handles a key press or release in a `Window`.
    ///
    /// The event is dispatched to the focused widget of the window (see
    /// `keyboard_input`). If nobody consumes it and it's a press of the Tab key,
    /// the focus moves to the next focusable widget of the window, or to the previous one
    /// if Shift is held down. The first widget follows the last one.
    ///
    /// Returns the widgets that have received an event: they must be brought
    /// up to date with `expand_many`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub fn window_keyboard_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let focused = self.focus_state_mut(window)?.focused;
        let mut touched = Vec::new();
        let mut is_consumed = false;
        if let Some(focused) = focused {
            (is_consumed, touched) = self.keyboard_input(system, focused, input.clone())?;
        }
        if is_consumed {
            return Ok(touched);
        }
        let state = self.focus.get(&window);
        let next = state.and_then(|state| next_focus_target(state, &self.nodes, &input));
        let Some(next) = next else {
            return Ok(touched);
        };
        let mut state = self.take_focus_state(window)?;
        state.focused = Some(next);
        self.apply_focus(system, &mut state, FocusReason::Tab, &mut touched);
        self.focus.insert(window, state);
        Ok(touched)
    }

    /// Handles an input method event in a `Window`: dispatches it to the focused widget
    /// of the window (see `input_method_event`).
    ///
    /// Returns the widgets that have received the event: they must be brought
    /// up to date with `expand_many`.
    ///
    /// Returns an error if the widget is not a `Window`.
    pub fn window_input_method_event(
        &mut self,
        system: &mut System,
        window: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<Vec<WidgetId>> {
        let Some(focused) = self.focus_state_mut(window)?.focused else {
            return Ok(Vec::new());
        };
        let (_, touched) = self.input_method_event(system, focused, event)?;
        Ok(touched)
    }
}

/// Returns the widget that receives the focus when the input is not consumed:
/// the next or the previous focusable widget if it's a press of Tab or Shift+Tab.
/// Returns `None` if the focus doesn't move.
fn next_focus_target(
    state: &FocusState,
    nodes: &HashMap<WidgetId, Node>,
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
    let focused_node = state.focused.and_then(|focused| nodes.get(&focused));
    // A focused widget is in the list, so it has a path.
    let current = focused_node.and_then(|node| node.path.get());
    let list = &state.focusable;
    let target = if is_backward {
        let previous = current.and_then(|path| list.range(..path).next_back());
        previous.or_else(|| list.iter().next_back())
    } else {
        let after =
            current.and_then(|path| list.range((Bound::Excluded(path), Bound::Unbounded)).next());
        after.or_else(|| list.iter().next())
    };
    let (_, target) = target?;
    if Some(*target) == state.focused {
        return None;
    }
    Some(*target)
}
