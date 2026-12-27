use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
                WidgetWithAccessibility,
            },
            build_context::BuildContext,
            build_output::BuildOutput,
            event::{Event, EventEmitter},
            input::{
                FocusEvent, KeyEvents, KeyboardInput, MouseEvents, MouseGrabLostEvent,
                MouseInputEvent, MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
            },
            property::Property,
            style::Style,
            system::SystemContext,
            timer::Timer,
            widget::{Build, Widget, WidgetCommon},
            widgets::{Image, Text},
        },
        pixmap::Pixmap,
    },
    anyhow::bail,
    derive_more::Debug,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    },
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
/// Emits `triggered` when the left mouse button is released over the button
/// after it was pressed over it (or when it's pressed, see `trigger_on_press`).
/// The Space key works like the mouse button while the button has the keyboard focus:
/// the button is triggered when the key is released (or pressed, see `trigger_on_press`).
/// Pressing the Enter key triggers the button immediately.
/// While the mouse button or the Space key is held down, the button has
/// the `:active` pseudo-class.
///
/// The button consumes all mouse button events and mouse movements over it.
///
/// Assistive technologies see it as a button with the text as its label
/// and can trigger it.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct Button {
    #[property(required)]
    text: Property<String>,
    /// Whether the text is displayed. Default is `true`.
    /// Regardless of this setting, the text is still used as the label of the button
    /// for assistive technologies.
    #[property(default = true)]
    text_visible: Property<bool>,
    /// The image displayed before the text.
    ///
    /// The stylesheet can also specify it: `Button Image { content: url('icon.svg') }`.
    /// It takes priority over this property.
    icon: Property<Option<Pixmap>>,
    /// Whether `triggered` is emitted repeatedly while the button is held down
    /// with the mouse or the Space key: for the first time after the auto-repeat delay
    /// of the application, then every auto-repeat interval
    /// (see `AppBuilder::with_auto_repeat_delay`). Default is `false`.
    ///
    /// This is in addition to the events emitted when the button is pressed or released.
    /// The repeating stops while the button is not pressed because the pointer has left it
    /// (see `mouse_leave_sensitive`), and starts with the delay again when it returns.
    auto_repeat: Property<bool>,
    /// Whether `triggered` is emitted when the mouse button or the Space key is pressed
    /// instead of when it's released. Default is `false`.
    trigger_on_press: Property<bool>,
    /// Whether the button stops being pressed when the mouse pointer leaves it
    /// while the mouse button is held down, so that releasing the mouse button
    /// outside of the button doesn't emit `triggered`. The button is pressed again
    /// when the pointer returns. Default is `true`.
    #[property(default = true)]
    mouse_leave_sensitive: Property<bool>,
    /// Emitted when the button is triggered.
    #[debug(skip)]
    triggered: EventEmitter<()>,
    #[provide_extension]
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[pseudoclass(active)]
    is_active: bool,
    /// Whether the button is pressed with the mouse or with the Space key.
    is_pressed: bool,
    /// Whether the button is pressed and it was the Space key that pressed it.
    is_pressed_by_key: bool,
    /// Whether the button was pressed with the mouse and stopped being pressed
    /// because the pointer left it.
    was_pressed_but_moved_out: bool,
    /// The timer of `auto_repeat`. It ticks while the button is pressed.
    repeat_timer: Option<Timer>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Button {
    /// Changes whether the button is pressed.
    /// Emits `triggered` according to `trigger_on_press`, unless `suppress_trigger` is set.
    /// Starts or stops the timer of `auto_repeat`.
    fn set_pressed(&mut self, value: bool, suppress_trigger: bool, system: &mut SystemContext<'_>) {
        if self.is_pressed == value {
            return;
        }
        self.is_pressed = value;
        self.is_active = value;
        if !value {
            self.is_pressed_by_key = false;
        }
        if value == self.trigger_on_press() && !suppress_trigger {
            self.triggered.emit(());
        }
        if value && self.auto_repeat() {
            let first_tick = system.now() + system.auto_repeat_delay();
            let interval = system.auto_repeat_interval();
            match &self.repeat_timer {
                Some(timer) => system.reset_timer_to(timer, first_tick),
                None => {
                    let timer =
                        system.add_interval_at(first_tick, interval, Self::auto_repeat_tick);
                    self.repeat_timer = Some(timer);
                }
            }
        } else if let Some(timer) = &self.repeat_timer {
            system.cancel_timer(timer);
        }
    }

    /// Emits `triggered` for a button that is held down. Stops the timer
    /// if `auto_repeat` has been turned off in the meantime.
    fn auto_repeat_tick(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if self.is_pressed && self.auto_repeat() {
            self.triggered.emit(());
        } else if let Some(timer) = &self.repeat_timer {
            event.system().cancel_timer(timer);
        }
        Ok(())
    }
}

impl Build for Button {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // Without a pixmap, the icon can still be specified by the stylesheet.
        // If it's not, the image is empty and doesn't take any space.
        let icon = match self.icon() {
            Some(icon) => Image::new(icon.clone()),
            None => Image::from_style(),
        };
        let mut output = BuildOutput::new().with_child("icon", icon.arc())?;
        if self.text_visible() {
            // The button reports the text itself.
            let text = Text::new()
                .with_text(self.text())
                .with_accessibility_enabled(false);
            output = output.with_child("text", text.arc())?;
        }
        Ok(output)
    }
}

impl WidgetWithKeyEvents for Button {
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        let is_space = input.logical_key == Key::Named(NamedKey::Space)
            || input.physical_key == PhysicalKey::Code(KeyCode::Space);
        let is_enter = input.logical_key == Key::Named(NamedKey::Enter)
            || input.physical_key == PhysicalKey::Code(KeyCode::Enter)
            || input.physical_key == PhysicalKey::Code(KeyCode::NumpadEnter);
        let (is_key_pressed, is_repeat) = (input.is_pressed(), input.is_repeat);
        if is_space {
            // The key works like the mouse button. While it's held down, the events
            // repeated by the OS are ignored: `auto_repeat` uses its own timer.
            if is_key_pressed {
                if !self.is_pressed && !is_repeat {
                    self.is_pressed_by_key = true;
                    self.set_pressed(true, false, event.system());
                }
            } else if self.is_pressed_by_key {
                self.set_pressed(false, false, event.system());
            }
            Ok(true)
        } else if is_enter {
            if is_key_pressed && !is_repeat {
                self.triggered.emit(());
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Releases the button without emitting `triggered` if it's held down with the Space key
    /// and it loses the focus or its window becomes inactive: the release of the key
    /// would not reach it.
    fn focus_event(&mut self, mut event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        let is_lost = match event.data() {
            FocusEvent::Out | FocusEvent::WindowFocusChanged(false) => true,
            FocusEvent::In(_) | FocusEvent::WindowFocusChanged(true) => false,
        };
        if is_lost && self.is_pressed_by_key {
            self.set_pressed(false, true, event.system());
        }
        Ok(())
    }
}

impl WidgetWithMouseEvents for Button {
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.button() == MouseButton::Left {
            match input.state() {
                ElementState::Pressed => {
                    // The mouse takes over a button that is held down with the Space key.
                    self.is_pressed_by_key = false;
                    self.set_pressed(true, false, event.system());
                }
                ElementState::Released => {
                    self.was_pressed_but_moved_out = false;
                    if !self.is_pressed_by_key {
                        self.set_pressed(false, false, event.system());
                    }
                }
            }
        }
        Ok(true)
    }

    fn mouse_move(&mut self, mut event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        if event.data().is_inside() {
            if self.was_pressed_but_moved_out {
                self.was_pressed_but_moved_out = false;
                self.set_pressed(true, true, event.system());
            }
        } else if self.is_pressed && !self.is_pressed_by_key && self.mouse_leave_sensitive() {
            self.was_pressed_but_moved_out = true;
            self.set_pressed(false, true, event.system());
        }
        Ok(true)
    }

    /// Releases the button without emitting `triggered`, if it's still pressed:
    /// it hasn't received the release of the mouse button.
    fn mouse_grab_lost(&mut self, mut event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.was_pressed_but_moved_out = false;
        if !self.is_pressed_by_key {
            self.set_pressed(false, true, event.system());
        }
        Ok(())
    }
}

impl WidgetWithAccessibility for Button {
    /// Returns a node with the role of a button and the text as its label.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        node.set_label(self.text());
        node.add_action(accesskit::Action::Click);
        Ok(Some(node.into()))
    }

    /// Emits `triggered` when a click is requested.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        if request.action != accesskit::Action::Click {
            bail!("unsupported action of a button: {:?}", request.action);
        }
        if let Some(data) = &request.data {
            bail!("unexpected data of Click: {data:?}");
        }
        self.triggered.emit(());
        Ok(())
    }
}
