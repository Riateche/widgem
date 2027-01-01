use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::{
            FocusEvent, FocusReason, KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent,
            MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        menu::{MenuItem, MenuItemEvents, MenuKey},
        property::Property,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Text, type_ahead::typed_text},
    },
    anyhow::bail,
    derive_more::Debug,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{Key, NamedKey},
    },
};

#[cfg(test)]
mod tests;

/// A menu item that displays a text and that the user can choose (see `Menu`).
///
/// It implements `MenuItem`: it handles its own input events and tells the menu
/// what the user wants with the events of `MenuItemEvents`. The code that builds
/// the item handles `triggered` (see `MenuItem::on_triggered`).
///
/// - `triggered` is emitted when the left mouse button is released over the item
///   and when the Enter key or the Space key is pressed.
/// - `current_requested` is emitted when the mouse pointer moves over the item
///   while it's not current, and when the item that is not current receives
///   the keyboard focus from the user (e.g. from an assistive technology).
///   The current item of a menu has the `:current` pseudo-class and the keyboard focus.
/// - `previous_item_requested` is emitted when the Up key or Shift+Tab is pressed,
///   and `next_item_requested` when the Down key or Tab is pressed,
///   so Tab doesn't move the focus away from the current item.
/// - `close_requested` is emitted when the Escape key is pressed and when the window
///   of the item becomes inactive while the item has the focus.
/// - `text_typed` is emitted when a key that types text is pressed, except the Space key.
///   The menu then makes the item whose text starts with what has been typed current
///   (see `MenuItem::search_text`, which returns the text of this item).
///
/// Assistive technologies see it as a menu item with the text as its label
/// that is selected while it's current. A screen reader (VoiceOver) moves through
/// a menu by selecting its items: a request to select the item emits
/// `current_requested`, and a request to deselect it is ignored, because
/// the menu decides which item is current. A click requested by them emits
/// `triggered`, whether the item is current or not.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct MenuAction {
    #[property(required)]
    text: Property<String>,
    #[provide_extension]
    #[debug(skip)]
    menu_item_events: MenuItemEvents,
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
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for MenuAction {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The item reports the text itself.
        let text = Text::new()
            .with_text(self.text())
            .with_accessibility_enabled(false);
        BuildOutput::new().with_child(text.with_key("text").arc())
    }
}

impl MenuItem for MenuAction {
    /// Returns the text of the item.
    fn search_text(&self) -> Option<&str> {
        Some(self.text())
    }
}

impl WidgetWithKeyEvents for MenuAction {
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if let Some(key) = MenuKey::new(input) {
            let events = &self.menu_item_events;
            match key {
                MenuKey::PreviousItem => events.previous_item_requested.emit(()),
                MenuKey::NextItem => events.next_item_requested.emit(()),
                MenuKey::Close => events.close_requested.emit(()),
            }
            return Ok(true);
        }
        let is_trigger =
            [Key::Named(NamedKey::Enter), Key::Named(NamedKey::Space)].contains(&input.logical_key);
        if input.is_pressed() && is_trigger {
            self.menu_item_events.triggered.emit(());
            return Ok(true);
        }
        if let Some(text) = typed_text(input) {
            self.menu_item_events.text_typed.emit(text.into());
            return Ok(true);
        }
        Ok(false)
    }

    /// Asks to become the current item when the user gives the focus to the item
    /// that is not current, so that the current item is the one that has the focus.
    /// Asks to close the menu when its window becomes inactive.
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        let events = &self.menu_item_events;
        match *event.data() {
            FocusEvent::In(reason) => {
                let is_from_user = match reason {
                    FocusReason::Mouse
                    | FocusReason::Keyboard
                    | FocusReason::GroupNavigation
                    | FocusReason::Accessibility => true,
                    // The menu has chosen the item, or it's where the focus starts.
                    FocusReason::Current | FocusReason::Auto | FocusReason::Request => false,
                };
                if is_from_user && !self.common.is_current() {
                    events.current_requested.emit(());
                }
            }
            FocusEvent::WindowFocusChanged(false) => events.close_requested.emit(()),
            FocusEvent::Out | FocusEvent::WindowFocusChanged(true) => {}
        }
        Ok(())
    }
}

impl WidgetWithMouseEvents for MenuAction {
    /// The item is triggered when the left mouse button is released over it,
    /// wherever it was pressed: the user can press the button over one item,
    /// move the pointer to another one and release the button there.
    ///
    /// The release is consumed. The press is not, so the item doesn't grab the mouse:
    /// the menu does (see `MenuContent`), and it keeps offering the events to the items
    /// under the pointer. The item asks for the keyboard focus when it's pressed.
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data().clone();
        if input.button() != MouseButton::Left {
            return Ok(false);
        }
        if input.state() == ElementState::Pressed {
            // The press gives the focus to the widget that consumes it, which is the menu.
            // The item that is pressed takes it back.
            event.system().request_focus();
            return Ok(false);
        }
        if input.is_inside() {
            self.menu_item_events.triggered.emit(());
        }
        Ok(true)
    }

    /// Asks to become the current item. The event is not consumed, so the menu
    /// knows that the pointer is over it.
    fn mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        if event.data().is_inside() && !self.common.is_current() {
            self.menu_item_events.current_requested.emit(());
        }
        Ok(false)
    }
}

impl WidgetWithAccessibility for MenuAction {
    /// Returns a node with the role of a menu item and the text as its label.
    /// It's selected if the item is current.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::MenuItem);
        node.set_label(self.text());
        node.set_selected(self.common.is_current());
        node.add_action(accesskit::Action::Click);
        node.add_action(accesskit::Action::Select);
        // Without it, a request to deselect the item would arrive as a click.
        node.add_action(accesskit::Action::RemoveFromSelection);
        Ok(Some(node.into()))
    }

    /// Emits `triggered` when a click is requested, and `current_requested`
    /// when the item that is not current is asked to be selected.
    /// A request to deselect the item does nothing.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        let action = request.action;
        let is_supported = [
            accesskit::Action::Click,
            accesskit::Action::Select,
            accesskit::Action::RemoveFromSelection,
        ]
        .contains(&action);
        if !is_supported {
            bail!("unsupported action of a menu item: {action:?}");
        }
        if let Some(data) = &request.data {
            bail!("unexpected data of {action:?}: {data:?}");
        }
        if action == accesskit::Action::Click {
            self.menu_item_events.triggered.emit(());
        } else if action == accesskit::Action::Select && !self.common.is_current() {
            self.menu_item_events.current_requested.emit(());
        }
        Ok(())
    }
}
