use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        style::WidgetWithItemStyle,
        test_widgets::{
            KeyCode, accessibility_changes, accessibility_tree, advance_time, key_input,
            mouse_button, move_mouse_to, shortcut_press, test_app_with_font,
        },
        tree::WidgetId,
        types::{LpxSuffix, PpxSuffix, Rect, Size},
        widgets::{Button, Window, type_ahead::RESET_INTERVAL},
    },
    derive_more::Debug,
    std::time::Duration,
    tracing_test::traced_test,
    winit::{event::DeviceId, keyboard::ModifiersState},
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the list built by `Host`.
const LIST: &str = ".#0.list";
/// Path of the scroll area of the list.
const AREA: &str = ".#0.list.scroll_area";
/// Path of the body of the list.
const BODY: &str = ".#0.list.scroll_area.0";
/// Path of the button after the list.
const AFTER: &str = ".#0.z";

const NO_MODIFIERS: ModifiersState = ModifiersState::empty();
const SHIFT: ModifiersState = ModifiersState::SHIFT;

/// The modifier that adds an item to the selection on this platform.
fn ctrl() -> ModifiersState {
    if cfg!(target_os = "macos") {
        ModifiersState::SUPER
    } else {
        ModifiersState::CONTROL
    }
}

/// The modifier that is the Ctrl key of the other platforms on macOS
/// and the Super key elsewhere: the list doesn't use it.
fn other_modifier() -> ModifiersState {
    if cfg!(target_os = "macos") {
        ModifiersState::CONTROL
    } else {
        ModifiersState::SUPER
    }
}

/// The value of the item with this index in the list of `Host`.
fn value(index: usize) -> u32 {
    u32::try_from(index).unwrap() * 10
}

/// The text of the item with this index in the list of `Host`.
fn text(index: usize) -> String {
    const TEXTS: [&str; 5] = ["Apple", "Apricot", "Banana", "Cherry", "Cranberry"];
    match TEXTS.get(index) {
        Some(text) => (*text).to_owned(),
        None => format!("Item {index}"),
    }
}

/// How the host sets the current item and the selection of its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    /// The list changes them itself.
    #[default]
    Unspecified,
    /// The host specifies them and doesn't change them when the list asks.
    Specified,
    /// The list is bound to the fields of the host.
    Bound,
}

/// Builds a window with a list and a button after it, and remembers the events
/// of the list.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct Host {
    /// Number of the items.
    count: usize,
    mode: Mode,
    multi: bool,
    disabled: bool,
    /// Indexes of the items that are disabled.
    disabled_items: Vec<usize>,
    /// Whether the item with index `n` has the key `kn`.
    keyed: bool,
    /// Whether the items have sorting keys that put them in the reverse order.
    reversed: bool,
    /// Height of the list, in logical pixels. The list has its preferred height if `None`.
    height: Option<i32>,
    current: Option<u32>,
    selection: Vec<u32>,
    /// The events of the list, in the order in which they were emitted.
    log: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            count: 5,
            mode: Mode::Unspecified,
            multi: false,
            disabled: false,
            disabled_items: Vec::new(),
            keyed: false,
            reversed: false,
            height: None,
            current: None,
            selection: Vec::new(),
            log: Vec::new(),
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn multi() -> Self {
        Self {
            multi: true,
            ..Self::default()
        }
    }

    /// A list of 60 items that shows only a part of them.
    fn long() -> Self {
        Self {
            count: 60,
            height: Some(150),
            ..Self::default()
        }
    }

    /// A list that is taller than its items.
    fn tall(self) -> Self {
        Self {
            height: Some(150),
            ..self
        }
    }

    /// Returns a handler that remembers an event with this name.
    fn log<E: std::fmt::Debug + 'static>(
        name: &'static str,
    ) -> impl Fn(&mut Self, Event<'_, E>) -> anyhow::Result<()> + Send + Sync + 'static {
        move |this: &mut Self, event: Event<'_, E>| {
            this.log.push(format!("{name} {:?}", event.data()));
            Ok(())
        }
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let items = (0..self.count).map(|index| {
            let mut item = ListItem::new(value(index), text(index))
                .with_enabled(!self.disabled_items.contains(&index));
            if self.keyed {
                item = item.with_key(format!("k{index}"));
            }
            if self.reversed {
                item = item.with_sorting_key(self.count - index);
            }
            item
        });
        let mut list = ListView::new()
            .with_items(items)?
            .with_multi_selection(self.multi)
            .with_enabled(!self.disabled)
            .on_item_activated(ctx, Self::log("activated"))
            .on_current_item_changed(ctx, Self::log("current"))
            .on_selection_changed(ctx, Self::log("selection"))
            .on_current_item_change_requested(ctx, Self::log("current requested"))
            .on_selection_change_requested(ctx, Self::log("selection requested"));
        if let Some(height) = self.height {
            list = list.with_height(height.lpx());
        }
        match self.mode {
            Mode::Unspecified => {}
            Mode::Specified => {
                list = list.with_selection(self.selection.clone());
                if let Some(current) = self.current {
                    list = list.with_current_item(current);
                }
            }
            Mode::Bound => {
                list = list
                    .bind_current_item(ctx, bind!(self.current))
                    .bind_selection(ctx, bind!(self.selection));
            }
        }
        let window = Window::new("test")
            .with_child(list.with_key("list").arc())?
            .with_child(Button::new("After").with_key("z").arc())?;
        Ok(window.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

/// Path of the item with this index in a list whose items have auto keys.
fn item_path(index: usize) -> String {
    format!("{BODY}.#{index}")
}

fn app_with(host: Host) -> App {
    let mut app = test_app_with_font(host);
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    app
}

fn host(app: &App) -> &Host {
    app.ui().widget_at::<Host>(&path("root")).unwrap()
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.ui().root();
    let (tree, _) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    host.downcast_mut::<Host>().unwrap()
}

/// Returns the events that the list has emitted since the last call.
fn take_log(app: &mut App) -> Vec<String> {
    std::mem::take(&mut host_mut(app).log)
}

/// Changes the host and builds it again.
fn change_host(app: &mut App, change: impl FnOnce(&mut Host)) {
    let root = app.ui().root();
    let (tree, system) = app.ui_and_system_mut();
    let host = tree.widget_mut(root).unwrap();
    change(host.downcast_mut::<Host>().unwrap());
    tree.expand_many(system, vec![root]).unwrap();
    app.process_events().unwrap();
}

fn list(app: &App) -> &ListView<u32> {
    app.ui().widget_at::<ListView<u32>>(&path(LIST)).unwrap()
}

fn item_at_path<'a>(app: &'a App, at: &str) -> &'a ListItem<u32> {
    app.ui().widget_at::<ListItem<u32>>(&path(at)).unwrap()
}

fn item(app: &App, index: usize) -> &ListItem<u32> {
    item_at_path(app, &item_path(index))
}

/// The keys of the items that the body of the list has built, in their order.
fn item_keys(app: &App) -> Vec<String> {
    let body = app.ui().node(id(app, BODY)).unwrap();
    body.children().keys().map(|key| key.to_string()).collect()
}

/// Index of the current item and the indexes of the selected items, as the items
/// show them. Checks that the list reports the same.
fn shown(app: &App) -> (Option<usize>, Vec<usize>) {
    let count = list(app).items().count();
    let is_current = |index: &usize| item(app, *index).common().is_current();
    let current: Vec<usize> = (0..count).filter(is_current).collect();
    assert!(current.len() <= 1, "{current:?}");
    let current = current.first().copied();
    let is_selected = |index: &usize| item(app, *index).is_selected();
    let selected: Vec<usize> = (0..count).filter(is_selected).collect();
    assert_eq!(list(app).current_index(), current);
    assert_eq!(list(app).selected_indexes(), selected);
    (current, selected)
}

fn rect(app: &App, at: &str) -> Rect {
    app.ui().rect_in_window(id(app, at)).unwrap().unwrap()
}

fn scroll_y(app: &App) -> i32 {
    let area = app.ui().widget_at::<ScrollArea>(&path(AREA)).unwrap();
    area.scroll_y()
}

/// Moves the pointer to the item and presses the left button
/// with these modifier keys held down.
fn press(app: &mut App, index: usize, modifiers: ModifiersState) {
    let window = id(app, WINDOW);
    app.modifiers_changed(window, modifiers).unwrap();
    let item = path(&item_path(index));
    move_mouse_to(app, &item);
    mouse_button(app, &item, ElementState::Pressed, MouseButton::Left);
}

/// Moves the pointer to the item.
fn drag_to(app: &mut App, index: usize) {
    move_mouse_to(app, &path(&item_path(index)));
}

/// Releases the left button and the modifier keys.
fn release(app: &mut App) {
    let list = path(LIST);
    mouse_button(app, &list, ElementState::Released, MouseButton::Left);
    let window = id(app, WINDOW);
    app.modifiers_changed(window, NO_MODIFIERS).unwrap();
}

fn click(app: &mut App, index: usize, modifiers: ModifiersState) {
    press(app, index, modifiers);
    release(app);
}

/// Clicks in the list below its last item.
fn click_below_items(app: &mut App, modifiers: ModifiersState) {
    let count = list(app).items().count();
    let last = rect(app, &item_path(count - 1));
    let pos = Point::new(last.left() + 5.ppx(), last.bottom() + 5.ppx());
    assert!(rect(app, BODY).contains(pos));
    let window = id(app, WINDOW);
    app.modifiers_changed(window, modifiers).unwrap();
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
    mouse_button(app, &path(LIST), ElementState::Pressed, MouseButton::Left);
    release(app);
}

/// Presses a key with these modifiers while the list has the focus.
/// Returns whether the list has consumed it.
fn key(app: &mut App, key: NamedKey, modifiers: ModifiersState) -> bool {
    let input = KeyboardInput::named(key, ElementState::Pressed).with_modifiers(modifiers);
    app.keyboard_input(&path(BODY), input).unwrap()
}

/// Presses the key that types this character.
fn type_char(app: &mut App, char: char) -> bool {
    let input = key_input(KeyCode::Char(char), ElementState::Pressed);
    app.keyboard_input(&path(BODY), input).unwrap()
}

/// Requests an accessibility action for the node of the widget at this path.
fn accessibility_action(app: &mut App, at: &str, action: accesskit::Action) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, at).as_u64()),
        data: None,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request).unwrap();
}

// Items and properties.

#[test]
fn setters_add_items_in_order() {
    let list = ListView::new()
        .with_item(ListItem::new(7, "Seven"))
        .unwrap()
        .with_items([ListItem::new(3, "Three"), ListItem::new(5, "Five")])
        .unwrap()
        .with_item(ListItem::new(1, String::from("One")))
        .unwrap();
    let items: Vec<(i32, &str)> = list
        .items()
        .map(|item| (*item.data(), item.text()))
        .collect();
    assert_eq!(items, [(7, "Seven"), (3, "Three"), (5, "Five"), (1, "One")]);
    assert!(!list.is_multi_selection());
    assert_eq!(list.current_item(), None);
    assert!(list.selection().is_empty());
    assert_eq!(list.current_index(), None);
    assert!(list.selected_indexes().is_empty());
}

#[test]
fn current_and_selection_are_found_by_value() {
    let list = || {
        let items = [("a", "A"), ("b", "B"), ("c", "C"), ("b", "B2")];
        let items = items.map(|(data, text)| ListItem::new(data, text));
        ListView::new().with_items(items).unwrap()
    };
    assert_eq!(list().with_current_item("c").current_index(), Some(2));
    // The first of the items with the same value is current; all of them are selected.
    assert_eq!(list().with_current_item("b").current_index(), Some(1));
    assert_eq!(list().with_current_item("x").current_index(), None);

    let selection = vec!["x", "c", "a"];
    let single = list().with_selection(selection.clone());
    assert_eq!(single.selected_indexes(), [0]);
    let multi = single.with_multi_selection(true);
    assert_eq!(multi.selected_indexes(), [0, 2]);
    let multi = multi.with_selection(vec!["b"]);
    assert_eq!(multi.selected_indexes(), [1, 3]);
    assert!(
        list()
            .with_selection(vec!["x"])
            .selected_indexes()
            .is_empty()
    );
}

#[test]
fn items_with_same_key_are_rejected() {
    let list = ListView::new()
        .with_item(ListItem::new(1, "One").with_key("a"))
        .unwrap();
    let error = list
        .clone()
        .with_item(ListItem::new(2, "Two").with_key("a"))
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
    let items = [ListItem::new(2, "Two"), ListItem::new(3, "Three")];
    let items = items.map(|item| item.with_key("b"));
    assert!(list.with_items(items).is_err());
}

#[test]
fn items_keep_their_keys() {
    let mut app = app_with(Host {
        keyed: true,
        ..Host::default()
    });
    assert_eq!(item_keys(&app), ["k0", "k1", "k2", "k3", "k4"]);
    let item = |app: &App, index: usize| item_at_path(app, &format!("{BODY}.k{index}")).clone();
    assert_eq!(item(&app, 2).text(), text(2));
    // The list finds the items by their keys.
    let third = path(&format!("{BODY}.k2"));
    move_mouse_to(&mut app, &third);
    mouse_button(&mut app, &third, ElementState::Pressed, MouseButton::Left);
    release(&mut app);
    assert!(item(&app, 2).is_selected() && item(&app, 2).common().is_current());
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert!(item(&app, 3).is_selected() && item(&app, 3).common().is_current());
    assert!(
        app.ui()
            .is_focused(id(&app, &format!("{BODY}.k3")))
            .unwrap()
    );
    assert_eq!(list(&app).current_index(), Some(3));
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, &format!("{BODY}.k0"), accesskit::Action::Select);
    assert_eq!(list(&app).selected_indexes(), [0]);
    // The other items keep their keys when an item is removed.
    change_host(&mut app, |host| host.count = 3);
    assert_eq!(item_keys(&app), ["k0", "k1", "k2"]);
}

#[test]
fn items_are_ordered_by_their_sorting_keys() {
    let mut app = app_with(Host {
        reversed: true,
        multi: true,
        ..Host::default()
    });
    // The keys follow the order in which the items were added.
    assert_eq!(item_keys(&app), ["#4", "#3", "#2", "#1", "#0"]);
    let texts: Vec<&str> = list(&app).items().map(|item| item.text()).collect();
    assert_eq!(texts, ["Cranberry", "Cherry", "Banana", "Apricot", "Apple"]);
    assert!(item(&app, 4).common().sorting_key().is_some());
    assert!(rect(&app, &item_path(4)).top() < rect(&app, &item_path(0)).top());
    // The keys and the indexes follow the order in which the items are shown.
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert_eq!(list(&app).current_item(), Some(&value(4)));
    assert_eq!(list(&app).current_index(), Some(0));
    assert!(item(&app, 4).common().is_current());
    assert!(key(&mut app, NamedKey::ArrowDown, SHIFT));
    assert_eq!(list(&app).selection(), &[value(4), value(3)]);
    assert_eq!(list(&app).selected_indexes(), [0, 1]);
    // So does the mouse: the item with the value 0 is the last one.
    click(&mut app, 0, SHIFT);
    assert_eq!(list(&app).selected_indexes(), [0, 1, 2, 3, 4]);
    assert_eq!(list(&app).current_index(), Some(4));
    assert!(key(&mut app, NamedKey::Home, NO_MODIFIERS));
    assert_eq!(list(&app).selection(), &[value(4)]);
    // The items are moved when the sorting keys change.
    let first = id(&app, &item_path(0));
    change_host(&mut app, |host| host.reversed = false);
    assert_eq!(item_keys(&app), ["#0", "#1", "#2", "#3", "#4"]);
    assert_eq!(id(&app, &item_path(0)), first);
    assert_eq!(shown(&app), (Some(4), vec![4]));
}

#[test]
fn list_builds_item_for_each_item_in_scroll_area() {
    let app = app_with(Host::default());
    assert_eq!(item_keys(&app), ["#0", "#1", "#2", "#3", "#4"]);
    for index in 0..5 {
        assert_eq!(item(&app, index).text(), text(index));
    }
    assert_eq!(shown(&app), (None, vec![]));
    // The items are in a column, each as wide as the body.
    let body = rect(&app, BODY);
    let mut top = body.top();
    for index in 0..5 {
        let item = rect(&app, &item_path(index));
        assert_eq!((item.left(), item.right()), (body.left(), body.right()));
        assert_eq!(item.top(), top);
        top = item.bottom();
    }
}

#[test]
fn items_show_specified_current_and_selection() {
    let mut app = app_with(Host {
        mode: Mode::Specified,
        multi: true,
        current: Some(value(3)),
        selection: vec![value(4), value(1), 999],
        ..Host::default()
    });
    assert_eq!(shown(&app), (Some(3), vec![1, 4]));
    change_host(&mut app, |host| {
        host.current = Some(value(0));
        host.selection = vec![value(0)];
    });
    assert_eq!(shown(&app), (Some(0), vec![0]));
    // Only one item is shown as selected when only one can be.
    change_host(&mut app, |host| {
        host.multi = false;
        host.selection = vec![value(2), value(1)];
    });
    assert_eq!(shown(&app), (Some(0), vec![1]));
    // The changes that the owner makes are reported, but nothing is requested.
    assert_eq!(
        take_log(&mut app),
        ["current Some(0)", "selection [0]", "selection [20, 10]"]
    );
}

#[test]
fn items_that_are_removed_are_not_current_or_selected() {
    let mut app = app_with(Host {
        mode: Mode::Bound,
        multi: true,
        current: Some(value(4)),
        selection: vec![value(1), value(4)],
        ..Host::default()
    });
    assert_eq!(shown(&app), (Some(4), vec![1, 4]));
    change_host(&mut app, |host| host.count = 3);
    assert_eq!(shown(&app), (None, vec![1]));
    // The values stay until the user changes something.
    assert_eq!(host(&app).selection, [value(1), value(4)]);
    click(&mut app, 2, ctrl());
    assert_eq!(host(&app).selection, [value(1), value(2)]);
    assert_eq!(host(&app).current, Some(value(2)));
}

#[test]
fn preferred_size_of_list_follows_its_items() {
    let mut app = app_with(Host::default());
    let list = id(&app, LIST);
    // The list has its preferred size in the window: all the items are shown.
    let size = rect(&app, LIST).size();
    let (first, last, area) = (
        rect(&app, &item_path(0)),
        rect(&app, &item_path(4)),
        rect(&app, AREA),
    );
    assert_eq!((first.top(), last.bottom()), (area.top(), area.bottom()));
    assert_eq!(first.size().x(), area.size().x());
    // The frame of the list.
    assert_eq!(
        size,
        Size::new(area.size().x() + 2.ppx(), area.size().y() + 2.ppx())
    );
    let (ui, system) = app.ui_and_system_mut();
    assert_eq!(ui.size_hint(system, list, None).unwrap().preferred, size);

    change_host(&mut app, |host| host.count = 8);
    let (ui, system) = app.ui_and_system_mut();
    let hint = ui.size_hint(system, list, None).unwrap().preferred;
    let item_height = first.size().y().to_i32();
    assert_eq!(hint.y().to_i32(), size.y().to_i32() + 3 * item_height);
}

#[test]
fn min_size_of_list_follows_its_scroll_area() {
    let mut app = app_with(Host {
        count: 60,
        ..Host::default()
    });
    let (list, area) = (id(&app, LIST), id(&app, AREA));
    let (ui, system) = app.ui_and_system_mut();
    let area_min = ui.size_hint(system, area, None).unwrap().min;
    let list_min = ui.size_hint(system, list, None).unwrap().min;
    assert!(
        area_min.x() > 0.ppx() && area_min.y() > 0.ppx(),
        "{area_min:?}"
    );
    // The frame of the list.
    assert_eq!(
        list_min,
        Size::new(area_min.x() + 2.ppx(), area_min.y() + 2.ppx())
    );
}

#[test]
fn list_with_height_of_style_scrolls_its_items() {
    let app = app_with(Host::long());
    assert_eq!(rect(&app, LIST).size().y(), 150.ppx());
    assert!(rect(&app, &item_path(59)).bottom() > rect(&app, LIST).bottom());
}

// How the properties change.

#[test]
fn unspecified_list_changes_itself() {
    let mut app = app_with(Host::default());
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(2), vec![2]));
    assert_eq!(list(&app).current_item(), Some(&value(2)));
    assert_eq!(list(&app).selection(), &[value(2)]);
    assert_eq!(take_log(&mut app), ["current Some(20)", "selection [20]"]);
    // Nothing is reported when nothing changes.
    assert!(key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert!(take_log(&mut app).is_empty());
    // Only what has changed is reported.
    click(&mut app, 2, ctrl());
    assert_eq!(shown(&app), (Some(2), vec![]));
    assert_eq!(take_log(&mut app), ["selection []"]);
}

#[test]
fn specified_list_asks_its_owner() {
    let mut app = app_with(Host {
        mode: Mode::Specified,
        current: Some(value(0)),
        selection: vec![value(0)],
        ..Host::default()
    });
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(
        take_log(&mut app),
        ["current requested Some(20)", "selection requested [20]"]
    );
    assert_eq!(shown(&app), (Some(0), vec![0]));
    // The owner does what was asked.
    change_host(&mut app, |host| {
        host.current = Some(value(2));
        host.selection = vec![value(2)];
    });
    assert_eq!(shown(&app), (Some(2), vec![2]));
    assert_eq!(take_log(&mut app), ["current Some(20)", "selection [20]"]);
}

#[test]
fn bound_list_changes_fields_of_owner() {
    let mut app = app_with(Host {
        mode: Mode::Bound,
        multi: true,
        ..Host::default()
    });
    assert_eq!(shown(&app), (None, vec![]));
    click(&mut app, 3, NO_MODIFIERS);
    click(&mut app, 1, ctrl());
    assert_eq!(host(&app).current, Some(value(1)));
    // The selection is in the order of the items.
    assert_eq!(host(&app).selection, [value(1), value(3)]);
    assert_eq!(shown(&app), (Some(1), vec![1, 3]));
    change_host(&mut app, |host| host.selection = vec![value(4)]);
    assert_eq!(shown(&app), (Some(1), vec![4]));
}

// Mouse.

#[test]
fn click_selects_only_clicked_item() {
    for host in [Host::default(), Host::multi()] {
        let mut app = app_with(host);
        click(&mut app, 1, NO_MODIFIERS);
        assert_eq!(shown(&app), (Some(1), vec![1]));
        click(&mut app, 4, NO_MODIFIERS);
        assert_eq!(shown(&app), (Some(4), vec![4]));
    }
}

#[test]
fn item_is_selected_by_press() {
    let mut app = app_with(Host::default());
    press(&mut app, 1, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(1), vec![1]));
    release(&mut app);
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn click_with_ctrl_toggles_items_of_multi_selection() {
    let mut app = app_with(Host::multi());
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 3, ctrl());
    assert_eq!(shown(&app), (Some(3), vec![1, 3]));
    click(&mut app, 0, ctrl());
    assert_eq!(shown(&app), (Some(0), vec![0, 1, 3]));
    click(&mut app, 1, ctrl());
    assert_eq!(shown(&app), (Some(1), vec![0, 3]));
}

#[test]
fn click_with_shift_selects_range_of_multi_selection() {
    let mut app = app_with(Host::multi());
    click(&mut app, 3, NO_MODIFIERS);
    click(&mut app, 1, SHIFT);
    assert_eq!(shown(&app), (Some(1), vec![1, 2, 3]));
    click(&mut app, 4, SHIFT);
    assert_eq!(shown(&app), (Some(4), vec![3, 4]));
    // With both modifiers, the range is added.
    click(&mut app, 0, ctrl());
    click(&mut app, 1, ctrl() | SHIFT);
    assert_eq!(shown(&app), (Some(1), vec![0, 1, 3, 4]));
}

#[test]
fn modifiers_of_click_in_single_selection() {
    let mut app = app_with(Host::default());
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 3, SHIFT);
    assert_eq!(shown(&app), (Some(3), vec![3]));
    click(&mut app, 3, ctrl());
    assert_eq!(shown(&app), (Some(3), vec![]));
    click(&mut app, 2, ctrl());
    assert_eq!(shown(&app), (Some(2), vec![2]));
}

#[test]
fn click_with_other_modifiers_does_nothing() {
    let mut app = app_with(Host::multi());
    click(&mut app, 1, NO_MODIFIERS);
    for modifiers in [
        ModifiersState::ALT,
        other_modifier(),
        ctrl() | ModifiersState::ALT,
    ] {
        click(&mut app, 3, modifiers);
        assert_eq!(shown(&app), (Some(1), vec![1]), "{modifiers:?}");
    }
}

#[test]
fn other_buttons_do_nothing() {
    let mut app = app_with(Host::default());
    let item = path(&item_path(1));
    move_mouse_to(&mut app, &item);
    for other in [MouseButton::Right, MouseButton::Middle] {
        mouse_button(&mut app, &item, ElementState::Pressed, other);
        mouse_button(&mut app, &item, ElementState::Released, other);
    }
    assert_eq!(shown(&app), (None, vec![]));
}

#[test]
fn dragging_selects_range_of_multi_selection() {
    let mut app = app_with(Host::multi());
    click(&mut app, 0, NO_MODIFIERS);
    press(&mut app, 2, NO_MODIFIERS);
    drag_to(&mut app, 4);
    assert_eq!(shown(&app), (Some(4), vec![2, 3, 4]));
    drag_to(&mut app, 1);
    assert_eq!(shown(&app), (Some(1), vec![1, 2]));
    release(&mut app);
    // The pointer doesn't select anything after the release.
    drag_to(&mut app, 4);
    assert_eq!(shown(&app), (Some(1), vec![1, 2]));
}

#[test]
fn dragging_below_items_selects_up_to_last_item() {
    let mut app = app_with(Host::multi());
    press(&mut app, 2, NO_MODIFIERS);
    let last = rect(&app, &item_path(4));
    let pos = Point::new(last.left() + 5.ppx(), last.bottom() + 5.ppx());
    let window = id(&app, WINDOW);
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
    assert_eq!(shown(&app), (Some(4), vec![2, 3, 4]));
    release(&mut app);
}

#[test]
fn dragging_moves_single_selection() {
    let mut app = app_with(Host::default());
    press(&mut app, 2, NO_MODIFIERS);
    drag_to(&mut app, 4);
    assert_eq!(shown(&app), (Some(4), vec![4]));
    release(&mut app);
}

#[test]
fn dragging_after_press_with_ctrl_selects_nothing() {
    let mut app = app_with(Host::multi());
    click(&mut app, 0, NO_MODIFIERS);
    press(&mut app, 2, ctrl());
    drag_to(&mut app, 4);
    assert_eq!(shown(&app), (Some(2), vec![0, 2]));
    release(&mut app);
}

#[test]
fn click_below_items_clears_multi_selection() {
    let mut app = app_with(Host::multi().tall());
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 3, ctrl());
    click_below_items(&mut app, ctrl());
    assert_eq!(shown(&app), (Some(3), vec![1, 3]));
    click_below_items(&mut app, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(3), vec![]));
}

#[test]
fn click_below_items_keeps_single_selection() {
    let mut app = app_with(Host::default().tall());
    click(&mut app, 1, NO_MODIFIERS);
    click_below_items(&mut app, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn double_click_activates_item() {
    let mut app = app_with(Host::default());
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(take_log(&mut app), ["current Some(20)", "selection [20]"]);
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(take_log(&mut app), ["activated 20"]);
    assert_eq!(shown(&app), (Some(2), vec![2]));
}

#[test]
fn double_click_with_modifier_does_not_activate_item() {
    let mut app = app_with(Host::multi());
    click(&mut app, 2, ctrl());
    click(&mut app, 2, ctrl());
    assert_eq!(shown(&app), (Some(2), vec![]));
    assert!(
        !take_log(&mut app)
            .iter()
            .any(|event| event.starts_with("activated"))
    );
}

#[test]
fn click_gives_focus_to_list_and_current_item_shows_it() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    let after = id(&app, AFTER);
    app.set_focus(after, FocusReason::Request).unwrap();
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BODY)));
    let focused: Vec<usize> = (0..5)
        .filter(|index| app.ui().is_focused(id(&app, &item_path(*index))).unwrap())
        .collect();
    assert_eq!(focused, [2]);
    // Making an item current doesn't take the focus from the list.
    key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BODY)));
    assert!(app.ui().is_focused(id(&app, &item_path(3))).unwrap());
}

#[test]
fn disabled_list_ignores_user() {
    let mut app = app_with(Host {
        disabled: true,
        ..Host::default()
    });
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 1, NO_MODIFIERS);
    let window = id(&app, WINDOW);
    let down = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Pressed);
    app.window_keyboard_input(window, down).unwrap();
    assert_eq!(shown(&app), (None, vec![]));
    assert!(take_log(&mut app).is_empty());
    assert_ne!(app.ui().focused_widget(window), Some(id(&app, BODY)));
}

// Disabled items.

fn host_with_disabled_items(multi: bool) -> Host {
    Host {
        multi,
        disabled_items: vec![0, 2],
        ..Host::default()
    }
}

#[test]
fn disabled_items_are_disabled_widgets() {
    let mut app = app_with(host_with_disabled_items(false));
    let enabled: Vec<bool> = (0..5)
        .map(|index| app.ui().is_enabled(id(&app, &item_path(index))).unwrap())
        .collect();
    assert_eq!(enabled, [false, true, false, true, true]);
    change_host(&mut app, |host| host.disabled_items = vec![1]);
    let enabled: Vec<bool> = (0..5)
        .map(|index| app.ui().is_enabled(id(&app, &item_path(index))).unwrap())
        .collect();
    assert_eq!(enabled, [true, false, true, true, true]);
    click(&mut app, 1, NO_MODIFIERS);
    assert_eq!(shown(&app), (None, vec![]));
    click(&mut app, 0, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(0), vec![0]));
}

#[test]
fn mouse_does_nothing_on_disabled_item() {
    let mut app = app_with(host_with_disabled_items(true));
    click(&mut app, 2, NO_MODIFIERS);
    click(&mut app, 2, NO_MODIFIERS);
    click(&mut app, 0, ctrl());
    click(&mut app, 0, SHIFT);
    assert_eq!(shown(&app), (None, vec![]));
    assert!(take_log(&mut app).is_empty());
    // The selection is not cleared either.
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 2, NO_MODIFIERS);
    assert_eq!(shown(&app), (Some(1), vec![1]));
    // The pointer doesn't select the items after a press on a disabled item.
    press(&mut app, 2, NO_MODIFIERS);
    drag_to(&mut app, 4);
    release(&mut app);
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn ranges_leave_disabled_items_out() {
    let mut app = app_with(host_with_disabled_items(true));
    click(&mut app, 1, NO_MODIFIERS);
    click(&mut app, 4, SHIFT);
    assert_eq!(shown(&app), (Some(4), vec![1, 3, 4]));
    assert_eq!(list(&app).selection(), &[value(1), value(3), value(4)]);

    click(&mut app, 4, NO_MODIFIERS);
    assert!(key(&mut app, NamedKey::Home, SHIFT));
    assert_eq!(shown(&app), (Some(1), vec![1, 3, 4]));

    // Nothing changes while the pointer is over a disabled item.
    press(&mut app, 1, NO_MODIFIERS);
    drag_to(&mut app, 2);
    assert_eq!(shown(&app), (Some(1), vec![1]));
    drag_to(&mut app, 3);
    assert_eq!(shown(&app), (Some(3), vec![1, 3]));
    drag_to(&mut app, 0);
    assert_eq!(shown(&app), (Some(3), vec![1, 3]));
    release(&mut app);

    let select_all = shortcut_press(&standard_shortcuts().select_all);
    assert!(app.keyboard_input(&path(BODY), select_all).unwrap());
    assert_eq!(shown(&app), (Some(3), vec![1, 3, 4]));
}

#[test]
fn keys_skip_disabled_items() {
    let mut app = app_with(host_with_disabled_items(false));
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(3), vec![3]));
    assert!(key(&mut app, NamedKey::ArrowUp, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    // The keys are consumed when there is nowhere to move.
    assert!(key(&mut app, NamedKey::ArrowUp, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    assert!(key(&mut app, NamedKey::End, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(4), vec![4]));
    assert!(key(&mut app, NamedKey::Home, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    assert!(key(&mut app, NamedKey::PageDown, ctrl()));
    assert_eq!(shown(&app), (Some(4), vec![1]));
    assert!(key(&mut app, NamedKey::PageUp, ctrl()));
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn typed_text_skips_disabled_items() {
    let mut app = app_with(host_with_disabled_items(false));
    assert!(type_char(&mut app, 'a'));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    advance_time(&mut app, RESET_INTERVAL + Duration::from_millis(1));
    assert!(type_char(&mut app, 'b'));
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn focus_from_tab_key_makes_first_enabled_item_current() {
    let mut app = app_with(host_with_disabled_items(false));
    let (body, after) = (id(&app, BODY), id(&app, AFTER));
    app.set_focus(after, FocusReason::Request).unwrap();
    app.set_focus(body, FocusReason::Keyboard).unwrap();
    assert_eq!(shown(&app), (Some(1), vec![]));

    let mut app = app_with(Host {
        disabled_items: vec![0, 1],
        count: 2,
        ..Host::default()
    });
    let (body, after) = (id(&app, BODY), id(&app, AFTER));
    app.set_focus(after, FocusReason::Request).unwrap();
    app.set_focus(body, FocusReason::Keyboard).unwrap();
    assert_eq!(shown(&app), (None, vec![]));
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (None, vec![]));
}

#[test]
fn disabled_item_chosen_by_owner_is_shown_but_user_cannot_act_on_it() {
    let mut app = app_with(Host {
        mode: Mode::Bound,
        multi: true,
        current: Some(value(2)),
        selection: vec![value(2), value(3)],
        ..host_with_disabled_items(true)
    });
    assert_eq!(shown(&app), (Some(2), vec![2, 3]));
    // The list keeps the focus itself: a disabled item doesn't receive the keys.
    let window = id(&app, WINDOW);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BODY)));
    assert!(!app.ui().is_focused(id(&app, &item_path(2))).unwrap());
    assert!(!key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert!(!key(&mut app, NamedKey::Space, ctrl()));
    assert!(!key(&mut app, NamedKey::Enter, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(2), vec![2, 3]));
    assert!(take_log(&mut app).is_empty());
    // It stays selected when other items are added to the selection.
    click(&mut app, 4, ctrl());
    assert_eq!(shown(&app), (Some(4), vec![2, 3, 4]));
    // The keys move from it through the window, as the user sees them.
    change_host(&mut app, |host| host.current = Some(value(2)));
    let down = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Pressed);
    app.window_keyboard_input(window, down).unwrap();
    assert_eq!(shown(&app), (Some(3), vec![3]));
    assert!(app.ui().is_focused(id(&app, &item_path(3))).unwrap());
}

#[test]
fn accessibility_actions_do_nothing_on_disabled_item() {
    let mut app = app_with(host_with_disabled_items(true));
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let disabled: Vec<bool> = (0..5)
        .map(|index| {
            let start = format!("{}: ListBoxOption", item_path(index));
            let line = tree.lines().find(|line| line.starts_with(&start)).unwrap();
            line.contains(" disabled ")
        })
        .collect();
    assert_eq!(disabled, [true, false, true, false, false], "{tree}");
    for action in [
        accesskit::Action::Click,
        accesskit::Action::Select,
        accesskit::Action::AddToSelection,
    ] {
        accessibility_action(&mut app, &item_path(2), action);
    }
    assert_eq!(shown(&app), (None, vec![]));
    assert!(take_log(&mut app).is_empty());
}

// Keyboard.

#[test]
fn keys_move_current_item_and_select_it() {
    for host in [Host::default(), Host::multi()] {
        let mut app = app_with(host);
        click(&mut app, 1, NO_MODIFIERS);
        assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(2), vec![2]));
        assert!(key(&mut app, NamedKey::End, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(4), vec![4]));
        // The keys are consumed at the ends of the list too.
        assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(4), vec![4]));
        assert!(key(&mut app, NamedKey::ArrowUp, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(3), vec![3]));
        assert!(key(&mut app, NamedKey::Home, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(0), vec![0]));
        assert!(key(&mut app, NamedKey::ArrowUp, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(0), vec![0]));
    }
}

#[test]
fn keys_without_current_item_start_at_end_of_list() {
    for (named, index) in [
        (NamedKey::ArrowDown, 0),
        (NamedKey::Home, 0),
        (NamedKey::PageDown, 0),
        (NamedKey::PageUp, 0),
        (NamedKey::ArrowUp, 4),
        (NamedKey::End, 4),
    ] {
        let mut app = app_with(Host::default());
        assert!(key(&mut app, named, NO_MODIFIERS));
        assert_eq!(shown(&app), (Some(index), vec![index]), "{named:?}");
    }
}

#[test]
fn keys_of_empty_list_are_consumed() {
    let mut app = app_with(Host {
        count: 0,
        multi: true,
        ..Host::default()
    });
    assert!(key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS));
    assert!(key(&mut app, NamedKey::End, SHIFT));
    assert!(!key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert!(!key(&mut app, NamedKey::Enter, NO_MODIFIERS));
    let select_all = shortcut_press(&standard_shortcuts().select_all);
    assert!(app.keyboard_input(&path(BODY), select_all).unwrap());
    assert!(type_char(&mut app, 'a'));
    assert!(take_log(&mut app).is_empty());
}

#[test]
fn keys_with_shift_select_range_of_multi_selection() {
    let mut app = app_with(Host::multi());
    click(&mut app, 2, NO_MODIFIERS);
    assert!(key(&mut app, NamedKey::ArrowDown, SHIFT));
    assert_eq!(shown(&app), (Some(3), vec![2, 3]));
    assert!(key(&mut app, NamedKey::Home, SHIFT));
    assert_eq!(shown(&app), (Some(0), vec![0, 1, 2]));
    assert!(key(&mut app, NamedKey::End, SHIFT));
    assert_eq!(shown(&app), (Some(4), vec![2, 3, 4]));
}

#[test]
fn keys_with_shift_select_one_item_of_single_selection() {
    let mut app = app_with(Host::default());
    click(&mut app, 2, NO_MODIFIERS);
    assert!(key(&mut app, NamedKey::ArrowDown, SHIFT));
    assert_eq!(shown(&app), (Some(3), vec![3]));
}

#[test]
fn arbitrary_items_are_selected_with_keys() {
    let mut app = app_with(Host::multi());
    click(&mut app, 0, NO_MODIFIERS);
    // With Ctrl, only the current item moves.
    assert!(key(&mut app, NamedKey::ArrowDown, ctrl()));
    assert!(key(&mut app, NamedKey::ArrowDown, ctrl()));
    assert_eq!(shown(&app), (Some(2), vec![0]));
    assert!(key(&mut app, NamedKey::Space, ctrl()));
    assert_eq!(shown(&app), (Some(2), vec![0, 2]));
    assert!(key(&mut app, NamedKey::End, ctrl()));
    assert!(key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(4), vec![0, 2, 4]));
    // Space doesn't deselect, Ctrl+Space does.
    assert!(key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(4), vec![0, 2, 4]));
    assert!(key(&mut app, NamedKey::Home, ctrl()));
    assert!(key(&mut app, NamedKey::Space, ctrl()));
    assert_eq!(shown(&app), (Some(0), vec![2, 4]));
    // The item that was toggled last is the anchor.
    assert!(key(&mut app, NamedKey::ArrowDown, SHIFT));
    assert_eq!(shown(&app), (Some(1), vec![0, 1]));
}

#[test]
fn space_selects_current_item_of_single_selection() {
    let mut app = app_with(Host::default());
    click(&mut app, 0, NO_MODIFIERS);
    assert!(key(&mut app, NamedKey::ArrowDown, ctrl()));
    assert_eq!(shown(&app), (Some(1), vec![0]));
    assert!(key(&mut app, NamedKey::Space, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    assert!(key(&mut app, NamedKey::Space, ctrl()));
    assert_eq!(shown(&app), (Some(1), vec![]));
    // Space with Shift is not a key of the list.
    assert!(!key(&mut app, NamedKey::Space, SHIFT));
}

#[test]
fn select_all_selects_all_items_of_multi_selection() {
    let select_all = || shortcut_press(&standard_shortcuts().select_all);
    let mut app = app_with(Host::multi());
    click(&mut app, 1, NO_MODIFIERS);
    assert!(app.keyboard_input(&path(BODY), select_all()).unwrap());
    assert_eq!(shown(&app), (Some(1), vec![0, 1, 2, 3, 4]));

    let mut app = app_with(Host::default());
    click(&mut app, 1, NO_MODIFIERS);
    assert!(!app.keyboard_input(&path(BODY), select_all()).unwrap());
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn enter_activates_current_item() {
    let mut app = app_with(Host::default());
    assert!(!key(&mut app, NamedKey::Enter, NO_MODIFIERS));
    click(&mut app, 3, NO_MODIFIERS);
    take_log(&mut app);
    assert!(key(&mut app, NamedKey::Enter, NO_MODIFIERS));
    assert_eq!(take_log(&mut app), ["activated 30"]);
    assert!(!key(&mut app, NamedKey::Enter, SHIFT));
    assert!(!key(&mut app, NamedKey::Enter, ctrl()));
    assert!(take_log(&mut app).is_empty());
}

#[test]
fn other_keys_are_not_consumed() {
    let mut app = app_with(Host::multi());
    click(&mut app, 2, NO_MODIFIERS);
    for named in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Tab,
        NamedKey::Escape,
    ] {
        assert!(!key(&mut app, named, NO_MODIFIERS), "{named:?}");
    }
    for modifiers in [
        ModifiersState::ALT,
        other_modifier(),
        ctrl() | ModifiersState::ALT,
    ] {
        assert!(
            !key(&mut app, NamedKey::ArrowDown, modifiers),
            "{modifiers:?}"
        );
    }
    let released = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Released);
    assert!(!app.keyboard_input(&path(BODY), released).unwrap());
    assert_eq!(shown(&app), (Some(2), vec![2]));
}

#[test]
fn page_keys_move_by_shown_items() {
    let mut app = app_with(Host::long());
    let item_height = rect(&app, &item_path(0)).size().y().to_i32();
    let shown_items = usize::try_from(rect(&app, AREA).size().y().to_i32() / item_height).unwrap();
    assert!(shown_items > 3 && shown_items < 30, "{shown_items}");
    let step = shown_items - 1;
    click(&mut app, 1, NO_MODIFIERS);
    assert!(key(&mut app, NamedKey::PageDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1 + step), vec![1 + step]));
    assert!(key(&mut app, NamedKey::PageDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1 + 2 * step), vec![1 + 2 * step]));
    assert!(key(&mut app, NamedKey::PageUp, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(1 + step), vec![1 + step]));
    assert!(key(&mut app, NamedKey::PageUp, NO_MODIFIERS));
    assert!(key(&mut app, NamedKey::PageUp, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(0), vec![0]));
    assert!(key(&mut app, NamedKey::End, NO_MODIFIERS));
    assert!(key(&mut app, NamedKey::PageDown, NO_MODIFIERS));
    assert_eq!(shown(&app), (Some(59), vec![59]));
}

#[test]
fn list_is_scrolled_to_current_item() {
    let mut app = app_with(Host::long());
    let is_shown = |app: &App, index: usize| {
        let (item, area) = (rect(app, &item_path(index)), rect(app, AREA));
        item.top() >= area.top() && item.bottom() <= area.bottom()
    };
    assert_eq!(scroll_y(&app), 0);
    assert!(key(&mut app, NamedKey::End, NO_MODIFIERS));
    assert!(scroll_y(&app) > 0);
    assert!(is_shown(&app, 59));
    assert!(key(&mut app, NamedKey::PageUp, NO_MODIFIERS));
    let current = shown(&app).0.unwrap();
    assert!(is_shown(&app, current), "{current}");
    assert!(key(&mut app, NamedKey::Home, ctrl()));
    assert_eq!(scroll_y(&app), 0);
    assert!(type_char(&mut app, 'i'));
    assert_eq!(shown(&app).0, Some(5));
    assert!(is_shown(&app, 5));
}

#[test]
fn list_is_not_scrolled_when_owner_changes_current_item() {
    let mut app = app_with(Host {
        mode: Mode::Bound,
        ..Host::long()
    });
    change_host(&mut app, |host| host.current = Some(value(59)));
    assert_eq!(shown(&app).0, Some(59));
    assert_eq!(scroll_y(&app), 0);
}

#[test]
fn typed_text_moves_to_item_that_starts_with_it() {
    let mut app = app_with(Host::multi());
    click(&mut app, 0, NO_MODIFIERS);
    click(&mut app, 1, ctrl());
    assert!(type_char(&mut app, 'c'));
    assert_eq!(shown(&app), (Some(3), vec![3]));
    advance_time(&mut app, RESET_INTERVAL + Duration::from_millis(1));
    assert!(type_char(&mut app, 'C'));
    assert_eq!(shown(&app), (Some(4), vec![4]));
    advance_time(&mut app, RESET_INTERVAL + Duration::from_millis(1));
    assert!(type_char(&mut app, 'a'));
    assert!(type_char(&mut app, 'p'));
    assert!(type_char(&mut app, 'r'));
    assert_eq!(shown(&app), (Some(1), vec![1]));
    // A text that no item starts with is consumed too.
    advance_time(&mut app, RESET_INTERVAL + Duration::from_millis(1));
    assert!(type_char(&mut app, 'x'));
    assert_eq!(shown(&app), (Some(1), vec![1]));
}

#[test]
fn focus_from_tab_key_makes_first_item_current() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    let (body, after) = (id(&app, BODY), id(&app, AFTER));
    // The focus that the list has at start doesn't.
    assert_eq!(app.ui().focused_widget(window), Some(body));
    assert_eq!(shown(&app), (None, vec![]));
    app.set_focus(after, FocusReason::Request).unwrap();
    app.set_focus(body, FocusReason::Request).unwrap();
    assert_eq!(shown(&app), (None, vec![]));

    app.set_focus(after, FocusReason::Request).unwrap();
    app.set_focus(body, FocusReason::Keyboard).unwrap();
    assert_eq!(shown(&app), (Some(0), vec![]));
    assert_eq!(take_log(&mut app), ["current Some(0)"]);
    // The current item stays where it is.
    key(&mut app, NamedKey::ArrowDown, ctrl());
    app.set_focus(after, FocusReason::Request).unwrap();
    app.set_focus(body, FocusReason::Keyboard).unwrap();
    assert_eq!(shown(&app), (Some(1), vec![]));
}

#[test]
fn tab_key_stops_at_list_once() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    let (body, after) = (id(&app, BODY), id(&app, AFTER));
    click(&mut app, 2, NO_MODIFIERS);
    let tab = || KeyboardInput::named(NamedKey::Tab, ElementState::Pressed);
    app.window_keyboard_input(window, tab()).unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(after));
    app.window_keyboard_input(window, tab()).unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(body));
    assert_eq!(shown(&app), (Some(2), vec![2]));
}

// Size.

#[test]
fn list_takes_space_of_window() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    let old = rect(&app, LIST).size();
    let size = rect(&app, WINDOW).size();
    let larger = Size::new(size.x() + 50.ppx(), size.y() + 40.ppx());
    app.resized(window, Some(larger)).unwrap();
    let new = rect(&app, LIST).size();
    assert_eq!(new, Size::new(old.x() + 50.ppx(), old.y() + 40.ppx()));
    // The items are as wide as the list.
    assert_eq!(
        rect(&app, &item_path(0)).size().x(),
        rect(&app, AREA).size().x()
    );
}

// Assistive technologies.

#[test]
fn accessibility_tree_has_list_box_with_options() {
    let mut app = app_with(Host {
        count: 2,
        ..Host::default()
    });
    click(&mut app, 1, NO_MODIFIERS);
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [
        root,
        window,
        body,
        first,
        second,
        bar_x,
        bar_y,
        after,
        focus,
    ] = lines.as_slice()
    else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    // The list and its scroll area have no nodes; the scroll bars are not shown.
    assert!(
        window.ends_with(&format!("children=[{BODY}, {AREA}.1, {AREA}.2, .#0.z]")),
        "{window}"
    );
    assert!(
        body.starts_with(&format!("{BODY}: ListBox bounds="))
            && body.ends_with(&format!(" actions=[Focus] children=[{BODY}.#0, {BODY}.#1]"))
            && !body.contains("multiselectable"),
        "{body}"
    );
    // The current item takes the focus for the list.
    let actions = "Click, Select, AddToSelection, RemoveFromSelection]";
    assert!(
        first.starts_with(&format!("{BODY}.#0: ListBoxOption label=\"Apple\" bounds="))
            && first.ends_with(&format!(" selectable actions=[{actions}")),
        "{first}"
    );
    assert!(
        second.starts_with(&format!(
            "{BODY}.#1: ListBoxOption label=\"Apricot\" bounds="
        )) && second.ends_with(&format!(" selected actions=[Focus, {actions}")),
        "{second}"
    );
    for bar in [bar_x, bar_y] {
        assert!(bar.contains(": ScrollBar bounds="), "{bar}");
    }
    assert!(after.starts_with(".#0.z: Button"), "{after}");
    // The focus is on the current item.
    assert_eq!(*focus, format!("focus={BODY}.#1"));
}

#[test]
fn accessibility_tree_follows_list() {
    let mut app = app_with(Host::multi());
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    assert!(tree.contains(" multiselectable "), "{tree}");
    // The list itself has the focus while no item is current.
    assert!(tree.ends_with(&format!("focus={BODY}\n")), "{tree}");
    key(&mut app, NamedKey::ArrowDown, NO_MODIFIERS);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(&format!("{BODY}.#0: ListBoxOption label=\"Apple\""))
            && changes.contains(" selected actions="),
        "{changes}"
    );
    assert!(
        changes.ends_with(&format!("focus={BODY}.#0\n")),
        "{changes}"
    );
    key(&mut app, NamedKey::ArrowDown, ctrl());
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.ends_with(&format!("focus={BODY}.#1\n")),
        "{changes}"
    );
}

#[test]
fn arbitrary_items_are_selected_with_accessibility_actions() {
    let mut app = app_with(Host::multi());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, &item_path(1), accesskit::Action::Click);
    assert_eq!(shown(&app), (Some(1), vec![1]));
    accessibility_action(&mut app, &item_path(4), accesskit::Action::AddToSelection);
    accessibility_action(&mut app, &item_path(2), accesskit::Action::AddToSelection);
    assert_eq!(shown(&app), (Some(2), vec![1, 2, 4]));
    accessibility_action(
        &mut app,
        &item_path(1),
        accesskit::Action::RemoveFromSelection,
    );
    assert_eq!(shown(&app), (Some(1), vec![2, 4]));
    accessibility_action(&mut app, &item_path(0), accesskit::Action::Select);
    assert_eq!(shown(&app), (Some(0), vec![0]));
}

#[test]
fn accessibility_actions_of_single_selection() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, &item_path(1), accesskit::Action::Select);
    accessibility_action(&mut app, &item_path(3), accesskit::Action::AddToSelection);
    assert_eq!(shown(&app), (Some(3), vec![3]));
    accessibility_action(
        &mut app,
        &item_path(3),
        accesskit::Action::RemoveFromSelection,
    );
    assert_eq!(shown(&app), (Some(3), vec![]));
}

#[traced_test]
#[test]
fn list_box_has_no_accessibility_actions() {
    let mut app = app_with(Host::default());
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, BODY, accesskit::Action::Click);
    assert!(logs_contain("unsupported action of a list: Click"));
    assert_eq!(shown(&app), (None, vec![]));
}
