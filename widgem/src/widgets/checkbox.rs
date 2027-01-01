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
            FocusEvent, KeyEvents, KeyboardInput, MouseEvents, MouseGrabLostEvent, MouseInputEvent,
            MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        property::{ObservableProperty, Property},
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{
            Image, Text,
            press::{PressChange, PressState, is_space_key},
        },
    },
    anyhow::bail,
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// A checkbox widget that can be switched on and off.
///
/// Builds an `Image` that shows whether the checkbox is checked, followed by
/// a `Text` with the name, if the name is not empty. The image is chosen
/// by the stylesheet (`Checkbox Image { content: url('checkbox.svg') }`),
/// normally by the theme. A checked checkbox has the `:checked` pseudo-class.
///
/// The checkbox is toggled when the left mouse button is released over it
/// (over the image or over the text) after it was pressed over it.
/// The Space key works like the mouse button while the checkbox has the keyboard focus:
/// the checkbox is toggled when the key is released. The Enter key does nothing.
/// While the mouse button or the Space key is held down, the checkbox has
/// the `:active` pseudo-class. It stops being held down when the mouse pointer
/// leaves it, so that releasing the mouse button outside of the checkbox doesn't toggle it,
/// and it's held down again when the pointer returns.
///
/// When the user toggles the checkbox, the widget changes `is_checked` or,
/// if it's specified, emits `is_checked_change_requested` (see `ObservableProperty`).
///
/// The checkbox consumes all mouse button events and mouse movements over it.
///
/// Assistive technologies see it as a checkbox with the name as its label
/// and can toggle it.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct Checkbox {
    /// The displayed text. It's also the label of the checkbox for assistive technologies.
    #[property(required)]
    name: Property<String>,
    /// Whether the checkbox is checked. Default is `false`.
    #[pseudoclass(checked)]
    is_checked: ObservableProperty<bool>,
    /// Emitted with `true` when the checkbox is pressed with the mouse or
    /// with the Space key, and with `false` when it's released, including when
    /// the mouse pointer leaves a pressed checkbox or returns to it.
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
    /// Whether the checkbox is pressed with the mouse or with the Space key.
    press: PressState,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Checkbox {
    /// Toggles the checkbox on behalf of the user.
    fn toggle(&mut self) {
        let value = !self.is_checked();
        self.is_checked.set_or_emit(value);
    }

    /// Reacts to a change of whether the checkbox is pressed, if there is one.
    /// Emits `held_down_changed` and toggles the checkbox if it was clicked.
    fn pressed_changed(&mut self, change: Option<PressChange>) {
        let Some(change) = change else {
            return;
        };
        self.is_active = change.is_pressed;
        self.held_down_changed.emit(change.is_pressed);
        if !change.is_pressed && change.is_click {
            self.toggle();
        }
    }
}

impl Build for Checkbox {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The image is specified by the stylesheet.
        let mut output =
            BuildOutput::new().with_child(Image::from_style().with_key("indicator").arc())?;
        if !self.name().is_empty() {
            // The checkbox reports the name itself.
            let text = Text::new()
                .with_text(self.name())
                .with_accessibility_enabled(false);
            output = output.with_child(text.with_key("text").arc())?;
        }
        Ok(output)
    }
}

impl WidgetWithKeyEvents for Checkbox {
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if !is_space_key(input) {
            return Ok(false);
        }
        // The key works like the mouse button. While it's held down, the events
        // repeated by the OS are ignored.
        let change = self.press.space_key_input(input);
        self.pressed_changed(change);
        Ok(true)
    }

    /// Releases the checkbox without toggling it if it's held down with the Space key
    /// and it loses the focus or its window becomes inactive: the release of the key
    /// would not reach it.
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        let change = self.press.focus_event(event.data());
        self.pressed_changed(change);
        Ok(())
    }
}

impl WidgetWithMouseEvents for Checkbox {
    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let change = self.press.mouse_input(event.data());
        self.pressed_changed(change);
        Ok(true)
    }

    fn mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        let change = self.press.mouse_move(event.data().is_inside(), true);
        self.pressed_changed(change);
        Ok(true)
    }

    /// Releases the checkbox without toggling it, if it's still pressed:
    /// it hasn't received the release of the mouse button.
    fn mouse_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        let change = self.press.mouse_grab_lost();
        self.pressed_changed(change);
        Ok(())
    }
}

impl WidgetWithAccessibility for Checkbox {
    /// Returns a node with the role of a checkbox, the name as its label
    /// and whether it's checked.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::CheckBox);
        node.set_label(self.name());
        node.set_toggled(self.is_checked().into());
        node.add_action(accesskit::Action::Click);
        Ok(Some(node.into()))
    }

    /// Toggles the checkbox when a click is requested.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        if request.action != accesskit::Action::Click {
            bail!("unsupported action of a checkbox: {:?}", request.action);
        }
        if let Some(data) = &request.data {
            bail!("unexpected data of Click: {data:?}");
        }
        self.toggle();
        Ok(())
    }
}
