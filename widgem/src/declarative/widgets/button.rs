use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
                WidgetWithAccessibility,
            },
            event::{Event, EventEmitter},
            input::{
                Action, KeyCode, KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent,
                MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
            },
            property::Property,
            render_context::RenderContext,
            render_output::RenderOutput,
            style::{Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle},
            system::SystemContext,
            timer::Timer,
            widget::{Render, Widget, WidgetCommon},
            widgets::{Image, Text},
        },
        pixmap::Pixmap,
    },
    anyhow::bail,
    std::time::Duration,
    winit::event::{ElementState, MouseButton},
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
///
/// Emits `triggered` when the left mouse button is released over the button
/// after it was pressed over it (or when it's pressed, see `trigger_on_press`),
/// and when the Space key is pressed. While the mouse button or the key
/// is held down, the button has the `:active` pseudo-class.
///
/// The button consumes all mouse button events and mouse movements over it.
///
/// Assistive technologies see it as a button with the text as its label
/// and can trigger it.
#[derive(Debug, Clone, Widget)]
#[extensions(WidgetWithMouseEvents, WidgetWithKeyEvents, WidgetWithAccessibility)]
pub struct Button {
    #[required]
    text: String,
    /// The image displayed before the text.
    icon: Property<Option<Pixmap>>,
    /// Whether `triggered` is emitted repeatedly while the button is held down
    /// with the mouse: for the first time after `AUTO_REPEAT_DELAY`,
    /// then every `AUTO_REPEAT_INTERVAL`. Default is `false`.
    ///
    /// This is in addition to the events emitted when the button is pressed or released.
    /// The repeating stops while the button is not pressed because the pointer has left it
    /// (see `mouse_leave_sensitive`), and starts with the delay again when it returns.
    auto_repeat: Property<bool>,
    /// Whether `triggered` is emitted when the mouse button is pressed
    /// instead of when it's released. Default is `false`.
    trigger_on_press: Property<bool>,
    /// Whether the button stops being pressed when the mouse pointer leaves it
    /// while the mouse button is held down, so that releasing the mouse button
    /// outside of the button doesn't emit `triggered`. The button is pressed again
    /// when the pointer returns. Default is `true`.
    #[property(default = true)]
    mouse_leave_sensitive: Property<bool>,
    /// Emitted when the button is triggered.
    triggered: EventEmitter<()>,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
    style: Style,
    accessibility: Accessibility,
    #[hidden]
    #[pseudoclass(active)]
    is_active: bool,
    /// Whether the button is pressed with the mouse.
    #[hidden]
    is_pressed_by_mouse: bool,
    /// Whether the button was pressed with the mouse and stopped being pressed
    /// because the pointer left it.
    #[hidden]
    was_pressed_but_moved_out: bool,
    /// The timer of `auto_repeat`. It ticks while the button is pressed with the mouse.
    #[hidden]
    repeat_timer: Option<Timer>,
    common: WidgetCommon,
}

/// How long a `Button` with `auto_repeat` has to be held down
/// before it starts emitting `triggered` repeatedly.
pub const AUTO_REPEAT_DELAY: Duration = Duration::from_millis(500);

/// Time between the `triggered` events that a `Button` with `auto_repeat`
/// emits while it's held down.
pub const AUTO_REPEAT_INTERVAL: Duration = Duration::from_millis(50);

impl Button {
    /// Changes whether the button is pressed with the mouse.
    /// Emits `triggered` according to `trigger_on_press`, unless `suppress_trigger` is set.
    /// Starts or stops the timer of `auto_repeat`.
    fn set_pressed(&mut self, value: bool, suppress_trigger: bool, system: &mut SystemContext<'_>) {
        if self.is_pressed_by_mouse == value {
            return;
        }
        self.is_pressed_by_mouse = value;
        self.is_active = value;
        if value == self.trigger_on_press() && !suppress_trigger {
            self.triggered.emit(());
        }
        if value && self.auto_repeat() {
            let first_tick = system.now() + AUTO_REPEAT_DELAY;
            match &self.repeat_timer {
                Some(timer) => system.reset_timer_to(timer, first_tick),
                None => {
                    let timer = system.add_interval_at(
                        first_tick,
                        AUTO_REPEAT_INTERVAL,
                        Self::auto_repeat_tick,
                    );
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
        if self.is_pressed_by_mouse && self.auto_repeat() {
            self.triggered.emit(());
        } else if let Some(timer) = &self.repeat_timer {
            event.system().cancel_timer(timer);
        }
        Ok(())
    }
}

impl Render for Button {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut output = RenderOutput::new();
        if let Some(icon) = self.icon() {
            output = output.with_child("icon", Image::new(icon.clone()).arc())?;
        }
        // The button reports the text itself.
        let text = Text::new(&self.text).with_accessibility_enabled(false);
        output.with_child("text", text.arc())
    }
}

impl WidgetWithKeyEvents for Button {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.key() != Some(KeyCode::Space) {
            return Ok(false);
        }
        match input.action() {
            Action::Down => {
                self.is_active = true;
                self.triggered.emit(());
            }
            Action::Up => self.is_active = false,
        }
        Ok(true)
    }
}

impl WidgetWithMouseEvents for Button {
    fn mouse_events(&self) -> &MouseEvents {
        &self.mouse_events
    }

    fn mouse_events_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }

    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.button() == MouseButton::Left {
            match input.state() {
                ElementState::Pressed => self.set_pressed(true, false, event.system()),
                ElementState::Released => {
                    self.was_pressed_but_moved_out = false;
                    self.set_pressed(false, false, event.system());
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
        } else if self.is_pressed_by_mouse && self.mouse_leave_sensitive() {
            self.was_pressed_but_moved_out = true;
            self.set_pressed(false, true, event.system());
        }
        Ok(true)
    }
}

impl WidgetWithAccessibility for Button {
    fn accessibility(&self) -> &Accessibility {
        &self.accessibility
    }

    fn accessibility_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }

    /// Returns a node with the role of a button and the text as its label.
    fn accessibility_nodes(
        &mut self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        node.set_label(self.text.as_str());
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

impl WidgetWithItemStyle for Button {}
impl WidgetWithBackground for Button {}
impl WidgetWithLayoutStyle for Button {}
