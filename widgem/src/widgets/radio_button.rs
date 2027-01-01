use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, EventEmitter},
        input::{
            FocusEvent, FocusReason, KeyEvents, KeyboardInput, MouseEvents, MouseGrabLostEvent,
            MouseInputEvent, MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        property::{ObservableProperty, Property},
        style::Style,
        system::SystemContext,
        widget::{Build, Widget, WidgetCommon},
        widget_ref::WidgetRef,
        widgets::{
            Image, ItemValue, Text,
            press::{PressChange, PressState, is_space_key},
            radio_group::RadioGroup,
        },
    },
    anyhow::bail,
    derive_more::Debug,
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// A radio button: one of the options of a `RadioGroup`, of which at most one is checked.
///
/// Each radio button has a value. It's created from its group, and it's checked
/// if the value of the group is its value (see `RadioGroup` for how the buttons
/// follow the group). When the user checks the button, it tells the group
/// to take its value (see `RadioGroup::radio_button_checked`). The user cannot
/// uncheck a radio button, only check another one.
///
/// Builds an `Image` that shows whether the radio button is checked, followed by
/// a `Text` with the name, if the name is not empty. The image is chosen
/// by the stylesheet (`RadioButton Image { content: url('radio_button.svg') }`),
/// normally by the theme. A checked radio button has the `:checked` pseudo-class.
///
/// The radio button is checked when the left mouse button is released over it
/// (over the image or over the text) after it was pressed over it.
/// The Space key works like the mouse button while the radio button has the keyboard focus.
/// The Enter key does nothing. While the mouse button or the Space key is held down,
/// the radio button has the `:active` pseudo-class. It stops being held down when
/// the mouse pointer leaves it, so that releasing the mouse button outside of it
/// doesn't check it, and it's held down again when the pointer returns.
///
/// The radio buttons of a group are a focus group
/// (see `WidgetWithKeyEvents::with_focus_group`): the Tab key only stops at the checked one
/// (at each of them if none is checked), and the arrow keys move the focus
/// to the previous or the next one. A radio button that receives the focus with an arrow key
/// is checked, so the arrow keys also choose the option. The Tab key doesn't check
/// a radio button.
///
/// The radio button consumes all mouse button events and mouse movements over it.
///
/// Assistive technologies see it as a radio button with the name as its label,
/// know which radio buttons are in its group (see `Accessibility::set_radio_group`)
/// and can check it.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct RadioButton<T: ItemValue> {
    /// The reference to the group of the radio button.
    #[property(required, copy)]
    group: Property<WidgetRef<RadioGroup<T>>>,
    /// The value that the group takes when the radio button is checked.
    #[property(required)]
    value: Property<T>,
    /// The displayed text. It's also the label of the radio button for assistive technologies.
    #[property(required)]
    name: Property<String>,
    /// Whether the radio button is checked: whether the group had the value of the button
    /// when the button was created. It's always specified.
    #[property(skip_builder)]
    #[pseudoclass(checked)]
    is_checked: ObservableProperty<bool>,
    /// Emitted with `true` when the radio button is pressed with the mouse or
    /// with the Space key, and with `false` when it's released, including when
    /// the mouse pointer leaves a pressed radio button or returns to it.
    #[debug(skip)]
    held_down_changed: EventEmitter<bool>,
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
    /// Whether the radio button is pressed with the mouse or with the Space key.
    press: PressState,
    #[debug(skip)]
    common: WidgetCommon,
}

impl<T: ItemValue> RadioButton<T> {
    /// Creates a radio button of `group` with the value that the group takes
    /// when the button is checked and with the displayed text.
    ///
    /// The group must have a reference attached to it (see `Widget::with_ref`).
    /// If it has none, a warning is logged, the button does nothing when it's checked,
    /// and it's not in a group with other radio buttons for the keyboard
    /// and for assistive technologies.
    pub fn new(group: &RadioGroup<T>, value: T, name: impl Into<String>) -> Self {
        let group_ref = group.widget_ref();
        if group_ref.is_none() {
            warn!("radio group has no reference: attach one with `with_ref`");
        }
        let mut is_checked = ObservableProperty::unspecified(false);
        is_checked.specify(*group.value() == value);
        let mut key_events = KeyEvents::default();
        let mut accessibility = Accessibility::default();
        if let Some(group_ref) = group_ref {
            key_events.set_focus_group(group_ref.into());
            accessibility.set_radio_group(group_ref.into());
        }
        Self {
            group: Property::specified(group_ref.unwrap_or_else(WidgetRef::dangling)),
            value: Property::specified(value),
            name: Property::specified(name.into()),
            is_checked,
            held_down_changed: EventEmitter::new(),
            mouse_events: MouseEvents::default(),
            key_events,
            style: Style::default(),
            accessibility,
            is_active: false,
            press: PressState::default(),
            common: WidgetCommon::default(),
        }
    }

    /// Checks the radio button on behalf of the user: tells the group to take
    /// the value of the button. Nothing is done if the button is checked.
    fn check(&mut self, system: &SystemContext<'_>) {
        if self.is_checked() {
            return;
        }
        // The property is specified, so this only emits `is_checked_change_requested`.
        self.is_checked.set_or_emit(true);
        system.call_widget(
            self.group(),
            RadioGroup::radio_button_checked,
            self.value().clone(),
        );
    }

    /// Reacts to a change of whether the radio button is pressed, if there is one.
    /// Emits `held_down_changed` and checks the radio button if it was clicked.
    fn pressed_changed(&mut self, change: Option<PressChange>, system: &SystemContext<'_>) {
        let Some(change) = change else {
            return;
        };
        self.is_active = change.is_pressed;
        self.held_down_changed.emit(change.is_pressed);
        if !change.is_pressed && change.is_click {
            self.check(system);
        }
    }
}

impl<T: ItemValue> Build for RadioButton<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The image is specified by the stylesheet.
        let mut output =
            BuildOutput::new().with_child(Image::from_style().with_key("indicator").arc())?;
        if !self.name().is_empty() {
            // The radio button reports the name itself.
            let text = Text::new()
                .with_text(self.name())
                .with_accessibility_enabled(false);
            output = output.with_child(text.with_key("text").arc())?;
        }
        Ok(output)
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for RadioButton<T> {
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if !is_space_key(event.data()) {
            // The arrow keys are handled by the system: the radio buttons of a group
            // are a focus group.
            return Ok(false);
        }
        // The key works like the mouse button. While it's held down, the events
        // repeated by the OS are ignored.
        let change = self.press.space_key_input(event.data());
        self.pressed_changed(change, event.system());
        Ok(true)
    }

    /// Checks the radio button if the user has moved the focus to it from another
    /// radio button of its group with an arrow key. The Tab key only gives it the focus.
    ///
    /// Releases the radio button without checking it if it's held down with the Space key
    /// and it loses the focus or its window becomes inactive: the release of the key
    /// would not reach it.
    fn focus_event(&mut self, mut event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        let change = self.press.focus_event(event.data());
        self.pressed_changed(change, event.system());
        if *event.data() == FocusEvent::In(FocusReason::GroupNavigation) {
            self.check(event.system());
        }
        Ok(())
    }
}

impl<T: ItemValue> WidgetWithMouseEvents for RadioButton<T> {
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let change = self.press.mouse_input(event.data());
        self.pressed_changed(change, event.system());
        Ok(true)
    }

    fn mouse_move(&mut self, mut event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        let change = self.press.mouse_move(event.data().is_inside(), true);
        self.pressed_changed(change, event.system());
        Ok(true)
    }

    /// Releases the radio button without checking it, if it's still pressed:
    /// it hasn't received the release of the mouse button.
    fn mouse_grab_lost(&mut self, mut event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        let change = self.press.mouse_grab_lost();
        self.pressed_changed(change, event.system());
        Ok(())
    }
}

impl<T: ItemValue> WidgetWithAccessibility for RadioButton<T> {
    /// Returns a node with the role of a radio button, the name as its label
    /// and whether it's checked. The system adds the radio buttons of its group to it
    /// (see `Accessibility::set_radio_group`).
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::RadioButton);
        node.set_label(self.name());
        node.set_toggled(self.is_checked().into());
        node.add_action(accesskit::Action::Click);
        Ok(Some(node.into()))
    }

    /// Checks the radio button when a click is requested.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, mut event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        if request.action != accesskit::Action::Click {
            bail!("unsupported action of a radio button: {:?}", request.action);
        }
        if let Some(data) = &request.data {
            bail!("unexpected data of Click: {data:?}");
        }
        self.check(event.system());
        Ok(())
    }
}
