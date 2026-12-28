//! Keyboard input events.

#[cfg(test)]
use winit::keyboard::{NamedKey, NativeKeyCode};
use {
    crate::{
        build_context::BuildContext,
        event::{DeliveredEvent, Event, Handler},
        key::KeyPath,
        shortcut::KeyCombinations,
        widget::{UpdateFlags, Widget},
        widget_ref::{DynWidgetRef, WidgetRefId},
    },
    derive_more::Debug,
    winit::{
        event::{ElementState, Ime, KeyEvent},
        keyboard::{self, ModifiersState, PhysicalKey, SmolStr},
    },
};

/// Data of the `keyboard_input` event: a key was pressed or released.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardInput {
    /// The meaning of the key in the current keyboard layout,
    /// with the modifiers taken into account.
    pub logical_key: keyboard::Key,
    /// The position of the key on the keyboard.
    pub physical_key: PhysicalKey,
    /// The text produced by the key press, if any.
    pub text: Option<SmolStr>,
    pub state: ElementState,
    /// Whether the event was generated because the key is being held down.
    pub is_repeat: bool,
    /// The modifier keys that were held down at the time of the event.
    pub modifiers: ModifiersState,
}

impl KeyboardInput {
    /// Creates an event from a key event of an OS window. `modifiers` are
    /// the modifier keys that are held down in that window.
    pub(crate) fn from_winit(event: &KeyEvent, modifiers: ModifiersState) -> Self {
        Self {
            logical_key: event.logical_key.clone(),
            physical_key: event.physical_key,
            text: event.text.clone(),
            state: event.state,
            is_repeat: event.repeat,
            modifiers,
        }
    }

    /// Creates an event of a key that has a name, without modifiers.
    ///
    /// The text is the text that this key normally produces, if any.
    /// The physical key is unknown; use `with_physical_key` to set it.
    #[cfg(test)]
    pub(crate) fn named(key: NamedKey, state: ElementState) -> Self {
        Self {
            logical_key: keyboard::Key::Named(key),
            physical_key: PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
            text: key.to_text().map(SmolStr::new),
            state,
            is_repeat: false,
            modifiers: ModifiersState::empty(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_physical_key(mut self, key: keyboard::KeyCode) -> Self {
        self.physical_key = PhysicalKey::Code(key);
        self
    }

    /// Sets the text produced by the key press.
    #[cfg(test)]
    pub(crate) fn with_text(mut self, text: &str) -> Self {
        self.text = Some(SmolStr::new(text));
        self
    }

    #[cfg(test)]
    pub(crate) fn with_modifiers(mut self, modifiers: ModifiersState) -> Self {
        self.modifiers = modifiers;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_repeat(mut self, is_repeat: bool) -> Self {
        self.is_repeat = is_repeat;
        self
    }

    pub fn is_pressed(&self) -> bool {
        self.state.is_pressed()
    }

    /// Returns whether this is a press of one of the key combinations
    /// (see `KeyCombination::matches_key`).
    pub fn matches(&self, combinations: &KeyCombinations) -> bool {
        combinations.matches_key(
            self.is_pressed(),
            self.modifiers,
            &self.logical_key,
            &self.physical_key,
        )
    }
}

/// Data of the `input_method_event` event: an input method (IME) has changed
/// the text that is being composed or has produced text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputMethodEvent {
    ime: Ime,
}

impl InputMethodEvent {
    pub(crate) fn new(ime: Ime) -> Self {
        Self { ime }
    }

    pub fn ime(&self) -> &Ime {
        &self.ime
    }
}

/// Why a widget has received the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusReason {
    /// The user has pressed a mouse button on the widget.
    Mouse,
    /// The user has moved the focus to the widget with the Tab key.
    Keyboard,
    /// The user has moved the focus to the widget from another widget of its focus group
    /// with an arrow key (see `WidgetWithKeyEvents::with_focus_group`).
    GroupNavigation,
    /// The system has chosen the widget because no widget of the window had the focus.
    Auto,
    /// An assistive technology has requested the focus for the widget
    /// (see `WidgetWithAccessibility`).
    Accessibility,
    /// The widget has asked for the focus itself (see `SystemContext::request_focus`).
    Request,
    /// The parent of the widget has made it current (see `Widget::with_current`),
    /// or the widget is the closest one that can receive the focus above
    /// the focused widget that has stopped being current.
    Current,
}

/// A change of the keyboard focus that affects a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusEvent {
    /// The widget has received the focus.
    In(FocusReason),
    /// The widget has lost the focus.
    Out,
    /// The window of the widget has become active (`true`) or inactive.
    /// The widget keeps the focus in an inactive window.
    WindowFocusChanged(bool),
}

/// Keyboard events of a widget: the state required for
/// the `WidgetWithKeyEvents` extension trait.
///
/// Widgets that handle the keyboard store this in a field and implement
/// `WidgetWithKeyEvents`. `#[derive(Widget)]` does the latter for a field of this type
/// marked with `#[derive_extension]`.
#[derive(Debug, Clone, Default)]
pub struct KeyEvents {
    #[debug(skip)]
    pub keyboard_input: DeliveredEvent<KeyboardInput>,
    #[debug(skip)]
    pub input_method_event: DeliveredEvent<InputMethodEvent>,
    #[debug(skip)]
    pub focus_event: DeliveredEvent<FocusEvent>,
    /// Set by `WidgetWithKeyEvents::with_focusable`.
    is_focusable: Option<bool>,
    /// Set by `WidgetWithKeyEvents::with_focus_group`.
    focus_group: Option<WidgetRefId>,
}

impl KeyEvents {
    /// Whether the widget is focusable, if it was specified
    /// with `WidgetWithKeyEvents::with_focusable`.
    pub fn is_focusable(&self) -> Option<bool> {
        self.is_focusable
    }

    /// Specifies whether the widget is focusable.
    pub fn set_focusable(&mut self, focusable: bool) {
        self.is_focusable = Some(focusable);
    }

    /// The focus group of the widget, if it's in one
    /// (see `WidgetWithKeyEvents::with_focus_group`).
    pub(crate) fn focus_group(&self) -> Option<WidgetRefId> {
        self.focus_group
    }

    /// Puts the widget in a focus group. See `WidgetWithKeyEvents::with_focus_group`.
    pub fn set_focus_group(&mut self, group: DynWidgetRef) {
        self.focus_group = Some(group.id());
    }

    /// Replaces the handlers of all events with the handlers from `new`
    /// and takes its focusable setting and its focus group.
    ///
    /// To be called from `Widget::update`. Returns no flags.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        let Self {
            keyboard_input,
            input_method_event,
            focus_event,
            is_focusable,
            focus_group,
        } = new;
        self.is_focusable = *is_focusable;
        self.focus_group = *focus_group;
        self.keyboard_input.update(keyboard_input)
            | self.input_method_event.update(input_method_event)
            | self.focus_event.update(focus_event)
    }
}

/// Widget extension trait for widgets that handle the keyboard.
/// It adds the builder methods that register handlers of keyboard events.
///
/// The widget stores the state required for this trait (`KeyEvents`) in a field
/// and provides access to it with `AsRef` and `AsMut`.
/// An implementation of the trait can override the callbacks.
/// `Widget::as_widget_with_key_events` and `Widget::as_widget_with_key_events_mut`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `KeyEvents::update`. `#[derive(Widget)]` does all of this
/// and implements the trait for a field of type `KeyEvents` marked with `#[derive_extension]`.
/// To override the callbacks, mark the field with `#[provide_extension]` instead
/// and implement the trait by hand.
///
/// A widget that implements this trait *supports focus*. It is *focusable* unless
/// `with_focusable(false)` is used (or `is_focusable_by_default` is overridden).
///
/// When a keyboard event is dispatched to the widget, the system calls the handlers
/// that the parent of the widget has registered with `before_<event>`
/// (e.g. `before_keyboard_input`), then the callback, then the handlers registered
/// with `after_<event>` (see `DeliveredEvent`). A before handler returns whether
/// it has consumed the event, like the callback. A consumed event goes no further:
/// neither the callback nor the after handlers are called after a before handler
/// consumes it, and the after handlers are not called if the callback consumes it.
/// If the event is not consumed, it is dispatched in the same way to the descendant
/// returned by `key_event_delegate`, if any.
pub trait WidgetWithKeyEvents: Widget + AsRef<KeyEvents> + AsMut<KeyEvents> {
    /// Called when a key is pressed or released and the event is dispatched to this widget.
    ///
    /// Returns whether the widget has consumed the event. An event that is not consumed
    /// is passed on: to the delegate of this widget, then to the system.
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let _ = event;
        Ok(false)
    }

    /// Called when an input method event is dispatched to this widget.
    ///
    /// Returns whether the widget has consumed the event. An event that is not consumed
    /// is passed on to the delegate of this widget.
    fn input_method_event(&mut self, event: Event<'_, InputMethodEvent>) -> anyhow::Result<bool> {
        let _ = event;
        Ok(false)
    }

    /// Called when this widget, or the widget this one is a delegate of, receives
    /// or loses the keyboard focus, and when the window of the focused widget
    /// becomes active or inactive.
    ///
    /// The handlers that the parent has registered with `before_focus_event`
    /// and `after_focus_event` are called before and after it. If a before handler
    /// consumes the event, this function is not called, but the focus changes anyway.
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        let _ = event;
        Ok(())
    }

    /// Whether widgets of this type are focusable when `with_focusable` is not used.
    ///
    /// A widget that only handles the keyboard as a delegate of its parent
    /// overrides this to return `false`.
    fn is_focusable_by_default(&self) -> bool {
        true
    }

    /// Whether this widget can receive the keyboard focus: the value specified with
    /// `with_focusable`, or `is_focusable_by_default()` if it's not specified.
    ///
    /// Not to be overridden.
    fn is_focusable(&self) -> bool {
        self.as_ref()
            .is_focusable()
            .unwrap_or_else(|| self.is_focusable_by_default())
    }

    /// The path of a descendant that receives the keyboard events that this widget
    /// doesn't consume. The path is relative to this widget: its first key is the key
    /// of a child (one of the widgets returned by `build`), the second one is the key
    /// of a child of that child, and so on. So the delegate can be on any nested level.
    /// It must implement `WidgetWithKeyEvents`; normally it's not focusable itself.
    ///
    /// It also receives the focus events of this widget.
    fn key_event_delegate(&self) -> Option<KeyPath> {
        None
    }

    /// Whether an input method (IME) should be available while this widget has the focus
    /// or is the delegate of the widget that has it.
    fn accepts_input_method(&self) -> bool {
        false
    }

    /// Sets whether the widget can receive the keyboard focus.
    fn with_focusable(mut self, focusable: bool) -> Self
    where
        Self: Sized,
    {
        self.as_mut().set_focusable(focusable);
        self
    }

    /// Puts the widget in a focus group: the widgets that have the same reference
    /// are one stop of the Tab key, and the arrow keys move the focus between them.
    /// The reference only identifies the group: it doesn't matter
    /// what it's attached to, if anything. `RadioButton` uses it.
    ///
    /// - The Tab key skips a widget of the group that doesn't have the `:checked`
    ///   pseudo-class if another widget of the group that can receive the focus has it.
    ///   If none has it, every widget of the group is a stop.
    /// - If the focused widget is in a group and doesn't consume a press of an arrow key
    ///   without modifiers, the focus moves to the previous (Up, Left) or the next
    ///   (Down, Right) widget of the group that can receive the focus, in the order
    ///   of the tree. It goes from the last one to the first one and back.
    ///   The widget receives `FocusEvent::In` with `FocusReason::GroupNavigation`.
    fn with_focus_group(mut self, group: impl Into<DynWidgetRef>) -> Self
    where
        Self: Sized,
    {
        self.as_mut().set_focus_group(group.into());
        self
    }

    /// Registers a handler that is called when a key press or release is dispatched to this widget,
    /// before `keyboard_input` of the widget. If the handler returns `true`, the event is consumed:
    /// `keyboard_input` of the widget and the handlers registered with `after_keyboard_input`
    /// are not called.
    fn before_keyboard_input<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, KeyboardInput, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .keyboard_input
            .add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when a key press or release is dispatched to this widget,
    /// after `keyboard_input` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_keyboard_input` or by the widget.
    fn after_keyboard_input<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, KeyboardInput>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().keyboard_input.add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when an input method event is dispatched to this widget,
    /// before `input_method_event` of the widget. If the handler returns `true`, the event is consumed:
    /// `input_method_event` of the widget and the handlers registered with `after_input_method_event`
    /// are not called.
    fn before_input_method_event<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, InputMethodEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .input_method_event
            .add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when an input method event is dispatched to this widget,
    /// after `input_method_event` of the widget. It's not called if the event was consumed
    /// by a handler registered with `before_input_method_event` or by the widget.
    fn after_input_method_event<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, InputMethodEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .input_method_event
            .add_after_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when a focus event is dispatched to this widget
    /// (see `focus_event`), before `focus_event` of the widget. If the handler returns `true`,
    /// the event is consumed: `focus_event` of the widget and the handlers registered
    /// with `after_focus_event` are not called. It doesn't prevent the change of the focus.
    fn before_focus_event<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, FocusEvent, bool>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().focus_event.add_before_handler(ctx, handler);
        self
    }

    /// Registers a handler that is called when a focus event is dispatched to this widget
    /// (see `focus_event`), after `focus_event` of the widget. It's not called if the event
    /// was consumed by a handler registered with `before_focus_event`.
    fn after_focus_event<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, FocusEvent>,
    ) -> Self
    where
        Self: Sized,
    {
        self.as_mut().focus_event.add_after_handler(ctx, handler);
        self
    }
}
