use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::{Event, EventEmitter, WidgetGeometry},
        input::{
            FocusEvent, FocusReason, KeyEvents, KeyboardInput, MouseEvents, MouseGrabLostEvent,
            MouseInputEvent, MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        key::{Key, KeyPath},
        property::{ObservableProperty, Property},
        shortcut::{Modifiers, standard_shortcuts},
        style::Style,
        types::{PhysicalPixels, Point},
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetCommon},
        widgets::{
            ItemSelectionRequest, ItemValue, ListItem, ScrollArea,
            list_selection::{ListSelection, Motion, SelectionAction, SelectionModifiers},
            press::is_space_key,
            type_ahead::{TypeAhead, typed_text},
        },
    },
    anyhow::bail,
    derive_more::Debug,
    std::{cmp::max, collections::BTreeMap, time::Instant},
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{self, NamedKey},
    },
};

#[cfg(test)]
mod tests;

/// The key of the `ScrollArea` of a `ListView`.
const SCROLL_AREA_KEY: &str = "scroll_area";

/// Returns the items of a list with their keys, in the order in which they are shown.
fn list_items<T: ItemValue>(items: &Children) -> impl Iterator<Item = (&Key, &ListItem<T>)> {
    // The list only has items of this type.
    items
        .iter()
        .filter_map(|(key, item)| Some((key, item.downcast_ref::<ListItem<T>>()?)))
}

/// Whether the user can make the item current and select it:
/// it's not explicitly disabled.
fn is_available(item: &WidgetArc) -> bool {
    item.common().is_enabled()
}

/// A list of text items that the user selects from. The items are in a column
/// that is scrolled when it doesn't fit.
///
/// Each item is a `ListItem`: it has a value of type `T` and a text. The values
/// should be different: items with the same value are selected together,
/// and only the first of them can be current.
///
/// ```ignore
/// ListView::new()
///     .with_item(ListItem::new(Fruit::Apple, "Apple"))?
///     .with_item(ListItem::new(Fruit::Pear, "Pear").with_enabled(false))?
///     .with_multi_selection(true)
///     .bind_selection(ctx, bind!(self.fruits))
///     .arc()
/// ```
///
/// The items are ordered like the children of a widget (see `Children`):
/// in the order in which they are added, unless sorting keys are used
/// (see `Widget::with_sorting_key`). An item is identified by its key
/// (see `Widget::with_key`); an item without a key has an auto key (see `Key`).
/// Give the items keys if the items change over time.
///
/// The user cannot make an explicitly disabled item (see `Widget::with_enabled`)
/// current, select it or activate it: the mouse does nothing on it, the keys
/// and the typed text skip it, and it's left out when a range of items
/// or all items are selected. The owner of the list can still make it current
/// and select it with `current_item` and `selection`, and the user can deselect it.
///
/// `current_item` is the value of the current item: the one that the keys act on.
/// No item is current if it's `None` or if no item has this value.
/// `selection` is the values of the selected items; values that no item has
/// are ignored. Only one item can be selected, unless `is_multi_selection` is `true`:
/// if `selection` has more values, the first item that has one of them is selected.
/// When the user changes the current item or the selection, the list changes
/// these properties or, if they are specified, emits `current_item_change_requested`
/// and `selection_change_requested` (see `ObservableProperty`). The selection
/// is reported in the order of the items. `current_item` can be bound to a place
/// of type `T` with `bind_some!`.
///
/// Builds a `ScrollArea` (key `scroll_area`) with a body that contains
/// a copy of each item with the same key and the same sorting key. The current item
/// has the `:current` pseudo-class and the selected items have the `:selected`
/// pseudo-class. The body is a `ListBody` for stylesheets. It can receive
/// the keyboard focus, and the current item has the `:focus` pseudo-class while it has it.
///
/// "Ctrl" below is the Cmd key on macOS.
///
/// Mouse, with the left button:
///
/// - Pressing the button on an item makes it current and the only selected item.
/// - With Ctrl, the item becomes current and it's selected or deselected;
///   the other items stay as they are if multiple items can be selected.
/// - With Shift, if multiple items can be selected, the items from the anchor
///   to the pressed item are selected instead of the selection. The anchor is
///   the last item that was selected or deselected by itself. With Ctrl+Shift,
///   these items are added to the selection.
/// - Moving the pointer with the button held down (pressed without Ctrl) selects
///   the items from the anchor to the item at the pointer, or just that item
///   if only one item can be selected.
/// - Pressing the button below the items clears the selection if multiple items
///   can be selected.
/// - A double click on an item without modifiers emits `item_activated`.
///
/// Keyboard, while the list has the focus:
///
/// - Up, Down, Home, End, Page Up and Page Down move the current item and make it
///   the only selected item. They stop at the ends of the list. Without a current item,
///   Up and End go to the last item and the other keys go to the first one.
///   Disabled items are skipped.
/// - With Ctrl, they only move the current item. With Shift, if multiple items
///   can be selected, they select the items from the anchor to the new current item.
/// - Space selects the current item; the other items stay selected if multiple items
///   can be selected. Ctrl+Space selects or deselects it.
/// - Ctrl+A selects all items if multiple items can be selected.
/// - Enter emits `item_activated` for the current item.
/// - Typing text moves to the next item whose text starts with it, ignoring the case,
///   as the Down key would. Typing more text without a pause narrows the search.
/// - When the list receives the focus from the Tab key and no item is current,
///   the first item that is not disabled becomes current.
///
/// The list is scrolled to the current item when the user changes it,
/// but not when the owner of the list changes `current_item`.
///
/// Assistive technologies see a list box with an option for each item, know which
/// options are selected, and can select and deselect each of them
/// (see `ListItem`). The focus is reported on the current item.
///
/// Dragging doesn't scroll the list, and there is no way to select the items
/// in a rectangle. In the default theme, the preferred size of the list
/// is the size of its items, so all of them are shown, and the list takes extra space
/// that is available. The items are scrolled when the list is smaller: give it a size
/// (for example, with `WidgetWithItemStyle::with_height`) to limit it.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
#[custom_update(Self::update_fields)]
pub struct ListView<T: ItemValue> {
    /// The value of the current item. Default is `None`: no item is current.
    current_item: ObservableProperty<Option<T>>,
    /// The values of the selected items. Empty by default.
    selection: ObservableProperty<Vec<T>>,
    /// The items (each of them is a `ListItem<T>`) with their keys.
    items: Children,
    /// Whether multiple items can be selected. Default is `false`.
    is_multi_selection: Property<bool>,
    /// Emitted with the value of an item when the user double-clicks it or presses
    /// Enter while it's current.
    #[debug(skip)]
    item_activated: EventEmitter<T>,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

/// Returns the index of the current item of a list: the first of `values`
/// that is `current`.
fn current_index<'a, T: ItemValue>(
    mut values: impl Iterator<Item = &'a T>,
    current: Option<&T>,
) -> Option<usize> {
    let current = current?;
    values.position(|value| value == current)
}

/// Returns the indexes of the selected items of a list: the ones whose values
/// are in `selection`, or the first of them if `is_multi` is `false`.
fn selected_indexes<'a, T: ItemValue>(
    values: impl Iterator<Item = &'a T>,
    selection: &[T],
    is_multi: bool,
) -> Vec<usize> {
    let selected = values
        .enumerate()
        .filter(|(_, value)| selection.contains(value))
        .map(|(index, _)| index);
    if is_multi {
        selected.collect()
    } else {
        selected.take(1).collect()
    }
}

impl<T: ItemValue> ListView<T> {
    /// Adds an item with the key of `item`, or with the next auto key
    /// if it has no key (see `Widget::with_key`). The item goes after the items
    /// that the list already has, unless sorting keys are used
    /// (see `Widget::with_sorting_key`).
    /// Returns an error if an item with this key already exists.
    pub fn with_item(mut self, item: ListItem<T>) -> anyhow::Result<Self> {
        self.items.add(item.arc())?;
        Ok(self)
    }

    /// Adds items: each of them is added like `with_item` does, in the order
    /// of the iterator.
    /// Returns an error if an item with the key of one of them already exists.
    pub fn with_items(
        mut self,
        items: impl IntoIterator<Item = ListItem<T>>,
    ) -> anyhow::Result<Self> {
        for item in items {
            self.items.add(item.arc())?;
        }
        Ok(self)
    }

    /// The items, in the order in which they are shown.
    pub fn items(&self) -> impl Iterator<Item = &ListItem<T>> {
        list_items(&self.items).map(|(_, item)| item)
    }

    fn values(&self) -> impl Iterator<Item = &T> {
        self.items().map(ListItem::data)
    }

    /// Index of the current item among `items`: the first item that has the value
    /// of `current_item`. `None` if there is no such item.
    pub fn current_index(&self) -> Option<usize> {
        current_index(self.values(), self.current_item())
    }

    /// Indexes of the selected items among `items`, in ascending order: the items
    /// whose values are in `selection`, or the first of them if only one item
    /// can be selected.
    pub fn selected_indexes(&self) -> Vec<usize> {
        selected_indexes(self.values(), self.selection(), self.is_multi_selection())
    }

    /// Implementation of `Widget::update`.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            current_item,
            selection,
            items,
            is_multi_selection,
            item_activated,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.current_item.update(current_item);
        flags |= self.selection.update(selection);
        flags |= self.items.update(items);
        flags |= self.is_multi_selection.update(is_multi_selection);
        flags |= self.item_activated.update(item_activated);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// Handles what the user has done: changes `current_item` and `selection`
    /// or requests the changes (see `ObservableProperty::set_or_emit`).
    fn change_requested(&mut self, event: Event<'_, ListChange<T>>) -> anyhow::Result<()> {
        let ListChange { current, selection } = event.into_data();
        self.current_item.set_or_emit(current);
        self.selection.set_or_emit(selection);
        Ok(())
    }
}

impl<T: ItemValue> Build for ListView<T> {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The shown part of the list is not larger than the scroll area.
        let scroll_area = ctx
            .geometry()
            .and_then(|geometry| geometry.child_size(&Key::from(SCROLL_AREA_KEY)));
        let page_height = scroll_area.map_or(0, |size| size.y().to_i32());
        // The body always asks before it changes something.
        let mut body = ListBody::new()
            .with_items(self.items.clone())
            .with_selection(self.selection().clone())
            .with_multi_selection(self.is_multi_selection())
            .with_page_height(page_height)
            .on_change_requested(ctx, Self::change_requested)
            .on_item_activated(ctx, Self::forward_item_activated());
        if let Some(current) = self.current_item() {
            body = body.with_current_item(current.clone());
        }
        BuildOutput::new().with_child(ScrollArea::new(body.arc()).with_key(SCROLL_AREA_KEY).arc())
    }
}

/// What the current item and the selection of a list should become
/// after the user has done something.
#[derive(Debug, Clone, PartialEq)]
struct ListChange<T> {
    current: Option<T>,
    selection: Vec<T>,
}

/// What a key asks a list to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyCommand {
    Move(MotionKey, SelectionModifiers),
    /// Select the current item, or deselect it if `toggle` is `true` and it's selected.
    SelectCurrent {
        toggle: bool,
    },
    SelectAll,
    /// Emit `item_activated` for the current item.
    Activate,
}

/// Where a key moves the current item of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MotionKey {
    Previous,
    Next,
    First,
    Last,
    PageUp,
    PageDown,
}

/// Returns the modifiers of the selection that are held down, or `None`
/// if other modifier keys are held down as well.
fn selection_modifiers(modifiers: Modifiers) -> Option<SelectionModifiers> {
    if !(Modifiers::SHIFT | Modifiers::CTRL_OR_MAC_CMD).contains(modifiers) {
        return None;
    }
    Some(SelectionModifiers {
        toggle: modifiers.contains(Modifiers::CTRL_OR_MAC_CMD),
        extend: modifiers.contains(Modifiers::SHIFT),
    })
}

/// Returns what a keyboard event asks a list to do, if anything, apart from
/// searching for the typed text. Only presses of keys ask for something.
fn key_command(input: &KeyboardInput) -> Option<KeyCommand> {
    if !input.is_pressed() {
        return None;
    }
    if input.matches(&standard_shortcuts().select_all) {
        return Some(KeyCommand::SelectAll);
    }
    let modifiers = selection_modifiers(input.modifiers.into())?;
    if is_space_key(input) {
        if modifiers.extend {
            return None;
        }
        return Some(KeyCommand::SelectCurrent {
            toggle: modifiers.toggle,
        });
    }
    let keyboard::Key::Named(key) = &input.logical_key else {
        return None;
    };
    let motion = match key {
        NamedKey::ArrowUp => MotionKey::Previous,
        NamedKey::ArrowDown => MotionKey::Next,
        NamedKey::Home => MotionKey::First,
        NamedKey::End => MotionKey::Last,
        NamedKey::PageUp => MotionKey::PageUp,
        NamedKey::PageDown => MotionKey::PageDown,
        NamedKey::Enter => {
            if modifiers.is_empty() {
                return Some(KeyCommand::Activate);
            }
            return None;
        }
        _ => return None,
    };
    Some(KeyCommand::Move(motion, modifiers))
}

/// The column of the items of a `ListView`, inside its `ScrollArea`.
/// It handles the mouse, the keyboard and the requests of assistive technologies,
/// and asks the list to change the current item and the selection.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
#[custom_update(Self::update_fields)]
struct ListBody<T: ItemValue> {
    /// The items (each of them is a `ListItem<T>`) with their keys.
    items: Children,
    current_item: Property<Option<T>>,
    selection: Property<Vec<T>>,
    is_multi_selection: Property<bool>,
    /// Height of the part of the list that is shown at once, in physical pixels:
    /// how far Page Up and Page Down move.
    #[property(copy)]
    page_height: Property<i32>,
    /// Emitted when the user changes the current item or the selection.
    #[debug(skip)]
    change_requested: EventEmitter<ListChange<T>>,
    /// Emitted with the value of an item when the user activates it.
    #[debug(skip)]
    item_activated: EventEmitter<T>,
    /// The value of the item that a range of items is selected from
    /// (see `ListSelection::anchor`).
    anchor: Option<T>,
    /// What the user is typing to choose an item.
    type_ahead: TypeAhead,
    /// Whether the left mouse button is held down after a press that lets
    /// the pointer select the items it moves to.
    is_dragging: bool,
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

/// Returns the index of the item of a list with this geometry that contains
/// the vertical position `y`. `keys` are the keys of the items, in the order
/// in which they are shown. The items are as wide as the list.
///
/// If no item contains it and `closest` is `true`, it's the first item for a position
/// above the items and the last one for a position below them.
fn item_at<'a>(
    geometry: WidgetGeometry<'_>,
    keys: impl Iterator<Item = &'a Key>,
    y: PhysicalPixels,
    closest: bool,
) -> Option<usize> {
    let rects = keys
        .enumerate()
        .filter_map(|(index, key)| Some((index, geometry.child_rect(key)?)));
    let mut last = None;
    for (index, rect) in rects {
        if y < rect.top() {
            // The items are in the order of their positions.
            return if closest {
                Some(last.unwrap_or(index))
            } else {
                None
            };
        }
        if y < rect.bottom() {
            return Some(index);
        }
        last = Some(index);
    }
    if closest { last } else { None }
}

impl<T: ItemValue> ListBody<T> {
    fn with_items(mut self, items: Children) -> Self {
        self.items = items;
        self
    }

    /// Implementation of `Widget::update`. The anchor, the typed text and whether
    /// the pointer selects the items are kept.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            items,
            current_item,
            selection,
            is_multi_selection,
            page_height,
            change_requested,
            item_activated,
            anchor: _,
            type_ahead: _,
            is_dragging: _,
            mouse_events,
            key_events,
            style,
            accessibility,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.items.update(items);
        flags |= self.current_item.update(current_item);
        flags |= self.selection.update(selection);
        flags |= self.is_multi_selection.update(is_multi_selection);
        flags |= self.page_height.update(page_height);
        flags |= self.change_requested.update(change_requested);
        flags |= self.item_activated.update(item_activated);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// The values of the items, in the order in which the items are shown.
    /// The indexes of the items are their positions in this order.
    fn values(&self) -> impl Iterator<Item = &T> {
        list_items(&self.items).map(|(_, item)| item.data())
    }

    /// Index of the first item that has this value.
    fn index_of(&self, value: Option<&T>) -> Option<usize> {
        current_index(self.values(), value)
    }

    /// The key of the item with this index.
    fn key_at(&self, index: usize) -> Option<&Key> {
        self.items.keys().nth(index)
    }

    /// The value of the item with this index.
    fn value_at(&self, index: usize) -> Option<&T> {
        self.values().nth(index)
    }

    /// Whether there is an item with this index that the user can make current
    /// and select (see `is_available`).
    fn is_available(&self, index: usize) -> bool {
        self.items
            .iter()
            .nth(index)
            .is_some_and(|(_, item)| is_available(item))
    }

    /// Index of the current item, unless the user cannot act on it
    /// (see `is_available`).
    fn available_current(&self) -> Option<usize> {
        let current = self.index_of(self.current_item())?;
        self.is_available(current).then_some(current)
    }

    /// The current item, the selected items and the anchor, as indexes of the items.
    fn state(&self) -> ListSelection {
        let selected = selected_indexes(self.values(), self.selection(), self.is_multi_selection());
        ListSelection {
            current: self.index_of(self.current_item()),
            selected: selected.into_iter().collect(),
            anchor: self.index_of(self.anchor.as_ref()),
        }
    }

    /// Does what the user asks for: remembers the anchor and, if the current item
    /// or the selection changes, asks the list to change them and to show
    /// the new current item (`event` is the event that is being handled).
    ///
    /// The items that the user cannot select (see `is_available`) are not added
    /// to the selection. The caller makes sure that the action doesn't make
    /// such an item current.
    fn perform<E>(&mut self, action: SelectionAction, event: &mut Event<'_, E>) {
        let old = self.state();
        let mut new = old.clone();
        new.apply(action, self.is_multi_selection());
        new.selected
            .retain(|index| old.selected.contains(index) || self.is_available(*index));
        self.anchor = new.anchor.and_then(|index| self.value_at(index).cloned());
        if new.current == old.current && new.selected == old.selected {
            return;
        }
        if new.current != old.current {
            let geometry = event.geometry();
            let rect = new
                .current
                .and_then(|index| geometry?.child_rect(self.key_at(index)?));
            if let Some(rect) = rect {
                event.system().scroll_to_rect(rect);
            }
        }
        let value = |index: usize| self.value_at(index).cloned();
        let change = ListChange {
            current: new.current.and_then(value),
            selection: new.selected.iter().copied().filter_map(value).collect(),
        };
        self.change_requested.emit(change);
    }

    /// Returns how many items Page Up and Page Down move by: one less than
    /// the number of the items that are shown at once, so that the item
    /// at the edge stays shown.
    fn page_step(&self, geometry: Option<WidgetGeometry<'_>>) -> usize {
        let index = self.index_of(self.current_item()).unwrap_or(0);
        let item = geometry.and_then(|geometry| geometry.child_size(self.key_at(index)?));
        let item_height = item.map_or(0, |size| size.y().to_i32());
        if item_height <= 0 {
            return 1;
        }
        let shown = usize::try_from(self.page_height() / item_height).unwrap_or(0);
        max(shown.saturating_sub(1), 1)
    }

    /// Makes the item whose text starts with what the user has typed current
    /// and selected, if there is one (see `TypeAhead::search`).
    /// `text` is what has been typed now. Only the items that the user can
    /// make current are searched (see `is_available`).
    fn search<E>(&mut self, text: &str, now: Instant, event: &mut Event<'_, E>) {
        let items = self.items.clone();
        let texts: Vec<Option<&str>> = list_items::<T>(&items)
            .map(|(_, item)| item.common().is_enabled().then_some(item.text()))
            .collect();
        let current = self.index_of(self.current_item());
        let Some(index) = self.type_ahead.search(text, now, &texts, current) else {
            return;
        };
        let action = SelectionAction::Move {
            index,
            modifiers: SelectionModifiers::NONE,
        };
        self.perform(action, event);
    }

    /// Handles a request of an assistive technology for the item with this key.
    fn selection_requested(&mut self, key: &Key, mut event: Event<'_, ItemSelectionRequest>) {
        let Some(index) = self.items.keys().position(|item| item == key) else {
            return;
        };
        if !self.is_available(index) {
            return;
        }
        let action = match *event.data() {
            ItemSelectionRequest::Replace => SelectionAction::Replace { index },
            ItemSelectionRequest::Add => SelectionAction::Add { index },
            ItemSelectionRequest::Remove => SelectionAction::Remove { index },
        };
        self.perform(action, &mut event);
    }
}

impl<T: ItemValue> Build for ListBody<T> {
    /// Returns copies of the items with their keys and sorting keys: they show
    /// whether they are selected and current, and report to the list.
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let state = self.state();
        let indexes: BTreeMap<&Key, usize> = self.items.keys().zip(0..).collect();
        let mut output = BuildOutput::new();
        // In the order in which the items were added, so that the copies
        // get the same auto keys and the same order as the items.
        for (key, item) in self.items.iter_in_insertion_order() {
            let (Some(index), Some(item)) = (indexes.get(key), item.downcast_ref::<ListItem<T>>())
            else {
                bail!("unexpected item of a list: {item:?}");
            };
            let key = key.clone();
            let widget = item
                .clone()
                .with_selected(state.selected.contains(index))
                .with_current(state.current == Some(*index))
                .on_selection_requested(
                    ctx,
                    move |this: &mut Self, event: Event<'_, ItemSelectionRequest>| {
                        this.selection_requested(&key, event);
                        Ok(())
                    },
                );
            output = output.with_child(widget.arc())?;
        }
        Ok(output)
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for ListBody<T> {
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data().clone();
        let current = self.index_of(self.current_item());
        let available_current = self.available_current();
        let Some(command) = key_command(&input) else {
            if is_space_key(&input) {
                return Ok(false);
            }
            let Some(text) = typed_text(&input) else {
                return Ok(false);
            };
            let now = event.system().now();
            self.search(text, now, &mut event);
            return Ok(true);
        };
        match command {
            KeyCommand::Move(key, modifiers) => {
                let motion = match key {
                    MotionKey::Previous => Motion::Previous,
                    MotionKey::Next => Motion::Next,
                    MotionKey::First => Motion::First,
                    MotionKey::Last => Motion::Last,
                    MotionKey::PageUp => Motion::PageUp(self.page_step(event.geometry())),
                    MotionKey::PageDown => Motion::PageDown(self.page_step(event.geometry())),
                };
                let count = self.items.len();
                let target =
                    motion.available_target(current, count, |index| self.is_available(index));
                if let Some(index) = target {
                    self.perform(SelectionAction::Move { index, modifiers }, &mut event);
                }
                Ok(true)
            }
            KeyCommand::SelectCurrent { toggle } => {
                if available_current.is_none() {
                    return Ok(false);
                }
                self.perform(SelectionAction::SelectCurrent { toggle }, &mut event);
                Ok(true)
            }
            KeyCommand::SelectAll => {
                if !self.is_multi_selection() {
                    return Ok(false);
                }
                let count = self.items.len();
                self.perform(SelectionAction::SelectAll { count }, &mut event);
                Ok(true)
            }
            KeyCommand::Activate => {
                let value = available_current.and_then(|index| self.value_at(index));
                let Some(value) = value.cloned() else {
                    return Ok(false);
                };
                self.item_activated.emit(value);
                Ok(true)
            }
        }
    }

    /// Makes the first item that is not disabled current when the Tab key gives
    /// the focus to a list without a current item, so that the user sees
    /// where the focus is.
    fn focus_event(&mut self, mut event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        if *event.data() != FocusEvent::In(FocusReason::Keyboard) {
            return Ok(());
        }
        let first = (0..self.items.len()).find(|index| self.is_available(*index));
        if let Some(index) = first {
            self.perform(SelectionAction::MakeCurrent { index }, &mut event);
        }
        Ok(())
    }

    /// The current item: it has the `:focus` pseudo-class while the list
    /// has the focus, and assistive technologies see the focus on it.
    ///
    /// A disabled item is not a delegate: it wouldn't receive the keys,
    /// so the list keeps the focus itself.
    fn key_event_delegate(&self) -> Option<KeyPath> {
        let key = self.key_at(self.available_current()?)?;
        Some(KeyPath::root().child(key))
    }
}

impl<T: ItemValue> WidgetWithMouseEvents for ListBody<T> {
    /// Handles the left mouse button: a press selects the item under the pointer
    /// (see `ListView`). The presses and the releases of this button are consumed,
    /// so the list grabs the mouse while the button is held down.
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data().clone();
        if input.button() != MouseButton::Left {
            return Ok(false);
        }
        self.is_dragging = false;
        if input.state() != ElementState::Pressed {
            return Ok(true);
        }
        let Some(modifiers) = selection_modifiers(input.modifiers().into()) else {
            return Ok(true);
        };
        let index = event
            .geometry()
            .and_then(|geometry| item_at(geometry, self.items.keys(), input.pos().y(), false));
        let Some(index) = index else {
            self.perform(SelectionAction::PressOutside { modifiers }, &mut event);
            return Ok(true);
        };
        if !self.is_available(index) {
            return Ok(true);
        }
        self.perform(SelectionAction::Press { index, modifiers }, &mut event);
        self.is_dragging = !modifiers.toggle;
        if input.num_clicks() == 2 && modifiers.is_empty() {
            if let Some(value) = self.value_at(index).cloned() {
                self.item_activated.emit(value);
            }
        }
        Ok(true)
    }

    /// Selects the items up to the pointer while the button is held down.
    /// Nothing changes while the pointer is over a disabled item.
    fn mouse_move(&mut self, mut event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        if !self.is_dragging {
            return Ok(false);
        }
        let pos: Point = event.data().pos();
        let index = event
            .geometry()
            .and_then(|geometry| item_at(geometry, self.items.keys(), pos.y(), true));
        if let Some(index) = index {
            if Some(index) != self.index_of(self.current_item()) && self.is_available(index) {
                self.perform(SelectionAction::Drag { index }, &mut event);
            }
        }
        Ok(true)
    }

    fn mouse_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.is_dragging = false;
        Ok(())
    }
}

impl<T: ItemValue> WidgetWithAccessibility for ListBody<T> {
    /// Returns a node with the role of a list box. The nodes of the items
    /// are its children.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::ListBox);
        node.set_orientation(accesskit::Orientation::Vertical);
        if self.is_multi_selection() {
            node.set_multiselectable();
        }
        Ok(Some(node.into()))
    }

    /// Returns an error: the list has no actions. The items are selected
    /// with the actions of their own nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        bail!("unsupported action of a list: {:?}", event.data().action);
    }
}
