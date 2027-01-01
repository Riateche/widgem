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
            FocusEvent, KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent, MouseMoveEvent,
            WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        menu::{MenuItem, MenuItemEvents},
        property::Property,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{
            ItemValue, Text,
            menu_action::{
                item_accessibility_node, item_action_request, item_focus_event,
                item_keyboard_input, item_mouse_input, item_mouse_move,
            },
        },
    },
    anyhow::bail,
    cosmic_text::Wrap,
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// An item of a `Dropdown`: a value and the text that is displayed for it.
///
/// Items are created by the owner of the dropdown and added to it
/// with `Dropdown::with_item`:
///
/// ```ignore
/// DropdownItem::new(0xFF0000, "Red")
/// ```
///
/// `value` is what the value of the dropdown becomes when the user chooses the item.
///
/// The dropdown shows copies of the item: one in its popup and, while the item
/// is current, one in the dropdown itself. It keeps what was set for the item:
///
/// - The key (see `Widget::with_key`) identifies the item among the items
///   of the dropdown. An item without a key gets an auto key.
/// - The sorting key (see `Widget::with_sorting_key`) changes the position
///   of the item among the items.
/// - The user cannot choose a disabled item (see `Widget::with_enabled`).
///
/// Builds a `Text` with the text.
///
/// `is_in_popup` is set by the dropdown. An item of the popup is a menu item:
/// it implements `MenuItem` and behaves like `MenuAction`. An item that is not
/// in the popup only displays its text in a single line: it ignores the mouse
/// and the keys, cannot receive the keyboard focus and is not presented
/// to assistive technologies (the dropdown reports its text).
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct DropdownItem<T: ItemValue> {
    /// The value of the item.
    #[property(required)]
    value: Property<T>,
    /// The displayed text.
    #[property(required)]
    text: Property<String>,
    /// Whether the item is an item of the popup of its dropdown. Default is `false`.
    /// It's set by the dropdown.
    is_in_popup: Property<bool>,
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

impl<T: ItemValue> Build for DropdownItem<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The item or its dropdown reports the text.
        let mut text = Text::new()
            .with_text(self.text())
            .with_accessibility_enabled(false);
        if !self.is_in_popup() {
            text = text.with_multiline(false).with_wrap(Wrap::None);
        }
        BuildOutput::new().with_child(text.with_key("text").arc())
    }
}

impl<T: ItemValue> MenuItem for DropdownItem<T> {
    /// Returns the text of the item.
    fn search_text(&self) -> Option<&str> {
        Some(self.text())
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for DropdownItem<T> {
    /// Only an item of the popup can receive the keyboard focus.
    fn is_focusable_by_default(&self) -> bool {
        self.is_in_popup()
    }

    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if !self.is_in_popup() {
            return Ok(false);
        }
        Ok(item_keyboard_input(&self.menu_item_events, event.data()))
    }

    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        if self.is_in_popup() {
            item_focus_event(
                &self.menu_item_events,
                self.common.is_current(),
                *event.data(),
            );
        }
        Ok(())
    }
}

impl<T: ItemValue> WidgetWithMouseEvents for DropdownItem<T> {
    /// An item of the popup handles the left mouse button like `MenuAction`.
    /// Otherwise the event is not consumed: the dropdown handles it.
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        if !self.is_in_popup() {
            return Ok(false);
        }
        Ok(item_mouse_input(&self.menu_item_events, &mut event))
    }

    /// An item of the popup asks to become the current item.
    /// The event is not consumed.
    fn mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        if self.is_in_popup() {
            item_mouse_move(
                &self.menu_item_events,
                self.common.is_current(),
                event.data(),
            );
        }
        Ok(false)
    }
}

impl<T: ItemValue> WidgetWithAccessibility for DropdownItem<T> {
    /// Returns the node of a menu item for an item of the popup (see `MenuAction`).
    /// An item that is not in the popup has no node.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        if !self.is_in_popup() {
            return Ok(None);
        }
        let node = item_accessibility_node(self.text(), self.common.is_current());
        Ok(Some(node.into()))
    }

    /// Handles the requests for an item of the popup like `MenuAction`.
    /// Returns an error if the item is not in the popup.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        if !self.is_in_popup() {
            bail!("unexpected action of an item that is not in a popup");
        }
        item_action_request(
            &self.menu_item_events,
            self.common.is_current(),
            event.data(),
        )
    }
}
