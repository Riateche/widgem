use {
    super::*,
    crate::{
        app::App,
        key::KeyPath,
        menu::MenuItem,
        test_widgets::{
            KeyCode, Proxy, UpdateForTests, accessibility_changes, accessibility_tree,
            advance_time, key_input, keyed, mouse_button, move_mouse_to, test_app_with_font,
        },
        tree::WidgetId,
        types::{PpxSuffix, Rect, Size},
        widgets::{Block, Button, MenuAction, Text},
    },
    derive_more::Debug,
    std::time::Duration,
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::{ModifiersState, NamedKey},
    },
};

/// Path of the window of the menu built by `Host`.
const WINDOW: &str = ".#0.#0";
const SCROLL_AREA: &str = ".#0.#0.scroll_area";
/// Path of the widget that contains the items.
const CONTENT: &str = ".#0.#0.scroll_area.0";

/// Builds a menu and lists its events and the events of its items:
///
/// ```text
/// a  MenuAction
/// b  MenuAction
/// c  Text
/// d  MenuAction
/// ```
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    /// Keys of the items that are explicitly disabled.
    disabled: Vec<&'static str>,
    /// Keys of the items that are not built.
    removed: Vec<&'static str>,
    /// The items are added without keys, so they have auto keys.
    unkeyed: bool,
    /// Sorting keys of the items that have them (see `Widget::with_sorting_key`).
    sorting_keys: Vec<(&'static str, i32)>,
    /// Key of the item that is current when the menu opens, if any.
    initial: Option<&'static str>,
    /// Where the menu is, instead of the point (10, 20).
    position: Option<PopupPositionRequest>,
    /// The class of the window of the menu, if any.
    class: Option<&'static str>,
    log: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn sorting_key(&self, key: &str) -> Option<Key> {
        let mut keys = self.sorting_keys.iter();
        let (_, sorting_key) = keys.find(|(item, _)| *item == key)?;
        Some(Key::from(*sorting_key))
    }

    fn action(&self, ctx: &BuildContext<'_>, key: &'static str) -> WidgetArc {
        let mut action = MenuAction::new(key.to_uppercase())
            .on_triggered(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                this.log.push(format!("{key} triggered"));
                Ok(())
            })
            .with_enabled(!self.disabled.contains(&key));
        action.common_mut().set_sorting_key(self.sorting_key(key));
        action.arc()
    }

    fn item_triggered(&mut self, event: Event<'_, Key>) -> anyhow::Result<()> {
        self.log.push(format!("item {}", event.data()));
        Ok(())
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.log.push("close".into());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut menu = Menu::new(point(10, 20))
            .on_item_triggered(ctx, Self::item_triggered)
            .on_close_requested(ctx, Self::close_requested);
        if let Some(initial) = self.initial {
            menu = menu.with_initial_current(initial);
        }
        if let Some(position) = self.position {
            menu = menu.with_position(position);
        }
        if let Some(class) = self.class {
            menu = menu.with_window_class(class);
        }
        for key in ["a", "b", "c", "d"] {
            if self.removed.contains(&key) {
                continue;
            }
            let item = if key == "c" {
                Text::new()
                    .with_text("plain")
                    .with_enabled(!self.disabled.contains(&key))
                    .arc()
            } else {
                self.action(ctx, key)
            };
            let item = if self.unkeyed { item } else { keyed(key, item) };
            menu = menu.with_item(item)?;
        }
        Ok(menu.arc().into())
    }
}

fn point(x: i32, y: i32) -> Point {
    Point::new(x.ppx(), y.ppx())
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

/// Path of the item with this key.
fn item(key: &str) -> String {
    format!("{CONTENT}.{key}")
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    host.downcast_mut().unwrap()
}

/// Changes the host and builds it again.
fn change(app: &mut App, change: impl FnOnce(&mut Host)) {
    change(host_mut(app));
    let root = app.ui().root();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
}

/// What the menu and its items have emitted since the previous call.
fn reports(app: &mut App) -> Vec<String> {
    std::mem::take(&mut host_mut(app).log)
}

/// Keys of the items that are marked as current.
fn current(app: &App) -> Vec<String> {
    let content = app.ui().node(id(app, CONTENT)).unwrap();
    let items = content.children().iter();
    items
        .filter(|(_, id)| app.ui().widget(**id).unwrap().common().is_current())
        .map(|(key, _)| key.to_string())
        .collect()
}

/// Path of the widget that has the keyboard focus in the window of the menu.
fn focused(app: &App) -> String {
    let focused = app.ui().focused_widget(id(app, WINDOW)).unwrap();
    app.ui().path_of(focused).unwrap().to_string()
}

/// Checks that the item with this key is current and has the keyboard focus.
#[track_caller]
fn assert_current(app: &App, key: &str) {
    assert_eq!(current(app), [key]);
    assert_eq!(focused(app), item(key));
}

/// Checks that no item is current and the menu itself has the keyboard focus.
#[track_caller]
fn assert_no_current(app: &App) {
    assert_eq!(current(app), [""; 0]);
    assert_eq!(focused(app), CONTENT);
}

fn pressed(key: NamedKey) -> KeyboardInput {
    KeyboardInput::named(key, ElementState::Pressed)
}

/// Presses a key in the window of the menu.
fn press(app: &mut App, key: NamedKey) {
    let window = id(app, WINDOW);
    app.window_keyboard_input(window, pressed(key)).unwrap();
}

fn down(app: &mut App) {
    press(app, NamedKey::ArrowDown);
}

fn up(app: &mut App) {
    press(app, NamedKey::ArrowUp);
}

/// Moves the mouse pointer to the item with this key.
fn hover(app: &mut App, key: &str) {
    move_mouse_to(app, &path(&item(key)));
}

/// Moves the mouse pointer out of the window of the menu.
fn move_out(app: &mut App) {
    let window = id(app, WINDOW);
    app.cursor_moved(window, DeviceId::dummy(), point(-10, -10))
        .unwrap();
}

fn click(app: &mut App, key: &str) {
    hover(app, key);
    let at = path(&item(key));
    mouse_button(app, &at, ElementState::Pressed, MouseButton::Left);
    mouse_button(app, &at, ElementState::Released, MouseButton::Left);
}

fn menu_app() -> App {
    test_app_with_font(Host::default())
}

// Properties.

#[test]
fn new_menu_has_position_and_no_items() {
    let menu = Menu::new(point(3, 4));
    assert_eq!(menu.position(), point(3, 4).into());
    assert!(menu.items.is_empty());
}

#[test]
fn with_item_adds_items_in_order() {
    let menu = Menu::new(point(0, 0))
        .with_item(MenuAction::new("second").with_key(2).arc())
        .unwrap()
        .with_item(MenuAction::new("first").with_key(1).arc())
        .unwrap();
    let keys: Vec<String> = menu.items.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["2", "1"]);
    assert!(menu.with_item(Block::new().with_key(1).arc()).is_err());
}

#[test]
fn update_overwrites_position_and_items() {
    let mut menu = Menu::new(point(3, 4))
        .with_item(MenuAction::new("a").with_key("a").arc())
        .unwrap();
    let new = Menu::new(point(5, 6))
        .with_item(MenuAction::new("b").with_key("b").arc())
        .unwrap();
    menu.update_for_tests(&new).unwrap();
    assert_eq!(menu.position(), point(5, 6).into());
    let keys: Vec<String> = menu.items.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["b"]);

    assert_eq!(menu.update_for_tests(&Block::new()), Err(TypeMismatch));
}

// Structure.

#[test]
fn menu_is_popup_window_with_scrolled_items() {
    let app = menu_app();
    let window = app.ui().widget_at::<Window>(&path(WINDOW)).unwrap();
    assert_eq!(window.initial_position(), Some(point(10, 20).into()));
    assert!(!window.decorations());
    assert!(!window.is_resizable());
    assert!(window.is_always_on_top());
    assert_eq!(window.x11_window_type(), Some(X11WindowType::PopupMenu));
    assert!(window.skip_taskbar());
    assert!(!window.shadow());
    assert!(AsRef::<Style>::as_ref(window).has_class("menu"));

    let scroll_area = app
        .ui()
        .widget_at::<ScrollArea>(&path(SCROLL_AREA))
        .unwrap();
    assert_eq!(scroll_area.x_policy(), ScrollBarPolicy::AlwaysOff);

    let content = app.ui().node(id(&app, CONTENT)).unwrap();
    assert!(content.widget().is::<MenuContent>());
    let keys: Vec<String> = content.children().keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["a", "b", "c", "d"]);
    let action = app.ui().widget_at::<MenuAction>(&path(&item("b"))).unwrap();
    assert_eq!(action.text(), "B");
    assert!(app.ui().widget_at::<Text>(&path(&item("c"))).is_ok());
}

#[test]
fn items_are_in_column_as_wide_as_menu() {
    let app = menu_app();
    let rect = |at: &str| app.ui().rect_in_window(id(&app, at)).unwrap().unwrap();
    let content = rect(CONTENT);
    let mut top = content.top();
    for key in ["a", "b", "c", "d"] {
        let item = rect(&item(key));
        assert_eq!(item.top(), top, "{key}");
        assert!(item.size_y().to_i32() > 0, "{key}");
        top = item.bottom();
    }
    for key in ["a", "b", "d"] {
        let item = rect(&item(key));
        assert_eq!(
            (item.left(), item.right()),
            (content.left(), content.right())
        );
    }
}

#[test]
fn border_of_menu_does_not_move_items() {
    let app = menu_app();
    let window = app.ui().common_style(id(&app, WINDOW)).unwrap();
    assert_eq!(window.border.width.top, 1.ppx());
    // The items start at the corner of the window, so the pointer is over
    // the first item when the menu is opened at the position of the pointer.
    let first = app.ui().rect_in_window(id(&app, &item("a"))).unwrap();
    assert_eq!(first.unwrap().top_left(), point(0, 0));
    let size = app.ui().geometry(id(&app, WINDOW)).unwrap().unwrap().rect();
    let content = app.ui().rect_in_window(id(&app, CONTENT)).unwrap().unwrap();
    assert_eq!(size.size(), content.size());
}

// Current item.

#[test]
fn menu_has_focus_and_no_current_item_at_start() {
    let app = menu_app();
    assert_no_current(&app);
}

#[test]
fn down_goes_to_first_item_and_up_to_last_one() {
    let mut app = menu_app();
    down(&mut app);
    assert_current(&app, "a");

    let mut app = menu_app();
    up(&mut app);
    assert_current(&app, "d");
}

#[test]
fn tab_works_as_down_and_shift_tab_as_up() {
    let mut app = menu_app();
    let window = id(&app, WINDOW);
    let shift_tab = pressed(NamedKey::Tab).with_modifiers(ModifiersState::SHIFT);
    // From the menu itself.
    press(&mut app, NamedKey::Tab);
    assert_current(&app, "a");
    // From an item.
    press(&mut app, NamedKey::Tab);
    assert_current(&app, "b");
    app.window_keyboard_input(window, shift_tab.clone())
        .unwrap();
    assert_current(&app, "a");

    let mut app = menu_app();
    let window = id(&app, WINDOW);
    app.window_keyboard_input(window, shift_tab).unwrap();
    assert_current(&app, "d");
}

#[test]
fn arrows_stop_at_first_and_last_item() {
    let mut app = menu_app();
    down(&mut app);
    up(&mut app);
    assert_current(&app, "a");
    down(&mut app);
    assert_current(&app, "b");

    change(&mut app, |host| host.removed = vec!["c"]);
    down(&mut app);
    assert_current(&app, "d");
    down(&mut app);
    assert_current(&app, "d");
    up(&mut app);
    assert_current(&app, "b");
}

#[test]
fn arrows_follow_sorting_keys() {
    let mut app = menu_app();
    change(&mut app, |host| {
        host.removed = vec!["c"];
        host.sorting_keys = vec![("a", 2), ("b", 1)];
    });
    // The items without a sorting key go first.
    let content = app.ui().node(id(&app, CONTENT)).unwrap();
    let keys: Vec<String> = content.children().keys().map(Key::to_string).collect();
    assert_eq!(keys, ["d", "b", "a"]);
    let top = |app: &App, key: &str| {
        let geometry = app.ui().geometry(id(app, &item(key))).unwrap().unwrap();
        geometry.rect().top()
    };
    assert!(top(&app, "d") < top(&app, "b"));
    assert!(top(&app, "b") < top(&app, "a"));

    down(&mut app);
    assert_current(&app, "d");
    down(&mut app);
    assert_current(&app, "b");
    down(&mut app);
    assert_current(&app, "a");
    down(&mut app);
    assert_current(&app, "a");
    up(&mut app);
    assert_current(&app, "b");

    // A moved item stays current.
    let b = id(&app, &item("b"));
    change(&mut app, |host| host.sorting_keys = vec![("b", 9)]);
    assert_eq!(id(&app, &item("b")), b);
    assert_current(&app, "b");
    assert!(top(&app, "d") < top(&app, "b"));
    down(&mut app);
    assert_current(&app, "b");
    up(&mut app);
    assert_current(&app, "d");
    up(&mut app);
    assert_current(&app, "a");
    up(&mut app);
    assert_current(&app, "a");
}

#[test]
fn arrows_skip_disabled_items() {
    let mut app = menu_app();
    change(&mut app, |host| host.disabled = vec!["a", "c"]);
    down(&mut app);
    assert_current(&app, "b");
    down(&mut app);
    assert_current(&app, "d");
    up(&mut app);
    assert_current(&app, "b");
    // The first item is disabled.
    up(&mut app);
    assert_current(&app, "b");
}

#[test]
fn nothing_is_current_when_all_items_are_disabled() {
    let mut app = menu_app();
    change(&mut app, |host| host.disabled = vec!["a", "b", "c", "d"]);
    down(&mut app);
    assert_no_current(&app);
    up(&mut app);
    assert_no_current(&app);
}

#[test]
fn widget_that_is_not_menu_item_can_be_current() {
    let mut app = menu_app();
    down(&mut app);
    down(&mut app);
    assert_current(&app, "b");
    // The text cannot receive the focus: the menu takes it and handles the keys.
    down(&mut app);
    assert_eq!(current(&app), ["c"]);
    assert_eq!(focused(&app), CONTENT);
    down(&mut app);
    assert_current(&app, "d");
    up(&mut app);
    assert_eq!(current(&app), ["c"]);
    up(&mut app);
    assert_current(&app, "b");
}

#[test]
fn pointer_makes_item_current() {
    let mut app = menu_app();
    hover(&mut app, "b");
    assert_current(&app, "b");
    hover(&mut app, "d");
    assert_current(&app, "d");
    // The keys continue from the item under the pointer.
    up(&mut app);
    assert_eq!(current(&app), ["c"]);
    hover(&mut app, "a");
    assert_current(&app, "a");
}

#[test]
fn pointer_does_not_make_other_widgets_and_disabled_items_current() {
    let mut app = menu_app();
    change(&mut app, |host| host.disabled = vec!["a"]);
    hover(&mut app, "b");
    hover(&mut app, "c");
    assert_current(&app, "b");
    hover(&mut app, "a");
    assert_current(&app, "b");
}

#[test]
fn nothing_is_current_after_pointer_leaves_menu() {
    let mut app = menu_app();
    hover(&mut app, "b");
    assert_current(&app, "b");
    move_out(&mut app);
    assert_no_current(&app);
    // The keys start from the ends again.
    up(&mut app);
    assert_current(&app, "d");

    // The item that the keys have chosen is forgotten as well.
    hover(&mut app, "a");
    down(&mut app);
    assert_current(&app, "b");
    move_out(&mut app);
    assert_no_current(&app);
}

#[test]
fn removed_current_item_is_not_current() {
    let mut app = menu_app();
    hover(&mut app, "b");
    change(&mut app, |host| host.removed = vec!["b"]);
    assert_no_current(&app);
    down(&mut app);
    assert_current(&app, "a");
}

#[test]
fn disabled_current_item_is_not_current() {
    let mut app = menu_app();
    down(&mut app);
    down(&mut app);
    assert_current(&app, "b");
    change(&mut app, |host| host.disabled = vec!["b"]);
    assert_no_current(&app);

    // It's current again when it's enabled, unless the user has chosen another item.
    change(&mut app, |host| host.disabled.clear());
    assert_current(&app, "b");
    change(&mut app, |host| host.disabled = vec!["b"]);
    up(&mut app);
    assert_current(&app, "d");
    change(&mut app, |host| host.disabled.clear());
    assert_current(&app, "d");
}

#[test]
fn current_item_survives_rebuild() {
    let mut app = menu_app();
    down(&mut app);
    change(&mut app, |host| host.removed = vec!["d"]);
    assert_current(&app, "a");
}

#[test]
fn current_item_is_scrolled_into_view() {
    let mut app = menu_app();
    let window = id(&app, WINDOW);
    let size = app.ui().geometry(window).unwrap().unwrap().size;
    // The menu doesn't fit on the screen.
    app.resized(window, Some(Size::new(size.x(), 30.ppx())))
        .unwrap();
    let scroll_y = |app: &App| {
        let scroll_area = app.ui().widget_at::<ScrollArea>(&path(SCROLL_AREA));
        scroll_area.unwrap().scroll_y()
    };
    let is_shown = |app: &App, key: &str| {
        let rect = |at: &str| app.ui().rect_in_window(id(app, at)).unwrap().unwrap();
        let (item, area) = (rect(&item(key)), rect(SCROLL_AREA));
        item.top() >= area.top() && item.bottom() <= area.bottom()
    };
    assert_eq!(scroll_y(&app), 0);
    assert!(is_shown(&app, "a"));
    assert!(!is_shown(&app, "d"));

    up(&mut app);
    assert_current(&app, "d");
    assert!(scroll_y(&app) > 0);
    assert!(is_shown(&app, "d"));
    assert!(!is_shown(&app, "a"));

    up(&mut app);
    up(&mut app);
    up(&mut app);
    assert_current(&app, "a");
    assert_eq!(scroll_y(&app), 0);
    assert!(is_shown(&app, "a"));
}

// Triggering and closing.

#[test]
fn click_triggers_item_then_menu() {
    let mut app = menu_app();
    click(&mut app, "b");
    assert_eq!(reports(&mut app), ["b triggered", "item b", "close"]);
}

#[test]
fn items_without_keys_have_auto_keys() {
    let mut app = test_app_with_font(Host {
        unkeyed: true,
        ..Host::default()
    });
    let keys = |app: &App| -> Vec<String> {
        let content = app.ui().node(id(app, CONTENT)).unwrap();
        content.children().keys().map(Key::to_string).collect()
    };
    // The items are in the order in which they were added.
    assert_eq!(keys(&app), ["#0", "#1", "#2", "#3"]);
    down(&mut app);
    assert_current(&app, "#0");
    click(&mut app, "#1");
    assert_eq!(reports(&mut app), ["b triggered", "item #1", "close"]);

    // An item that is moved by its sorting key keeps its key and its widget.
    let b = id(&app, &item("#1"));
    change(&mut app, |host| host.sorting_keys = vec![("b", 1)]);
    assert_eq!(keys(&app), ["#0", "#2", "#3", "#1"]);
    assert_eq!(id(&app, &item("#1")), b);
    click(&mut app, "#1");
    assert_eq!(reports(&mut app), ["b triggered", "item #1", "close"]);
    click(&mut app, "#3");
    assert_eq!(reports(&mut app), ["d triggered", "item #3", "close"]);
}

#[test]
fn item_with_key_between_items_without_keys_keeps_its_key() {
    let menu = Menu::new(point(0, 0))
        .with_item(MenuAction::new("first").arc())
        .unwrap()
        .with_item(MenuAction::new("keyed").with_key("k").arc())
        .unwrap()
        .with_item(MenuAction::new("second").arc())
        .unwrap()
        .with_item(MenuAction::new("sorted").with_sorting_key(1).arc())
        .unwrap()
        .with_item(MenuAction::new("before").with_key("a").arc())
        .unwrap();
    let keys: Vec<String> = menu.items.keys().map(ToString::to_string).collect();
    // The items are in the order in which they were added, except for the one
    // with a sorting key. The copies that the menu builds have the same keys and order.
    assert_eq!(keys, ["#0", "k", "#1", "a", "#2"]);
    let content = MenuContent::new(menu.items.clone(), None);
    let built = crate::test_widgets::built_children(&content);
    let built_keys: Vec<String> = built.keys().map(ToString::to_string).collect();
    assert_eq!(built_keys, keys);
}

#[test]
fn release_over_another_item_triggers_it() {
    let mut app = menu_app();
    hover(&mut app, "a");
    let at = path(&item("a"));
    mouse_button(&mut app, &at, ElementState::Pressed, MouseButton::Left);
    // The menu grabs the mouse and keeps offering the events to the items.
    assert_eq!(
        app.ui().mouse_grabber(id(&app, WINDOW)),
        Some(id(&app, CONTENT))
    );
    assert_current(&app, "a");
    assert!(reports(&mut app).is_empty());

    hover(&mut app, "b");
    assert_current(&app, "b");
    mouse_button(&mut app, &at, ElementState::Released, MouseButton::Left);
    assert_eq!(reports(&mut app), ["b triggered", "item b", "close"]);
}

#[test]
fn release_outside_of_items_triggers_nothing() {
    let mut app = menu_app();
    hover(&mut app, "a");
    let at = path(&item("a"));
    mouse_button(&mut app, &at, ElementState::Pressed, MouseButton::Left);
    move_out(&mut app);
    mouse_button(&mut app, &at, ElementState::Released, MouseButton::Left);
    assert!(reports(&mut app).is_empty());
    assert_eq!(app.ui().mouse_grabber(id(&app, WINDOW)), None);
}

#[test]
fn enter_triggers_current_item() {
    let mut app = menu_app();
    // No item is current.
    press(&mut app, NamedKey::Enter);
    assert!(reports(&mut app).is_empty());

    up(&mut app);
    press(&mut app, NamedKey::Enter);
    assert_eq!(reports(&mut app), ["d triggered", "item d", "close"]);
}

#[test]
fn disabled_item_is_not_triggered() {
    let mut app = menu_app();
    change(&mut app, |host| host.disabled = vec!["b"]);
    click(&mut app, "b");
    assert!(reports(&mut app).is_empty());
}

#[test]
fn escape_requests_closing() {
    let mut app = menu_app();
    // The menu has the focus.
    press(&mut app, NamedKey::Escape);
    assert_eq!(reports(&mut app), ["close"]);
    // An item has the focus.
    down(&mut app);
    press(&mut app, NamedKey::Escape);
    assert_eq!(reports(&mut app), ["close"]);
    // A widget that is not a menu item is current.
    down(&mut app);
    down(&mut app);
    assert_eq!(current(&app), ["c"]);
    press(&mut app, NamedKey::Escape);
    assert_eq!(reports(&mut app), ["close"]);
}

#[test]
fn inactive_window_requests_closing() {
    let mut app = menu_app();
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    assert!(reports(&mut app).is_empty());
    // The menu has the focus.
    app.window_focus_changed(window, false).unwrap();
    assert_eq!(reports(&mut app), ["close"]);

    // An item has the focus.
    app.window_focus_changed(window, true).unwrap();
    down(&mut app);
    app.window_focus_changed(window, false).unwrap();
    assert_eq!(reports(&mut app), ["close"]);
}

#[test]
fn close_request_of_window_is_passed_on() {
    let mut app = menu_app();
    let window = id(&app, WINDOW);
    app.close_requested(window).unwrap();
    assert_eq!(reports(&mut app), ["close"]);
}

#[test]
fn other_keys_do_nothing() {
    let mut app = menu_app();
    for key in [NamedKey::ArrowLeft, NamedKey::Home, NamedKey::Space] {
        press(&mut app, key);
    }
    let window = id(&app, WINDOW);
    let release = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Released);
    app.window_keyboard_input(window, release).unwrap();
    assert_no_current(&app);
    assert!(reports(&mut app).is_empty());
}

// Items of other types.

/// A menu item that is triggered whenever it becomes current.
#[derive(Debug, Clone, Default, Widget)]
struct Eager {
    #[derive_extension]
    #[debug(skip)]
    events: MenuItemEvents,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Eager {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

#[test]
fn any_menu_item_reports_to_menu() {
    let menu = Menu::new(point(0, 0))
        .with_item(Eager::new().with_key("x").arc())
        .unwrap()
        .with_item(Eager::new().with_key("y").arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(menu.arc()));
    let events = |app: &App, key: &str| -> MenuItemEvents {
        let eager = app.ui().widget_at::<Eager>(&path(&item(key))).unwrap();
        AsRef::<MenuItemEvents>::as_ref(eager).clone()
    };
    events(&app, "y").current_requested.emit(());
    app.process_events().unwrap();
    assert_eq!(current(&app), ["y"]);
    events(&app, "y").previous_item_requested.emit(());
    app.process_events().unwrap();
    assert_eq!(current(&app), ["x"]);
    events(&app, "x").next_item_requested.emit(());
    app.process_events().unwrap();
    assert_eq!(current(&app), ["y"]);
    // The widgets cannot receive the focus.
    assert_eq!(focused(&app), CONTENT);
    assert!(Eager::new().boxed().as_menu_item().is_some());
}

// Menu in another window.

/// A button that shows a menu below itself.
#[derive(Debug, Clone, Default, Widget)]
struct Opener {
    menu_position: Option<Point>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Opener {
    fn open(&mut self, event: Event<'_, ()>) -> anyhow::Result<()> {
        let height = event.geometry().unwrap().size().y();
        let pos = event.pos_on_desktop().unwrap();
        self.menu_position = Some(pos + Point::new(0.ppx(), height));
        Ok(())
    }

    fn close(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.menu_position = None;
        Ok(())
    }
}

impl Build for Opener {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let button = Button::new("Menu").on_triggered(ctx, Self::open);
        let mut output = BuildOutput::new().with_child(button.with_key("button").arc())?;
        if let Some(position) = self.menu_position {
            let menu = Menu::new(position)
                .with_item(MenuAction::new("A").with_key("a").arc())?
                .on_close_requested(ctx, Self::close);
            output = output.with_child(menu.with_key("menu").arc())?;
        }
        Ok(output)
    }
}

#[test]
fn widget_in_window_opens_menu_below_itself() {
    const OPENER: &str = ".#0.opener";
    const MENU_WINDOW: &str = ".#0.opener.menu.#0";
    let main = Window::new("main")
        .with_child(Text::new().with_text("above").with_key("above").arc())
        .unwrap()
        .with_child(Opener::new().with_key("opener").arc())
        .unwrap();
    let mut app = test_app_with_font(Proxy::new(main.arc()));
    let main = id(&app, ".#0");
    app.window_moved(main, Some(point(100, 200))).unwrap();
    let opener = app.ui().rect_in_window(id(&app, OPENER)).unwrap().unwrap();
    assert!(opener.top().to_i32() > 0 && opener.size_y().to_i32() > 0);
    assert!(app.ui().find(&path(MENU_WINDOW)).is_none());

    let button = path(".#0.opener.button");
    move_mouse_to(&mut app, &button);
    mouse_button(&mut app, &button, ElementState::Pressed, MouseButton::Left);
    mouse_button(&mut app, &button, ElementState::Released, MouseButton::Left);
    let window = app.ui().widget_at::<Window>(&path(MENU_WINDOW)).unwrap();
    let expected = point(100, 200) + Point::new(opener.left(), opener.bottom());
    assert_eq!(window.initial_position(), Some(expected.into()));
    // The menu is another window: it takes no space in this one.
    let rect = app.ui().rect_in_window(id(&app, OPENER)).unwrap().unwrap();
    assert_eq!(rect, opener);
    // Each window has its own focus.
    let menu_window = id(&app, MENU_WINDOW);
    let content = id(&app, ".#0.opener.menu.#0.scroll_area.0");
    assert_eq!(app.ui().focused_widget(menu_window), Some(content));
    assert_eq!(
        app.ui().focused_widget(main),
        Some(id(&app, ".#0.opener.button"))
    );

    // The menu is closed when it asks for that.
    app.window_keyboard_input(menu_window, pressed(NamedKey::Escape))
        .unwrap();
    assert!(app.ui().find(&path(MENU_WINDOW)).is_none());
}

// Accessibility.

/// Requests the keyboard focus for the item with this key
/// on behalf of an assistive technology.
fn accessibility_focus(app: &mut App, key: &str) {
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Focus,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, &item(key)).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn item_focused_by_assistive_technology_is_current() {
    let mut app = menu_app();
    accessibility_tree(&mut app, &path(WINDOW));
    // No item is current.
    accessibility_focus(&mut app, "b");
    assert_current(&app, "b");
    // Another item is current.
    accessibility_focus(&mut app, "d");
    assert_current(&app, "d");
    accessibility_focus(&mut app, "a");
    assert_current(&app, "a");
    // The keys continue from the focused item.
    down(&mut app);
    assert_current(&app, "b");
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert_eq!(
        changes.lines().last(),
        Some(format!("focus={}", item("b")).as_str())
    );
}

#[test]
fn assistive_technologies_see_menu_with_items() {
    let mut app = menu_app();
    down(&mut app);
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let line = |start: &str| {
        let found = tree.lines().find(|line| line.starts_with(start));
        found
            .unwrap_or_else(|| panic!("no {start:?} in {tree}"))
            .to_string()
    };
    let menu = line(&format!("{CONTENT}: Menu "));
    let children = ["a", "b", "c", "d"].map(item).join(", ");
    assert!(menu.ends_with(&format!("children=[{children}]")), "{menu}");
    let action = line(&format!("{}: MenuItem label=\"A\" ", item("a")));
    assert!(
        action.ends_with(" selected actions=[Focus, Click, Select, RemoveFromSelection]"),
        "{action}"
    );
    line(&format!("{}: MenuItem label=\"D\" ", item("d")));
    assert_eq!(
        tree.lines().last(),
        Some(format!("focus={}", item("a")).as_str())
    );
}

/// Requests a click on the item with this key on behalf of an assistive technology.
fn accessibility_click(app: &mut App, key: &str) {
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, &item(key)).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request).unwrap();
}

/// Requests an action without data for the item with this key
/// on behalf of an assistive technology.
fn accessibility_action(app: &mut App, key: &str, action: accesskit::Action) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, &item(key)).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request).unwrap();
}

#[test]
fn assistive_technology_selects_item_then_triggers_it() {
    let mut app = menu_app();
    accessibility_tree(&mut app, &path(WINDOW));
    // No item is current.
    accessibility_action(&mut app, "a", accesskit::Action::Select);
    assert_current(&app, "a");
    // Another item is current. The selected item follows the current one
    // and has the focus.
    accessibility_action(&mut app, "b", accesskit::Action::Select);
    assert_current(&app, "b");
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    let selected: Vec<&str> = changes
        .lines()
        .filter(|line| line.contains(" selected "))
        .collect();
    let [selected] = selected.as_slice() else {
        panic!("{changes}");
    };
    assert!(
        selected.starts_with(&format!("{}: ", item("b"))),
        "{changes}"
    );
    assert_eq!(
        changes.lines().last(),
        Some(format!("focus={}", item("b")).as_str())
    );
    // A screen reader deselects the item it has left.
    accessibility_action(&mut app, "b", accesskit::Action::RemoveFromSelection);
    assert_current(&app, "b");
    assert!(reports(&mut app).is_empty());

    accessibility_click(&mut app, "b");
    assert_eq!(reports(&mut app), ["b triggered", "item b", "close"]);
}

#[test]
fn assistive_technology_triggers_item_that_is_not_current() {
    let mut app = menu_app();
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_click(&mut app, "b");
    assert_eq!(reports(&mut app), ["b triggered", "item b", "close"]);
}

// Position, initial current item and class.

#[test]
fn with_position_replaces_position() {
    let rect = Rect::from_xywh(1.ppx(), 2.ppx(), 30.ppx(), 40.ppx());
    let request = PopupPositionRequest::AboveOrBelow(rect);
    let menu = Menu::new(point(3, 4)).with_position(request);
    assert_eq!(menu.position(), request);
    let menu = menu.with_position(point(5, 6));
    assert_eq!(menu.position(), PopupPositionRequest::AtPoint(point(5, 6)));

    let host = Host {
        position: Some(request),
        ..Host::default()
    };
    let mut app = test_app_with_font(host);
    let window = app.ui().widget_at::<Window>(&path(WINDOW)).unwrap();
    assert_eq!(window.initial_position(), Some(request));
    change(&mut app, |host| host.position = None);
    let window = app.ui().widget_at::<Window>(&path(WINDOW)).unwrap();
    assert_eq!(window.initial_position(), Some(point(10, 20).into()));
}

#[test]
fn window_of_menu_accepts_mouse_drags_from_other_windows() {
    let app = menu_app();
    let window = app.ui().widget_at::<Window>(&path(WINDOW)).unwrap();
    assert!(window.is_mouse_popup());
}

#[test]
fn window_class_is_added_to_menu_class() {
    let menu = Menu::new(point(0, 0));
    assert_eq!(menu.window_class(), None);
    let menu = menu.with_window_class("special");
    assert_eq!(menu.window_class(), Some("special"));

    let host = Host {
        class: Some("special"),
        ..Host::default()
    };
    let mut app = test_app_with_font(host);
    let has_class = |app: &App, class: &str| {
        let window = app.ui().widget_at::<Window>(&path(WINDOW)).unwrap();
        AsRef::<Style>::as_ref(window).has_class(class)
    };
    assert!(has_class(&app, "menu") && has_class(&app, "special"));
    change(&mut app, |host| host.class = None);
    assert!(has_class(&app, "menu") && !has_class(&app, "special"));
}

fn app_with_initial(initial: &'static str) -> App {
    test_app_with_font(Host {
        initial: Some(initial),
        ..Host::default()
    })
}

#[test]
fn initial_current_item_is_current_at_start() {
    let menu = Menu::new(point(0, 0));
    assert_eq!(menu.initial_current(), None);
    let menu = menu.with_initial_current("b");
    assert_eq!(menu.initial_current(), Some(&Key::from("b")));

    let mut app = app_with_initial("b");
    assert_current(&app, "b");
    // The keys move from it.
    up(&mut app);
    assert_current(&app, "a");

    let mut app = app_with_initial("d");
    assert_current(&app, "d");
    down(&mut app);
    assert_current(&app, "d");
    assert!(reports(&mut app).is_empty());
}

#[test]
fn initial_current_item_that_user_cannot_move_to_is_not_current() {
    // No such item.
    let mut app = app_with_initial("z");
    assert_no_current(&app);
    down(&mut app);
    assert_current(&app, "a");
    // A disabled item.
    let app = test_app_with_font(Host {
        initial: Some("b"),
        disabled: vec!["b"],
        ..Host::default()
    });
    assert_no_current(&app);
}

#[test]
fn initial_current_item_only_applies_at_start() {
    let mut app = app_with_initial("b");
    change(&mut app, |host| host.initial = Some("d"));
    assert_current(&app, "b");
    hover(&mut app, "a");
    change(&mut app, |host| host.initial = None);
    assert_current(&app, "a");

    let mut app = menu_app();
    change(&mut app, |host| host.initial = Some("d"));
    assert_no_current(&app);
}

// Choosing an item by typing.

/// Types a character in the window of the menu.
fn type_char(app: &mut App, char: char) {
    let window = id(app, WINDOW);
    let input = key_input(KeyCode::Char(char), ElementState::Pressed);
    app.window_keyboard_input(window, input).unwrap();
}

#[test]
fn typing_makes_matching_item_current() {
    // The texts of the items are "A", "B" and "D".
    let mut app = menu_app();
    type_char(&mut app, 'b');
    assert_current(&app, "b");
    advance_time(&mut app, Duration::from_secs(2));
    type_char(&mut app, 'D');
    assert_current(&app, "d");
    advance_time(&mut app, Duration::from_secs(2));
    type_char(&mut app, 'a');
    assert_current(&app, "a");
    // Nothing is triggered.
    assert!(reports(&mut app).is_empty());
}

#[test]
fn typing_without_match_keeps_current_item() {
    let mut app = menu_app();
    type_char(&mut app, 'x');
    assert_no_current(&app);
    down(&mut app);
    advance_time(&mut app, Duration::from_secs(2));
    type_char(&mut app, 'x');
    assert_current(&app, "a");
    // The text of the widget that is not a menu item is not searched.
    advance_time(&mut app, Duration::from_secs(2));
    type_char(&mut app, 'p');
    assert_current(&app, "a");
}

#[test]
fn typing_continues_search_without_pause() {
    let mut app = menu_app();
    type_char(&mut app, 'b');
    assert_current(&app, "b");
    // "bd" matches nothing.
    type_char(&mut app, 'd');
    assert_current(&app, "b");
    advance_time(&mut app, Duration::from_millis(1001));
    type_char(&mut app, 'd');
    assert_current(&app, "d");
}

#[test]
fn typing_skips_disabled_items() {
    let mut app = menu_app();
    change(&mut app, |host| host.disabled = vec!["b"]);
    type_char(&mut app, 'b');
    assert_no_current(&app);
}

#[test]
fn typing_only_item_with_text_keeps_it_current() {
    let mut app = menu_app();
    type_char(&mut app, 'd');
    advance_time(&mut app, Duration::from_secs(2));
    type_char(&mut app, 'd');
    assert_current(&app, "d");
    type_char(&mut app, 'd');
    assert_current(&app, "d");
}

#[test]
fn space_and_shortcuts_are_not_typed_text() {
    let mut app = menu_app();
    let window = id(&app, WINDOW);
    // No item is current: the Space key does nothing.
    let space = key_input(KeyCode::Space, ElementState::Pressed);
    app.window_keyboard_input(window, space).unwrap();
    assert_no_current(&app);
    let ctrl_b = key_input(KeyCode::Char('b'), ElementState::Pressed)
        .with_modifiers(ModifiersState::CONTROL);
    app.window_keyboard_input(window, ctrl_b.clone()).unwrap();
    assert_no_current(&app);
    down(&mut app);
    app.window_keyboard_input(window, ctrl_b).unwrap();
    assert_current(&app, "a");
    assert!(reports(&mut app).is_empty());
}
