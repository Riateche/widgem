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
            KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent, MouseMoveEvent,
            WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        menu::MenuItem,
        property::{ObservableProperty, Property},
        style::{Style, WidgetWithItemStyle, WidgetWithStyle},
        types::{LpxSuffix, Point, Rect},
        widget::{Build, Widget, WidgetCommon},
        widgets::{
            Image, Menu, MenuAction, PopupPositionRequest, Text,
            press::is_space_key,
            type_ahead::{TypeAhead, typed_text},
        },
    },
    anyhow::bail,
    cosmic_text::Wrap,
    derive_more::Debug,
    std::{
        fmt,
        time::{Duration, Instant},
    },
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

/// A value that an item of a `Dropdown` can have. It's implemented for every type
/// that has the required traits.
pub trait DropdownValue: Clone + PartialEq + fmt::Debug + Send + Sync + 'static {}

impl<T: Clone + PartialEq + fmt::Debug + Send + Sync + 'static> DropdownValue for T {}

/// A dropdown list (also known as a combo box): shows one of its items
/// and lets the user choose another one from a popup. The text cannot be edited.
///
/// Each item has a value and a text. The items are not widgets. They are shown
/// in the order in which they are added (see `with_item` and `with_items`).
/// `value` is always bound to the widget that builds the dropdown (see `Bind`):
///
/// ```ignore
/// Dropdown::new(ctx, bind!(self.color))
///     .with_item(0xFF0000, "Red")
///     .with_item(0x00FF00, "Green")
///     .arc()
/// ```
///
/// The current item is the first item that has `value`. When the user chooses
/// another item, the dropdown requests the change of the value
/// (see `ObservableProperty`), and the widget that builds it is built again
/// with the new value.
///
/// Builds a `Text` with the text of the current item (it's empty if no item
/// has `value`) and an `Image` with an arrow, which is chosen by the stylesheet
/// (`Dropdown > Image { content: url('dropdown_arrow.svg') }`), normally by the theme.
/// The dropdown is as wide as its widest item needs, so it doesn't change its size
/// when another item is chosen.
///
/// The popup is a `Menu` with the texts of the items: a window without decorations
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
///   They don't go past the first and the last item. On macOS these keys open
///   the popup instead, like the native widget.
/// - Home and End choose the first and the last item.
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
pub struct Dropdown<T: DropdownValue> {
    /// The value of the current item.
    #[property(required)]
    value: ObservableProperty<T>,
    /// The values and the texts of the items, in the order in which they are shown.
    #[property(skip_builder)]
    items: Property<Vec<(T, String)>>,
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

impl<T: DropdownValue> Dropdown<T> {
    /// Adds an item after the items that the dropdown already has.
    /// `value` is what the bound value becomes when the user chooses the item,
    /// and `text` is what the item displays.
    pub fn with_item(self, value: T, text: impl Into<String>) -> Self {
        self.with_items([(value, text)])
    }

    /// Adds items after the items that the dropdown already has, in the order
    /// of the iterator. See `with_item`.
    pub fn with_items<S: Into<String>>(mut self, items: impl IntoIterator<Item = (T, S)>) -> Self {
        let mut all = self.items.get().clone();
        all.extend(items.into_iter().map(|(value, text)| (value, text.into())));
        self.items.specify(all);
        self
    }

    /// Index of the current item: the first item that has `value`, if there is one.
    pub fn current_index(&self) -> Option<usize> {
        self.items()
            .iter()
            .position(|(value, _)| value == self.value())
    }

    /// Text of the current item. It's empty if no item has `value`.
    pub fn current_text(&self) -> &str {
        match self.current_index() {
            Some(index) => &self.items()[index].1,
            None => "",
        }
    }

    /// Whether the popup is open.
    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Chooses the item with this index on behalf of the user: requests the change
    /// of the value (see `ObservableProperty::set_or_emit`). Nothing is done
    /// if there is no such item.
    fn choose(&mut self, index: usize) {
        let Some((value, _)) = self.items().get(index) else {
            return;
        };
        let value = value.clone();
        self.value.set_or_emit(value);
    }

    /// Chooses the item after the current one (or before it, if `forward` is `false`).
    /// The current item stays if it's the last one (the first one).
    /// Without a current item, the next item is the first one, and there is
    /// no previous item.
    fn choose_adjacent(&mut self, forward: bool) {
        let target = match self.current_index() {
            Some(index) => {
                if forward {
                    Some(index + 1)
                } else {
                    index.checked_sub(1)
                }
            }
            None => {
                if forward {
                    Some(0)
                } else {
                    None
                }
            }
        };
        if let Some(target) = target {
            self.choose(target);
        }
    }

    /// Chooses the item whose text starts with what the user has typed,
    /// if there is one (see `TypeAhead::search`). `text` is what has been typed now.
    fn search(&mut self, text: &str, now: Instant) {
        let texts: Vec<Option<&str>> = self
            .items
            .get()
            .iter()
            .map(|(_, text)| Some(text.as_str()))
            .collect();
        let current = self.current_index();
        let found = self.type_ahead.search(text, now, &texts, current);
        if let Some(index) = found {
            self.choose(index);
        }
    }

    /// Opens the popup over the dropdown, so that the current item is over it.
    /// If it's not known where the dropdown is on the desktop, the popup is opened
    /// at the mouse pointer. Nothing is done if the popup is open or if there are
    /// no items.
    ///
    /// `event` is the event that the dropdown is handling.
    fn open<E>(&mut self, event: &mut Event<'_, E>) {
        if self.is_open() || self.items().is_empty() {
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

impl<T: DropdownValue> Build for Dropdown<T> {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The texts of all items, one in a line: it's as wide as the widest of them.
        // It's in the place of the text of the current item, but it's not visible
        // and it has no height.
        let lines: Vec<String> = self
            .items()
            .iter()
            .map(|(_, text)| text.replace('\n', " "))
            .collect();
        let sizer = Text::new()
            .with_text(lines.join("\n"))
            .with_wrap(Wrap::None)
            .with_accessibility_enabled(false)
            .with_color(Color::TRANSPARENT)
            .with_height(0.lpx())
            .with_grid_row(1)
            .with_grid_column(1);
        // The dropdown reports the text itself.
        let text = Text::new()
            .with_text(self.current_text())
            .with_multiline(false)
            .with_wrap(Wrap::None)
            .with_accessibility_enabled(false)
            .with_grid_row(1)
            .with_grid_column(1);
        // The image is specified by the stylesheet.
        let arrow = Image::from_style().with_grid_row(1).with_grid_column(2);
        let mut output = BuildOutput::new()
            .with_child("sizer", sizer.arc())?
            .with_child("text", text.arc())?
            .with_child("arrow", arrow.arc())?;
        if let Some(origin) = self.popup {
            // The item that is over the dropdown when the popup opens.
            let item_over_dropdown = self.current_index().unwrap_or(0);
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
            if let Some(index) = self.current_index() {
                menu = menu.with_initial_current(index);
            }
            for (index, (_, text)) in self.items().iter().enumerate() {
                let mut action = MenuAction::new(text.as_str());
                if index == item_over_dropdown {
                    action = action.with_dyn_ref(item_ref);
                }
                let action = action.on_triggered(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                    this.choose(index);
                    this.close();
                    Ok(())
                });
                menu = menu.with_item(index, action.arc())?;
            }
            output = output.with_child("popup", menu.arc())?;
        }
        Ok(output)
    }
}

impl<T: DropdownValue> WidgetWithKeyEvents for Dropdown<T> {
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
                KeyAction::First => self.choose(0),
                KeyAction::Last => {
                    if let Some(last) = self.items().len().checked_sub(1) {
                        self.choose(last);
                    }
                }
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

impl<T: DropdownValue> WidgetWithMouseEvents for Dropdown<T> {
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

impl<T: DropdownValue> WidgetWithAccessibility for Dropdown<T> {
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
