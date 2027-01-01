use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::{Event, EventEmitter},
        input::{
            FocusEvent, KeyEvents, KeyboardInput, MouseEvents, MouseInputEvent, MouseLeaveEvent,
            MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        key::Key,
        menu::{MenuItemEvents, MenuKey},
        property::Property,
        style::{Style, WidgetWithStyle},
        types::Point,
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetCommon},
        widgets::{
            PopupPositionRequest, ScrollArea, ScrollBarPolicy, Window, X11WindowType,
            press::is_space_key,
            type_ahead::{TypeAhead, typed_text},
        },
    },
    anyhow::bail,
    derive_more::Debug,
    std::{borrow::Cow, time::Instant},
    winit::event::MouseButton,
};

#[cfg(test)]
mod tests;

/// A popup window with a column of items that the user chooses from.
///
/// Any widget can be an item (see `with_item`). `MenuAction` is an item with a text.
/// An item is identified by its key (see `Widget::with_key`); an item without a key
/// has an auto key (see `Key`), so such items are shown in the order in which
/// they are added.
/// A widget that implements `MenuItem` tells the menu what the user does with it;
/// other widgets are only displayed.
///
/// One of the items can be current: it has the `:current` pseudo-class
/// and the keyboard focus. No item is current when the menu opens, unless one is chosen
/// with `with_initial_current`. An item becomes
/// current when the mouse pointer moves over it or an assistive technology gives it
/// the focus (if it implements `MenuItem`), and when the user moves to it
/// with the Up and Down keys or with Tab and Shift+Tab.
/// These keys don't go past the first and the last item. Explicitly disabled items
/// are skipped. No item is current after the pointer leaves the menu.
///
/// Typing text makes the item whose text starts with the typed text current,
/// ignoring the case (see `MenuItem::search_text`). The search starts from the item
/// after the current one and continues from the first item after the last one.
/// Typing more text without a pause narrows the search; typing the same character
/// repeatedly goes through the items that start with it. A pause of a second starts
/// a new search.
///
/// When an item is triggered (see `MenuItem::on_triggered`), the handlers
/// that were registered for the item are called, then the menu emits
/// `item_triggered` with the key of the item and `close_requested`.
/// `close_requested` is also emitted when the Escape key is pressed, when the window
/// of the menu becomes inactive (e.g. the user clicks elsewhere) and when the OS
/// asks to close it.
///
/// Like a `Window`, the menu doesn't close itself: the widget that builds it
/// must handle `close_requested` and stop building it.
///
/// The menu is a window without decorations that stays above other windows.
/// `position` is where it is on the desktop, in physical pixels: `new` takes
/// the position of its top left corner (see `Event::pos_on_desktop`
/// and `System::cursor_pos_on_desktop`), and `with_position` can also place it
/// next to a rect or over it (see `PopupPositionRequest`).
/// The window has the `menu` class. The items are in a `ScrollArea`.
///
/// The user can press a mouse button on a widget in another window that opens
/// the menu, move the pointer to an item and release the button there to choose it
/// (see `Window::with_mouse_popup`).
///
/// Assistive technologies see a menu that contains what its items report.
#[derive(Debug, Clone, Widget)]
#[custom_update(Self::update_fields)]
#[skip(new)]
pub struct Menu {
    /// Where the menu is on the desktop, in physical pixels.
    #[property(required, copy)]
    position: Property<PopupPositionRequest>,
    /// Key of the item that is current when the menu opens, if any.
    #[property(skip_builder)]
    initial_current: Property<Option<Key>>,
    /// The class that the window of the menu has in addition to `menu`, if any.
    #[property(skip_builder)]
    window_class: Property<Option<String>>,
    items: Children,
    /// Emitted with the key of an item when the item is triggered.
    #[debug(skip)]
    item_triggered: EventEmitter<Key>,
    /// Emitted when the menu should be closed: an item has been triggered
    /// or the user has dismissed the menu.
    #[debug(skip)]
    close_requested: EventEmitter<()>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Menu {
    /// Creates a menu without items that is shown with its top left corner
    /// at `position` on the desktop.
    pub fn new(position: Point) -> Self {
        Self {
            position: Property::specified(position.into()),
            initial_current: Property::unspecified(None),
            window_class: Property::unspecified(None),
            items: Children::new(),
            item_triggered: EventEmitter::new(),
            close_requested: EventEmitter::new(),
            common: WidgetCommon::default(),
        }
    }

    /// Sets where the menu is on the desktop, replacing the position given to `new`.
    /// The menu is not moved when the position changes after it's shown
    /// (see `Window::with_initial_position`).
    pub fn with_position(mut self, position: impl Into<PopupPositionRequest>) -> Self {
        self.position.specify(position.into());
        self
    }

    /// Sets the item that is current when the menu opens: it has the keyboard focus,
    /// and the Up and Down keys move from it. It only has an effect when the menu
    /// is built for the first time, and only if the user can move to this item.
    pub fn with_initial_current(mut self, key: impl Into<Key>) -> Self {
        self.initial_current.specify(Some(key.into()));
        self
    }

    /// Adds a class to the window of the menu, so that a stylesheet can tell this menu
    /// from the others.
    pub fn with_window_class(mut self, class: impl Into<String>) -> Self {
        self.window_class.specify(Some(class.into()));
        self
    }

    /// Adds an item with the key of `item`, or with the next auto key
    /// if it has no key (see `Widget::with_key`). The items are ordered like
    /// the children of a widget (see `Children`): in the order in which
    /// they were added, unless sorting keys are used.
    /// Returns an error if an item with this key already exists.
    pub fn with_item(mut self, item: WidgetArc) -> anyhow::Result<Self> {
        self.items.add(item)?;
        Ok(self)
    }

    /// Implementation of `Widget::update`.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            position,
            initial_current,
            window_class,
            items,
            item_triggered,
            close_requested,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.position.update(position);
        flags |= self.initial_current.update(initial_current);
        flags |= self.window_class.update(window_class);
        flags |= self.items.update(items);
        flags |= self.item_triggered.update(item_triggered);
        flags |= self.close_requested.update(close_requested);
        flags |= self.common.update(common);
        Ok(flags)
    }
}

impl Build for Menu {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let content = MenuContent::new(self.items.clone(), self.initial_current().cloned())
            .on_item_triggered(ctx, Self::forward_item_triggered())
            .on_close_requested(ctx, Self::forward_close_requested());
        let scroll_area = ScrollArea::new(content.arc()).with_x_policy(ScrollBarPolicy::AlwaysOff);
        let mut window = Window::new("Menu")
            .with_class("menu")
            .with_initial_position(self.position())
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top(true)
            .with_x11_window_type(X11WindowType::PopupMenu)
            .with_skip_taskbar(true)
            .with_shadow(false)
            .with_mouse_popup(true)
            .on_close_requested(ctx, Self::forward_close_requested())
            .with_child(scroll_area.with_key("scroll_area").arc())?;
        if let Some(class) = self.window_class() {
            window = window.with_class(Cow::Owned(class.to_owned()));
        }
        Ok(window.arc().into())
    }
}

/// The column of the items of a `Menu`, inside its window. It decides which item
/// is current and passes on what the items ask for.
///
/// It has the keyboard focus while no item is current, or while the current item
/// cannot receive it, so the keys work in both cases.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
#[custom_update(Self::update_fields)]
#[skip(new)]
struct MenuContent {
    items: Children,
    /// Key of the item that the user has made current, or the one that the menu
    /// was created with (see `Menu::with_initial_current`).
    /// See `current` for the one that is in effect.
    current: Option<Key>,
    /// What the user is typing to choose an item.
    type_ahead: TypeAhead,
    /// Emitted with the key of an item when the item is triggered.
    #[debug(skip)]
    item_triggered: EventEmitter<Key>,
    #[debug(skip)]
    close_requested: EventEmitter<()>,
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

/// Whether the user can move to the item: it's not explicitly disabled.
fn is_available(item: &WidgetArc) -> bool {
    item.common().is_enabled()
}

impl MenuContent {
    /// `current` is the key of the item that is current at start, if any.
    fn new(items: Children, current: Option<Key>) -> Self {
        Self {
            items,
            current,
            type_ahead: TypeAhead::default(),
            item_triggered: EventEmitter::new(),
            close_requested: EventEmitter::new(),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
        }
    }

    /// Implementation of `Widget::update`. The current item and the typed text are kept.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            items,
            current: _,
            type_ahead: _,
            item_triggered,
            close_requested,
            mouse_events,
            key_events,
            style,
            accessibility,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.items.update(items);
        flags |= self.item_triggered.update(item_triggered);
        flags |= self.close_requested.update(close_requested);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// Key of the current item: the one that the user has made current,
    /// unless it's not in the menu anymore or it has been disabled.
    fn current(&self) -> Option<&Key> {
        let key = self.current.as_ref()?;
        let item = self.items.get(key)?;
        is_available(item).then_some(key)
    }

    /// Makes the item after the current one (or before it, if `forward` is `false`)
    /// current, skipping the disabled items. The current item stays if it's the last one
    /// (the first one). Without a current item, it's the first item (the last one).
    fn move_current(&mut self, forward: bool) {
        let available = self.items.iter().filter(|(_, item)| is_available(item));
        let keys: Vec<&Key> = available.map(|(key, _)| key).collect();
        let current = self.current();
        let index = current.and_then(|current| keys.iter().position(|key| *key == current));
        let target = match index {
            Some(index) => {
                if forward {
                    keys.get(index + 1)
                } else {
                    index.checked_sub(1).and_then(|index| keys.get(index))
                }
            }
            None => {
                if forward {
                    keys.first()
                } else {
                    keys.last()
                }
            }
        };
        if let Some(key) = target {
            self.current = Some((*key).clone());
        }
    }

    /// Makes the item whose text starts with what the user has typed current,
    /// if there is one (see `TypeAhead::search`). `text` is what has been typed now.
    /// Only the items that the user can move to and that have a text are searched
    /// (see `MenuItem::search_text`).
    fn search(&mut self, text: &str, now: Instant) {
        let texts: Vec<Option<&str>> = self
            .items
            .iter()
            .map(|(_, item)| {
                if is_available(item) {
                    item.as_menu_item()?.search_text()
                } else {
                    None
                }
            })
            .collect();
        let current = self.current();
        let current = current.and_then(|current| self.items.keys().position(|key| key == current));
        let found = self.type_ahead.search(text, now, &texts, current);
        let key = found.and_then(|index| self.items.keys().nth(index).cloned());
        if let Some(key) = key {
            self.current = Some(key);
        }
    }

    /// Does what a key asks the menu to do.
    fn handle_key(&mut self, key: MenuKey) {
        match key {
            MenuKey::PreviousItem => self.move_current(false),
            MenuKey::NextItem => self.move_current(true),
            MenuKey::Close => self.close_requested.emit(()),
        }
    }

    /// Registers the handlers of the menu for the events of the item with this key.
    /// They are called after the handlers that the item already has.
    fn subscribe(ctx: &BuildContext<'_>, key: &Key, events: &mut MenuItemEvents) {
        let triggered_key = key.clone();
        events
            .triggered
            .add_handler(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                this.item_triggered.emit(triggered_key.clone());
                this.close_requested.emit(());
                Ok(())
            });
        let current_key = key.clone();
        events
            .current_requested
            .add_handler(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                this.current = Some(current_key.clone());
                Ok(())
            });
        events
            .previous_item_requested
            .add_handler(ctx, |this: &mut Self, _: Event<'_, ()>| {
                this.handle_key(MenuKey::PreviousItem);
                Ok(())
            });
        events
            .next_item_requested
            .add_handler(ctx, |this: &mut Self, _: Event<'_, ()>| {
                this.handle_key(MenuKey::NextItem);
                Ok(())
            });
        events
            .close_requested
            .add_handler(ctx, |this: &mut Self, _: Event<'_, ()>| {
                this.handle_key(MenuKey::Close);
                Ok(())
            });
        events
            .text_typed
            .add_handler(ctx, |this: &mut Self, mut event: Event<'_, String>| {
                let now = event.system().now();
                this.search(event.data(), now);
                Ok(())
            });
    }
}

impl Build for MenuContent {
    /// Returns copies of the items with their keys: the current one is marked as current,
    /// and the ones that implement `MenuItem` report to the menu.
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let current = self.current();
        let mut output = BuildOutput::new();
        // In the order in which the items were added, so that the copies
        // get the same auto keys and the same order as the items.
        for (key, item) in self.items.iter_in_insertion_order() {
            let mut copy = item.clone_box();
            if let Some(menu_item) = copy.as_menu_item_mut() {
                Self::subscribe(ctx, key, menu_item.as_mut());
            }
            copy.common_mut().set_current(current == Some(key));
            output = output.with_child(copy.into_arc())?;
        }
        Ok(output)
    }
}

impl WidgetWithKeyEvents for MenuContent {
    /// Handles the keys while no item has the keyboard focus: the keys that move
    /// to an item or close the menu, and the keys that type text, except the Space key.
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if let Some(key) = MenuKey::new(event.data()) {
            self.handle_key(key);
            return Ok(true);
        }
        if is_space_key(event.data()) {
            return Ok(false);
        }
        let now = event.system().now();
        let Some(text) = typed_text(event.data()) else {
            return Ok(false);
        };
        self.search(text, now);
        Ok(true)
    }

    /// Asks to close the menu when its window becomes inactive.
    fn focus_event(&mut self, event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        if *event.data() == FocusEvent::WindowFocusChanged(false) {
            self.close_requested.emit(());
        }
        Ok(())
    }
}

impl WidgetWithMouseEvents for MenuContent {
    /// Consumes the presses and the releases of the left mouse button that the items
    /// don't, so the menu grabs the mouse while the button is held down:
    /// the items under the pointer keep receiving the events, and the item
    /// that the button is released over handles the release, wherever the button
    /// was pressed in the menu.
    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        Ok(event.data().button() == MouseButton::Left)
    }

    /// Consumes the event: the items don't, so that `mouse_leave` is called
    /// when the pointer leaves the menu.
    fn mouse_move(&mut self, _event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        Ok(true)
    }

    /// No item is current after the pointer leaves the menu.
    fn mouse_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<()> {
        self.current = None;
        Ok(())
    }
}

impl WidgetWithAccessibility for MenuContent {
    /// Returns a node with the role of a menu. The nodes of the items are its children.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(Some(accesskit::Node::new(accesskit::Role::Menu).into()))
    }

    /// Returns an error: the node has no actions.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        bail!("unsupported action of a menu: {:?}", event.data().action)
    }
}
