use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, EventEmitter},
        input::{KeyEvents, WidgetWithKeyEvents},
        property::Property,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{ItemValue, Text},
    },
    anyhow::bail,
    cosmic_text::Wrap,
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// What an assistive technology asks to do with an item of a `ListView`
/// (see `ListItem::on_selection_requested`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemSelectionRequest {
    /// Make the item current and the only selected one.
    Replace,
    /// Make the item current and selected. The other items stay selected
    /// if multiple items can be selected.
    Add,
    /// Make the item current and not selected.
    Remove,
}

/// An item of a `ListView`: a value and a line of text that can be selected.
///
/// Items are created by the owner of the list and added to it
/// with `ListView::with_item`:
///
/// ```ignore
/// ListItem::new(Fruit::Apple, "Apple")
/// ```
///
/// `data` is the value that identifies the item in `ListView::current_item`
/// and `ListView::selection`.
///
/// The list shows a copy of the item and keeps what was set for it:
///
/// - The key (see `Widget::with_key`) identifies the item among the items
///   of the list, so an item with a key keeps its state when the items change.
///   An item without a key gets an auto key.
/// - The sorting key (see `Widget::with_sorting_key`) changes the position
///   of the item in the list.
/// - The user cannot make a disabled item (see `Widget::with_enabled`) current
///   or select it (see `ListView`).
///
/// The list decides which items are selected and which one is current,
/// and handles the mouse over the items: it sets `is_selected`, whether the item
/// is current (see `Widget::with_current`) and adds its own handler
/// of `selection_requested`. The item doesn't change itself.
/// A selected item has the `:selected` pseudo-class, and the current item has
/// the `:current` pseudo-class.
///
/// Builds a `Text` with the text in a single line.
///
/// The item doesn't handle the mouse and cannot receive the keyboard focus.
/// The current item is the key event delegate of the list
/// (see `WidgetWithKeyEvents::key_event_delegate`), so it has the `:focus` pseudo-class
/// while the list has the focus. It doesn't handle any keys.
///
/// Assistive technologies see it as an option of a list box with the text
/// as its label, know whether it's selected and can select and deselect it:
/// `selection_requested` is emitted.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct ListItem<T: ItemValue> {
    /// The value of the item.
    #[property(required)]
    data: Property<T>,
    /// The displayed text. It's also the label of the item for assistive technologies.
    #[property(required)]
    text: Property<String>,
    /// Whether the item is selected. Default is `false`. In a `ListView`,
    /// it's set by the list.
    #[pseudoclass(selected)]
    is_selected: Property<bool>,
    /// Emitted when an assistive technology asks to select or to deselect the item.
    #[debug(skip)]
    selection_requested: EventEmitter<ItemSelectionRequest>,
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

impl<T: ItemValue> Build for ListItem<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The item reports the text itself.
        let text = Text::new()
            .with_text(self.text())
            .with_multiline(false)
            .with_wrap(Wrap::None)
            .with_accessibility_enabled(false);
        BuildOutput::new().with_child(text.with_key("text").arc())
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for ListItem<T> {
    /// The item only receives the keyboard events as the delegate of its list.
    fn is_focusable_by_default(&self) -> bool {
        false
    }
}

impl<T: ItemValue> WidgetWithAccessibility for ListItem<T> {
    /// Returns a node with the role of an option of a list box, the text as its label
    /// and whether it's selected.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::ListBoxOption);
        node.set_label(self.text());
        node.set_selected(self.is_selected());
        node.add_action(accesskit::Action::Click);
        node.add_action(accesskit::Action::Select);
        node.add_action(accesskit::Action::AddToSelection);
        node.add_action(accesskit::Action::RemoveFromSelection);
        Ok(Some(node.into()))
    }

    /// Emits `selection_requested`: `Click` and `Select` ask to make the item
    /// the only selected one, `AddToSelection` and `RemoveFromSelection` ask
    /// to select and to deselect it.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        let selection = match request.action {
            accesskit::Action::Click | accesskit::Action::Select => ItemSelectionRequest::Replace,
            accesskit::Action::AddToSelection => ItemSelectionRequest::Add,
            accesskit::Action::RemoveFromSelection => ItemSelectionRequest::Remove,
            action => bail!("unsupported action of an item of a list: {action:?}"),
        };
        if let Some(data) = &request.data {
            bail!("unexpected data of {:?}: {data:?}", request.action);
        }
        self.selection_requested.emit(selection);
        Ok(())
    }
}
