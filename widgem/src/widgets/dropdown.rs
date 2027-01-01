use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::Event,
        input::{
            KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent, MouseMoveEvent,
            WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        key,
        menu::MenuItem,
        property::ObservableProperty,
        style::{Style, WidgetWithItemStyle, WidgetWithStyle},
        types::{LpxSuffix, Point, Rect},
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetCommon},
        widgets::{
            DropdownItem, Image, ItemValue, Menu, PopupPositionRequest, Text,
            press::is_space_key,
            type_ahead::{TypeAhead, typed_text},
        },
    },
    anyhow::bail,
    cosmic_text::Wrap,
    derive_more::Debug,
    std::time::{Duration, Instant},
    tiny_skia::Color,
    winit::{
        event::{ElementState, MouseButton},
        keyboard::{Key, NamedKey},
    },
};

#[cfg(test)]
mod tests;

/// Where the popup of a `Dropdown` is opened, in physical pixels on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopupOrigin {
    /// Over the dropdown, which has this rect: the current item is over it
    /// (see `PopupPositionRequest::OverRect`).
    OverDropdown(Rect),
    /// With the top left corner at this point: it's not known where the dropdown is.
    AtPoint(Point),
}

/// A press of the mouse button on a dropdown doesn't open the popup if the popup
/// has been closed less than this time ago while the mouse pointer was over
/// the dropdown. This guard fixes the following scenario:
/// 1. The user opened the popup.
/// 2. The user clicked on the dropdown.
/// 3. Popup closed because it lost focus.
/// 4. The click is delivered to the dropdown.
///
/// It would open a popup again, but the guard prevents it.
const REOPEN_GUARD: Duration = Duration::from_millis(150);

/// The class of the window of the popup of a `Dropdown`.
const POPUP_CLASS: &str = "dropdown_popup";

/// A dropdown list (also known as a combo box): shows one of its items
/// and lets the user choose another one from a popup. The text cannot be edited.
///
/// Each item is a `DropdownItem`: it has a value and a text (see `with_item`
/// and `with_items`).
/// `value` is always bound to the widget that builds the dropdown (see `Bind`):
///
/// ```ignore
/// Dropdown::new(ctx, bind!(self.color))
///     .with_item(DropdownItem::new(0xFF0000, "Red"))?
///     .with_item(DropdownItem::new(0x00FF00, "Green"))?
///     .arc()
/// ```
///
/// The items are ordered like the children of a widget (see `Children`):
/// in the order in which they are added, unless sorting keys are used
/// (see `Widget::with_sorting_key`). An item is identified by its key
/// (see `Widget::with_key`); an item without a key has an auto key (see `Key`).
///
/// The user cannot choose an explicitly disabled item (see `Widget::with_enabled`):
/// the keys and the typed text skip it, in the dropdown and in the popup.
/// It can still be the current item if the bound value is its value.
///
/// The current item is the first item that has `value`. When the user chooses
/// another item, the dropdown requests the change of the value
/// (see `ObservableProperty`), and the widget that builds it is built again
/// with the new value.
///
/// Builds a copy of the current item that only displays its text (key `current`;
/// it's an item with an empty text if no item has `value`; see `DropdownItem`)
/// and an `Image` with an arrow, which is chosen by the stylesheet
/// (`Dropdown > Image { content: url('dropdown_arrow.svg') }`), normally by the theme.
/// The dropdown is as wide as its widest item needs, so it doesn't change its size
/// when another item is chosen.
///
/// The popup is a `Menu` with copies of the items, which have the same keys
/// and sorting keys: a window without decorations
/// that covers the dropdown so that the current item is over it
/// (see `PopupPositionRequest::OverRect`). Its window has the `dropdown_popup` class.
/// The current item is the current item of the menu when it opens.
/// Choosing an item of the menu (with a click, or with the Enter or the Space key)
/// chooses the item of the dropdown and closes the popup. The popup is also closed
/// without choosing anything with the Escape key and when its window becomes inactive
/// (e.g. the user clicks elsewhere). While the popup is open, the dropdown has
/// the `:active` pseudo-class. A dropdown without items doesn't open the popup.
///
/// Mouse:
/// - Pressing the left mouse button on the dropdown opens the popup. The user can
///   keep the button down, move the pointer to an item and release the button
///   to choose it (see `Window::with_mouse_popup`), or release the button
///   and click an item.
/// - Pressing the dropdown while the popup is open closes the popup.
/// - The mouse wheel doesn't change the value.
///
/// Keyboard, while the dropdown has the keyboard focus and the popup is closed:
/// - Space, F4, Alt+Down and Alt+Up open the popup.
/// - Up and Page Up choose the previous item, Down and Page Down choose the next one.
///   They don't go past the first and the last item that can be chosen.
///   On macOS these keys open
///   the popup instead, like the native widget.
/// - Home and End choose the first and the last item that can be chosen.
/// - Typing text chooses the item whose text starts with the typed text,
///   ignoring the case. The search starts from the item after the current one
///   and continues from the first item after the last one. Typing more text
///   without a pause narrows the search; typing the same character repeatedly
///   goes through the items that start with it. A pause of a second starts
///   a new search.
/// - The Enter key does nothing.
///
/// While the popup is open, its window has the keyboard focus (see `Menu`):
/// the Up and Down keys move through the items, typing text works as above,
/// and the Escape key closes the popup.
///
/// The dropdown consumes all mouse button events and mouse movements over it.
///
/// Assistive technologies see it as a combo box with the text of the current item
/// as its value. They know whether the popup is open, and can open and close it.
/// Use `WidgetWithAccessibility::with_labelled_by` to give it a label.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
#[custom_update(Self::update_fields)]
pub struct Dropdown<T: ItemValue> {
    /// The value of the current item.
    #[property(required)]
    value: ObservableProperty<T>,
    /// The items (each of them is a `DropdownItem<T>`) with their keys.
    items: Children,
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
    /// Whether the popup is open.
    #[pseudoclass(active)]
    is_active: bool,
    /// Where the popup was opened, while it's open.
    popup: Option<PopupOrigin>,
    /// When the popup was closed last because its window had asked for it
    /// (the user has dismissed it or its window has become inactive)
    /// while the mouse pointer could be over the dropdown.
    closed_at: Option<Instant>,
    /// What the user is typing to choose an item.
    type_ahead: TypeAhead,
    #[debug(skip)]
    common: WidgetCommon,
}

/// The key of the copy of the current item that the dropdown shows.
const CURRENT_KEY: &str = "current";

/// Returns the items of a dropdown with their keys, in the order in which
/// they are shown.
fn dropdown_items<T: ItemValue>(
    items: &Children,
) -> impl Iterator<Item = (&key::Key, &DropdownItem<T>)> {
    // The dropdown only has items of this type.
    items
        .iter()
        .filter_map(|(key, item)| Some((key, item.downcast_ref::<DropdownItem<T>>()?)))
}

/// Whether the user can choose the item: it's not explicitly disabled.
fn is_available(item: &WidgetArc) -> bool {
    item.common().is_enabled()
}

/// What a key asks a dropdown to do while its popup is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    /// Open the popup.
    Open,
    /// Choose the item before the current one.
    Previous,
    /// Choose the item after the current one.
    Next,
    /// Choose the first item.
    First,
    /// Choose the last item.
    Last,
}

/// Returns what a keyboard event asks a dropdown to do while its popup is closed,
/// if anything. Only presses of keys ask for something, and only while
/// Ctrl and Super are not held down.
///
/// `is_macos` selects the behavior of the keys that move through the items:
/// on macOS they open the popup, like they do for the native widget.
fn closed_key_action(input: &KeyboardInput, is_macos: bool) -> Option<KeyAction> {
    if !input.is_pressed() {
        return None;
    }
    let modifiers = input.modifiers;
    if modifiers.control_key() || modifiers.super_key() {
        return None;
    }
    if is_space_key(input) {
        return Some(KeyAction::Open);
    }
    let Key::Named(key) = &input.logical_key else {
        return None;
    };
    let opens_instead = modifiers.alt_key() || is_macos;
    match key {
        NamedKey::F4 => {
            if modifiers.is_empty() {
                Some(KeyAction::Open)
            } else {
                None
            }
        }
        NamedKey::ArrowUp | NamedKey::PageUp => {
            if opens_instead {
                Some(KeyAction::Open)
            } else {
                Some(KeyAction::Previous)
            }
        }
        NamedKey::ArrowDown | NamedKey::PageDown => {
            if opens_instead {
                Some(KeyAction::Open)
            } else {
                Some(KeyAction::Next)
            }
        }
        NamedKey::Home => Some(KeyAction::First),
        NamedKey::End => Some(KeyAction::Last),
        _ => None,
    }
}

impl<T: ItemValue> Dropdown<T> {
    /// Adds an item with the key of `item`, or with the next auto key
    /// if it has no key (see `Widget::with_key`). The item goes after the items
    /// that the dropdown already has, unless sorting keys are used
    /// (see `Widget::with_sorting_key`).
    /// Returns an error if an item with this key already exists.
    pub fn with_item(mut self, item: DropdownItem<T>) -> anyhow::Result<Self> {
        self.items.add(item.arc())?;
        Ok(self)
    }

    /// Adds items: each of them is added like `with_item` does, in the order
    /// of the iterator.
    /// Returns an error if an item with the key of one of them already exists.
    pub fn with_items(
        mut self,
        items: impl IntoIterator<Item = DropdownItem<T>>,
    ) -> anyhow::Result<Self> {
        for item in items {
            self.items.add(item.arc())?;
        }
        Ok(self)
    }

    /// Implementation of `Widget::update`. Whether the popup is open
    /// and the typed text are kept.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            value,
            items,
            mouse_events,
            key_events,
            style,
            accessibility,
            is_active: _,
            popup: _,
            closed_at: _,
            type_ahead: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.value.update(value);
        flags |= self.items.update(items);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// The items, in the order in which they are shown.
    pub fn items(&self) -> impl Iterator<Item = &DropdownItem<T>> {
        dropdown_items(&self.items).map(|(_, item)| item)
    }

    /// Index of the current item among `items`: the first item that has `value`,
    /// if there is one.
    pub fn current_index(&self) -> Option<usize> {
        self.items().position(|item| item.value() == self.value())
    }

    /// The current item with its key.
    fn current(&self) -> Option<(&key::Key, &DropdownItem<T>)> {
        dropdown_items(&self.items).find(|(_, item)| item.value() == self.value())
    }

    /// Text of the current item. It's empty if no item has `value`.
    pub fn current_text(&self) -> &str {
        self.current().map_or("", |(_, item)| item.text())
    }

    /// Whether the popup is open.
    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Whether there is an item with this index that the user can choose
    /// (see `is_available`).
    fn is_available(&self, index: usize) -> bool {
        self.items
            .iter()
            .nth(index)
            .is_some_and(|(_, item)| is_available(item))
    }

    /// Chooses the item on behalf of the user: requests the change of the value
    /// (see `ObservableProperty::set_or_emit`).
    fn choose(&mut self, item: Option<&DropdownItem<T>>) {
        if let Some(item) = item {
            self.value.set_or_emit(item.value().clone());
        }
    }

    /// Chooses the item with this index (see `choose`). Nothing is done
    /// if there is no such item.
    fn choose_index(&mut self, index: usize) {
        let items = self.items.clone();
        self.choose(dropdown_items(&items).nth(index).map(|(_, item)| item));
    }

    /// Chooses the item with this key (see `choose`). Nothing is done
    /// if there is no such item.
    fn choose_key(&mut self, key: &key::Key) {
        let items = self.items.clone();
        self.choose(items.get(key).and_then(|item| item.downcast_ref()));
    }

    /// Chooses the closest item after the current one (or before it, if `forward`
    /// is `false`) that the user can choose. The current item stays if there is
    /// no such item. Without a current item, the items after it are all items,
    /// and there are no items before it.
    fn choose_adjacent(&mut self, forward: bool) {
        let current = self.current_index();
        let target = if forward {
            let start = current.map_or(0, |index| index + 1);
            (start..self.items.len()).find(|index| self.is_available(*index))
        } else {
            let end = current.unwrap_or(0);
            (0..end).rev().find(|index| self.is_available(*index))
        };
        if let Some(target) = target {
            self.choose_index(target);
        }
    }

    /// Chooses the first item that the user can choose, or the last one
    /// if `first` is `false`.
    fn choose_end(&mut self, first: bool) {
        let mut indexes = (0..self.items.len()).filter(|index| self.is_available(*index));
        let target = if first {
            indexes.next()
        } else {
            indexes.next_back()
        };
        if let Some(target) = target {
            self.choose_index(target);
        }
    }

    /// Chooses the item whose text starts with what the user has typed,
    /// if there is one (see `TypeAhead::search`). `text` is what has been typed now.
    /// Only the items that the user can choose are searched.
    fn search(&mut self, text: &str, now: Instant) {
        let items = self.items.clone();
        let texts: Vec<Option<&str>> = dropdown_items::<T>(&items)
            .map(|(_, item)| item.common().is_enabled().then_some(item.text()))
            .collect();
        let current = self.current_index();
        let found = self.type_ahead.search(text, now, &texts, current);
        if let Some(index) = found {
            self.choose_index(index);
        }
    }

    /// Opens the popup over the dropdown, so that the current item is over it.
    /// If it's not known where the dropdown is on the desktop, the popup is opened
    /// at the mouse pointer. Nothing is done if the popup is open or if there are
    /// no items.
    ///
    /// `event` is the event that the dropdown is handling.
    fn open<E>(&mut self, event: &mut Event<'_, E>) {
        if self.is_open() || self.items.is_empty() {
            return;
        }
        let rect = match (event.pos_on_desktop(), event.geometry()) {
            (Some(pos), Some(geometry)) => Some(Rect::from_pos_size(pos, geometry.size())),
            _ => None,
        };
        let origin = match rect {
            Some(rect) => PopupOrigin::OverDropdown(rect),
            None => {
                // The OS may not tell where the window is.
                let cursor = event.system().cursor_pos_on_desktop();
                PopupOrigin::AtPoint(cursor.unwrap_or_default())
            }
        };
        self.popup = Some(origin);
        self.is_active = true;
    }

    /// Closes the popup, if it's open.
    fn close(&mut self) {
        self.popup = None;
        self.is_active = false;
    }

    /// Closes the popup when its window asks for it: the user has dismissed it,
    /// or its window has become inactive.
    ///
    /// The window becomes inactive when the user presses a mouse button elsewhere.
    /// If the mouse pointer is over the dropdown (or it's not known where it is),
    /// the dropdown is about to receive that press, and it must not open the popup again
    /// (see `REOPEN_GUARD`).
    fn popup_close_requested(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if !self.is_open() {
            return Ok(());
        }
        let cursor = event.system().cursor_pos_on_desktop();
        let rect_on_desktop = match self.popup {
            Some(PopupOrigin::OverDropdown(rect)) => Some(rect),
            Some(PopupOrigin::AtPoint(_)) | None => None,
        };
        let can_be_pressed = match (rect_on_desktop, cursor) {
            (Some(rect), Some(cursor)) => rect.contains(cursor),
            _ => true,
        };
        self.close();
        self.closed_at = if can_be_pressed {
            Some(event.system().now())
        } else {
            None
        };
        Ok(())
    }
}

impl<T: ItemValue> Build for Dropdown<T> {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The texts of all items, one in a line: it's as wide as the widest of them.
        // It's in the place of the text of the current item, but it's not visible
        // and it has no height.
        let lines: Vec<String> = self
            .items()
            .map(|item| item.text().replace('\n', " "))
            .collect();
        let sizer = Text::new()
            .with_text(lines.join("\n"))
            .with_wrap(Wrap::None)
            .with_accessibility_enabled(false)
            .with_color(Color::TRANSPARENT)
            .with_height(0.lpx())
            .with_grid_row(1)
            .with_grid_column(1);
        // A copy of the current item that only displays its text: the dropdown
        // handles the events and reports the text itself. It's shown as the rest
        // of the dropdown even if the item cannot be chosen.
        let current = self.current();
        let shown = match current {
            Some((_, item)) => item.clone(),
            None => DropdownItem::new(self.value().clone(), ""),
        };
        let mut shown = shown
            .with_in_popup(false)
            .with_enabled(true)
            .with_key(CURRENT_KEY)
            .with_grid_row(1)
            .with_grid_column(1);
        shown.common_mut().set_sorting_key(None);
        // The image is specified by the stylesheet.
        let arrow = Image::from_style().with_grid_row(1).with_grid_column(2);
        let mut output = BuildOutput::new().with_child(arrow.with_key("arrow").arc())?;
        if let Some(origin) = self.popup {
            // The item that is over the dropdown when the popup opens.
            let key_over_dropdown = match current {
                Some((key, _)) => Some(key),
                None => self.items.keys().next(),
            };
            let item_ref = ctx.new_dyn_ref();
            let position = match origin {
                PopupOrigin::OverDropdown(rect) => PopupPositionRequest::OverRect {
                    rect,
                    item: item_ref,
                },
                PopupOrigin::AtPoint(point) => PopupPositionRequest::AtPoint(point),
            };
            let mut menu = Menu::new(Point::default())
                .with_position(position)
                .with_window_class(POPUP_CLASS)
                .on_close_requested(ctx, Self::popup_close_requested);
            if let Some((key, _)) = current {
                menu = menu.with_initial_current(key);
            }
            // In the order in which the items were added, so that the copies
            // get the same auto keys and the same order as the items.
            for (key, item) in self.items.iter_in_insertion_order() {
                let Some(item) = item.downcast_ref::<DropdownItem<T>>() else {
                    bail!("unexpected item of a dropdown: {item:?}");
                };
                let mut item = item.clone().with_in_popup(true);
                if Some(key) == key_over_dropdown {
                    item = item.with_dyn_ref(item_ref);
                }
                let key = key.clone();
                let item = item.on_triggered(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                    this.choose_key(&key);
                    this.close();
                    Ok(())
                });
                menu = menu.with_item(item.arc())?;
            }
            output = output.with_child(menu.with_key("popup").arc())?;
        }
        output
            .with_child(sizer.with_key("sizer").arc())?
            .with_child(shown.arc())
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for Dropdown<T> {
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if self.is_open() {
            // The window of the popup receives the keys. If it doesn't have the focus,
            // the popup can still be closed.
            let input = event.data();
            if input.is_pressed() && input.logical_key == Key::Named(NamedKey::Escape) {
                self.close();
                return Ok(true);
            }
            return Ok(false);
        }
        let is_macos = cfg!(target_os = "macos");
        if let Some(action) = closed_key_action(event.data(), is_macos) {
            match action {
                KeyAction::Open => {
                    // Holding the key down doesn't open the popup again after it's closed.
                    if !event.data().is_repeat {
                        self.open(&mut event);
                    }
                }
                KeyAction::Previous => self.choose_adjacent(false),
                KeyAction::Next => self.choose_adjacent(true),
                KeyAction::First => self.choose_end(true),
                KeyAction::Last => self.choose_end(false),
            }
            return Ok(true);
        }
        let now = event.system().now();
        let Some(text) = typed_text(event.data()) else {
            return Ok(false);
        };
        self.search(text, now);
        Ok(true)
    }
}

impl<T: ItemValue> WidgetWithMouseEvents for Dropdown<T> {
    /// A press of the left mouse button opens the popup, or closes it if it's open.
    /// Nothing is done if the popup has just been closed while the pointer was over
    /// the dropdown: this press has done it by making the window of the popup inactive.
    ///
    /// The release of the button does nothing: if the pointer has been dragged
    /// to an item of the popup, the window of the popup receives the release
    /// (see `Window::with_mouse_popup`).
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        let is_left_press =
            input.button() == MouseButton::Left && input.state() == ElementState::Pressed;
        if !is_left_press {
            return Ok(true);
        }
        if self.is_open() {
            self.close();
            return Ok(true);
        }
        let now = event.system().now();
        let closed_at = self.closed_at.take();
        let is_just_closed =
            closed_at.is_some_and(|at| now.saturating_duration_since(at) <= REOPEN_GUARD);
        if !is_just_closed {
            self.open(&mut event);
        }
        Ok(true)
    }

    fn mouse_move(&mut self, _event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        Ok(true)
    }
}

impl<T: ItemValue> WidgetWithAccessibility for Dropdown<T> {
    /// Returns a node with the role of a combo box, the text of the current item
    /// as its value and whether the popup is open.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::ComboBox);
        node.set_value(self.current_text());
        node.set_has_popup(accesskit::HasPopup::Menu);
        node.set_expanded(self.is_open());
        node.add_action(accesskit::Action::Click);
        node.add_action(accesskit::Action::Expand);
        node.add_action(accesskit::Action::Collapse);
        Ok(Some(node.into()))
    }

    /// Opens the popup when `Expand` is requested, closes it when `Collapse`
    /// is requested, and does the one that applies when a click is requested.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, mut event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        let opens = match request.action {
            accesskit::Action::Click => !self.is_open(),
            accesskit::Action::Expand => true,
            accesskit::Action::Collapse => false,
            action => bail!("unsupported action of a dropdown: {action:?}"),
        };
        if let Some(data) = &request.data {
            bail!("unexpected data of {:?}: {data:?}", request.action);
        }
        if opens {
            self.open(&mut event);
        } else {
            self.close();
        }
        Ok(())
    }
}
