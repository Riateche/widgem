use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        input::FocusReason,
        key::KeyPath,
        style::{PseudoClasses, computed::ImageStyle},
        test_widgets::{
            KeyCode, accessibility_changes, accessibility_tree, advance_time, key_input,
            mouse_button, move_mouse_to, test_app_with_font, window_of,
        },
        tree::WidgetId,
        types::{PpxSuffix, Size},
        widgets::{MenuAction, Window},
    },
    derive_more::Debug,
    winit::{
        event::{DeviceId, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the dropdown built by `Host`.
const DROPDOWN: &str = ".#0.dropdown";
const TEXT: &str = ".#0.dropdown.text";
const ARROW: &str = ".#0.dropdown.arrow";
/// Path of the window of the popup.
const POPUP: &str = ".#0.dropdown.popup.#0";
/// Path of the widget that contains the items of the popup.
const POPUP_CONTENT: &str = ".#0.dropdown.popup.#0.scroll_area.0";

const RED: u32 = 0xFF0000;
const GREEN: u32 = 0x00FF00;
const BLUE: u32 = 0x0000FF;
const BLACK: u32 = 0;
/// A value that no item has.
const OTHER: u32 = 7;

/// Builds a window with a dropdown that is bound to `value`:
///
/// ```text
/// 0  Red
/// 1  Green
/// 2  Blue
/// 3  Black
/// ```
#[derive(Debug, Clone, Widget)]
struct Host {
    value: u32,
    items: Vec<(u32, &'static str)>,
    disabled: bool,
    /// Width of the dropdown in logical pixels, if it's fixed.
    width: Option<i32>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            value: GREEN,
            items: vec![
                (RED, "Red"),
                (GREEN, "Green"),
                (BLUE, "Blue"),
                (BLACK, "Black"),
            ],
            disabled: false,
            width: None,
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn with_value(value: u32) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    fn with_items(items: &[(u32, &'static str)]) -> Self {
        Self {
            items: items.to_vec(),
            ..Self::default()
        }
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut dropdown = Dropdown::new(ctx, bind!(self.value))
            .with_items(self.items.iter().copied())
            .with_enabled(!self.disabled);
        if let Some(width) = self.width {
            dropdown = dropdown.with_width(width.lpx());
        }
        let window = Window::new("test").with_child(dropdown.with_key("dropdown").arc())?;
        Ok(window.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn point(x: i32, y: i32) -> Point {
    Point::new(x.ppx(), y.ppx())
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

/// Creates an application whose window is at (100, 200) on the desktop.
fn app_with(host: Host) -> App {
    let mut app = test_app_with_font(host);
    let window = id(&app, WINDOW);
    app.window_moved(window, Some(point(100, 200))).unwrap();
    app
}

fn dropdown_app() -> App {
    app_with(Host::default())
}

fn value(app: &App) -> u32 {
    app.ui().widget_at::<Host>(&path("root")).unwrap().value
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

fn dropdown(app: &App) -> &Dropdown<u32> {
    app.ui().widget_at(&path(DROPDOWN)).unwrap()
}

fn is_open(app: &App) -> bool {
    let is_built = app.ui().find(&path(POPUP)).is_some();
    assert_eq!(dropdown(app).is_open(), is_built);
    is_built
}

fn shown_text(app: &App) -> String {
    let text = app.ui().widget_at::<Text>(&path(TEXT)).unwrap();
    text.text().to_owned()
}

/// Rect of the dropdown in its window.
fn dropdown_rect(app: &App) -> Rect {
    app.ui().rect_in_window(id(app, DROPDOWN)).unwrap().unwrap()
}

/// Returns the file name of the image that the stylesheet has chosen for the arrow.
fn arrow(app: &App) -> String {
    let style = app.ui().style_at::<ImageStyle>(&path(ARROW)).unwrap();
    style.content.as_ref().unwrap().path().to_owned()
}

/// Path of the item of the popup with this index.
fn item(index: usize) -> String {
    format!("{POPUP_CONTENT}.{index}")
}

/// Texts of the items of the popup.
fn popup_texts(app: &App) -> Vec<String> {
    let content = app.ui().node(id(app, POPUP_CONTENT)).unwrap();
    let items = content.children().values();
    items
        .map(|id| {
            let action = app.ui().widget(*id).unwrap();
            let action = action.downcast_ref::<MenuAction>().unwrap();
            action.text().to_owned()
        })
        .collect()
}

/// Indexes of the items of the popup that are marked as current.
fn popup_current(app: &App) -> Vec<String> {
    let content = app.ui().node(id(app, POPUP_CONTENT)).unwrap();
    let items = content.children().iter();
    items
        .filter(|(_, id)| app.ui().widget(**id).unwrap().common().is_current())
        .map(|(key, _)| key.to_string())
        .collect()
}

/// The path of the item of the popup that should be over the rect that the popup
/// is asked to cover, with that rect.
fn popup_over(app: &App) -> (Rect, String) {
    let PopupPositionRequest::OverRect { rect, item } = popup_position(app) else {
        panic!("{:?}", popup_position(app));
    };
    let popup = id(app, POPUP);
    let item_rect = app.ui().ref_rect_in_window(popup, item).unwrap();
    // The reference is looked up in the window of the popup only.
    assert_eq!(app.ui().ref_rect_in_window(id(app, WINDOW), item), None);
    let paths = (0..4).map(self::item);
    let mut found = paths.filter(|path| {
        let rect = app.ui().rect_in_window(id(app, path)).unwrap();
        rect == Some(item_rect)
    });
    let path = found.next().unwrap();
    assert_eq!(found.next(), None);
    (rect, path)
}

/// Position that the window of the popup is asked to have.
fn popup_position(app: &App) -> PopupPositionRequest {
    let window = app.ui().widget_at::<Window>(&path(POPUP)).unwrap();
    window.initial_position().unwrap()
}

fn press(app: &mut App) {
    mouse_button(
        app,
        &path(DROPDOWN),
        ElementState::Pressed,
        MouseButton::Left,
    );
}

fn release(app: &mut App) {
    mouse_button(
        app,
        &path(DROPDOWN),
        ElementState::Released,
        MouseButton::Left,
    );
}

/// Moves the mouse pointer to the dropdown, then presses and releases the left
/// mouse button.
fn click(app: &mut App) {
    move_mouse_to(app, &path(DROPDOWN));
    press(app);
    release(app);
}

/// Opens the popup with a click on the dropdown.
fn open(app: &mut App) {
    click(app);
    assert!(is_open(app));
}

/// Moves the mouse pointer to an item of the popup, then presses and releases
/// the left mouse button.
fn click_item(app: &mut App, index: usize) {
    let at = path(&item(index));
    move_mouse_to(app, &at);
    mouse_button(app, &at, ElementState::Pressed, MouseButton::Left);
    mouse_button(app, &at, ElementState::Released, MouseButton::Left);
}

fn pressed(key: NamedKey) -> KeyboardInput {
    KeyboardInput::named(key, ElementState::Pressed)
}

fn char_key(char: char) -> KeyboardInput {
    key_input(KeyCode::Char(char), ElementState::Pressed)
}

/// Sends a key event to the dropdown. Returns whether the dropdown has consumed it.
fn key(app: &mut App, input: KeyboardInput) -> bool {
    app.keyboard_input(&path(DROPDOWN), input).unwrap()
}

/// Sends a key event to the window of the popup.
fn popup_key(app: &mut App, input: KeyboardInput) {
    let window = id(app, POPUP);
    app.window_keyboard_input(window, input).unwrap();
}

/// The window of the popup becomes inactive, as it does when the user clicks elsewhere.
fn deactivate_popup(app: &mut App) {
    let window = id(app, POPUP);
    app.window_focus_changed(window, true).unwrap();
    app.window_focus_changed(window, false).unwrap();
}

fn is_active(app: &App) -> bool {
    dropdown(app)
        .pseudoclasses()
        .contains(PseudoClasses::ACTIVE)
}

// Items and the current item.

#[test]
fn shows_text_of_current_item() {
    let mut app = dropdown_app();
    assert_eq!(dropdown(&app).value(), &GREEN);
    assert_eq!(dropdown(&app).current_index(), Some(1));
    assert_eq!(dropdown(&app).current_text(), "Green");
    assert_eq!(shown_text(&app), "Green");

    change_host(&mut app, |host| host.value = BLACK);
    assert_eq!(dropdown(&app).current_index(), Some(3));
    assert_eq!(shown_text(&app), "Black");
}

#[test]
fn text_is_empty_when_no_item_has_value() {
    let mut app = app_with(Host::with_value(OTHER));
    assert_eq!(dropdown(&app).current_index(), None);
    assert_eq!(dropdown(&app).current_text(), "");
    assert_eq!(shown_text(&app), "");

    change_host(&mut app, |host| host.value = RED);
    assert_eq!(shown_text(&app), "Red");
    change_host(&mut app, |host| host.items.clear());
    assert_eq!(dropdown(&app).current_index(), None);
    assert_eq!(shown_text(&app), "");
}

/// Builds a dropdown with items added one by one and from an iterator.
#[derive(Debug, Clone, Default, Widget)]
struct Mixed {
    value: String,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Mixed {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let dropdown = Dropdown::new(ctx, bind!(self.value))
            .with_item("z".to_owned(), "Last letter")
            .with_items([("a".to_owned(), "First letter"), ("m".to_owned(), "Middle")])
            .with_item("b".to_owned(), String::from("Second letter"))
            .with_items(Vec::<(String, String)>::new());
        let window = Window::new("test").with_child(dropdown.with_key("dropdown").arc())?;
        Ok(window.arc().into())
    }
}

#[test]
fn items_are_kept_in_order_of_addition() {
    let app = test_app_with_font(Mixed::default());
    let dropdown = app
        .ui()
        .widget_at::<Dropdown<String>>(&path(DROPDOWN))
        .unwrap();
    let texts: Vec<&str> = dropdown
        .items()
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(
        texts,
        ["Last letter", "First letter", "Middle", "Second letter"]
    );
    let values: Vec<&str> = dropdown
        .items()
        .iter()
        .map(|(value, _)| value.as_str())
        .collect();
    assert_eq!(values, ["z", "a", "m", "b"]);
    assert_eq!(dropdown.current_index(), None);
}

#[test]
fn first_item_with_value_is_current() {
    let items = [(RED, "First"), (GREEN, "Second"), (GREEN, "Third")];
    let mut app = app_with(Host::with_items(&items));
    assert_eq!(dropdown(&app).current_index(), Some(1));
    assert_eq!(shown_text(&app), "Second");
    // The other item with this value can be chosen, but it doesn't become current.
    open(&mut app);
    click_item(&mut app, 2);
    assert_eq!(value(&app), GREEN);
    assert_eq!(shown_text(&app), "Second");
}

#[test]
fn update_takes_new_items_and_value() {
    let mut app = dropdown_app();
    change_host(&mut app, |host| {
        host.items = vec![(GREEN, "Verde"), (RED, "Rojo")];
    });
    assert_eq!(dropdown(&app).current_index(), Some(0));
    assert_eq!(shown_text(&app), "Verde");
    open(&mut app);
    assert_eq!(popup_texts(&app), ["Verde", "Rojo"]);
    // The items of an open popup follow the items of the dropdown.
    change_host(&mut app, |host| host.items.push((BLUE, "Azul")));
    assert!(is_open(&app));
    assert_eq!(popup_texts(&app), ["Verde", "Rojo", "Azul"]);
}

// Structure and appearance.

#[test]
fn builds_text_and_arrow() {
    let app = dropdown_app();
    let node = app.ui().node(id(&app, DROPDOWN)).unwrap();
    let keys: Vec<String> = node.children().keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["arrow", "sizer", "text"]);
    assert_eq!(arrow(&app), "dropdown_arrow.svg");
    assert!(!is_open(&app));
    assert!(!is_active(&app));
}

#[test]
fn arrow_is_right_of_text_and_inside() {
    let app = dropdown_app();
    let rect = |at: &str| app.ui().rect_in_window(id(&app, at)).unwrap().unwrap();
    let (whole, text, arrow) = (rect(DROPDOWN), rect(TEXT), rect(ARROW));
    assert!(whole.left() < text.left());
    assert!(text.right() <= arrow.left());
    assert!(arrow.right() < whole.right());
    assert!(whole.top() < text.top() && text.bottom() < whole.bottom());
    assert!(whole.top() < arrow.top() && arrow.bottom() < whole.bottom());
    assert_eq!(arrow.size(), Size::new(7.ppx(), 4.ppx()));
    // The arrow is in the middle vertically.
    let above = arrow.top() - whole.top();
    let below = whole.bottom() - arrow.bottom();
    assert!((above - below).to_i32().abs() <= 1, "{above:?} {below:?}");
}

#[test]
fn arrow_stays_at_right_edge_of_wide_dropdown() {
    let natural = dropdown_app();
    let natural_gap = dropdown_rect(&natural).right()
        - natural
            .ui()
            .rect_in_window(id(&natural, ARROW))
            .unwrap()
            .unwrap()
            .right();

    let app = app_with(Host {
        width: Some(300),
        ..Host::default()
    });
    let whole = dropdown_rect(&app);
    assert_eq!(whole.size_x(), 300.ppx());
    let arrow = app.ui().rect_in_window(id(&app, ARROW)).unwrap().unwrap();
    assert_eq!(whole.right() - arrow.right(), natural_gap);
}

#[test]
fn disabled_dropdown_has_another_arrow_and_ignores_input() {
    let mut app = app_with(Host {
        disabled: true,
        ..Host::default()
    });
    assert_eq!(arrow(&app), "dropdown_arrow_disabled.svg");
    click(&mut app);
    assert!(!is_open(&app));

    change_host(&mut app, |host| host.disabled = false);
    assert_eq!(arrow(&app), "dropdown_arrow.svg");
    open(&mut app);
}

#[test]
fn size_does_not_depend_on_current_item() {
    let items = [
        (RED, "Red"),
        (GREEN, "Green with a very long name"),
        (BLUE, ""),
    ];
    let mut app = app_with(Host::with_items(&items));
    let size = dropdown_rect(&app).size();
    for value in [RED, BLUE, OTHER] {
        change_host(&mut app, |host| host.value = value);
        assert_eq!(dropdown_rect(&app).size(), size, "{value}");
    }
    change_host(&mut app, |host| host.value = GREEN);
    assert_eq!(dropdown_rect(&app).size(), size);
}

#[test]
fn width_follows_widest_item() {
    let short = app_with(Host::with_items(&[(RED, "Red"), (GREEN, "Green")]));
    let long = app_with(Host::with_items(&[
        (RED, "Red"),
        (GREEN, "Green"),
        (BLUE, "Blue with a very long name"),
    ]));
    let (short, long) = (dropdown_rect(&short), dropdown_rect(&long));
    assert!(long.size_x() > short.size_x() + 50.ppx());
    // The height is the height of one line.
    assert_eq!(long.size_y(), short.size_y());

    let empty = app_with(Host::with_items(&[]));
    let empty = dropdown_rect(&empty);
    assert!(empty.size_x() < short.size_x());
    assert_eq!(empty.size_y(), short.size_y());
}

// The popup.

#[test]
fn press_opens_popup_over_dropdown() {
    let mut app = dropdown_app();
    move_mouse_to(&mut app, &path(DROPDOWN));
    press(&mut app);
    assert!(is_open(&app));
    assert!(is_active(&app));
    assert_eq!(popup_texts(&app), ["Red", "Green", "Blue", "Black"]);
    // The current item of the dropdown is the current item of the menu.
    assert_eq!(popup_current(&app), ["1"]);
    let popup = id(&app, POPUP);
    let focused = app.ui().focused_widget(popup).unwrap();
    assert_eq!(app.ui().path_of(focused).unwrap().to_string(), item(1));

    let rect = dropdown_rect(&app);
    let expected = Rect::from_pos_size(point(100, 200) + rect.top_left(), rect.size());
    // The current item is over the dropdown.
    assert_eq!(popup_over(&app), (expected, item(1)));
    let window = app.ui().widget_at::<Window>(&path(POPUP)).unwrap();
    assert!(window.is_mouse_popup());
    let style = AsRef::<Style>::as_ref(window);
    assert!(style.has_class("menu") && style.has_class("dropdown_popup"));

    // Releasing the button where it was pressed keeps the popup.
    release(&mut app);
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn rows_of_popup_are_as_tall_as_dropdown() {
    let mut app = dropdown_app();
    open(&mut app);
    let height = dropdown_rect(&app).size_y();
    for index in 0..4 {
        let rect = app.ui().rect_in_window(id(&app, &item(index))).unwrap();
        assert_eq!(rect.unwrap().size_y(), height, "{index}");
    }
}

#[test]
fn popup_without_current_item_is_over_dropdown_from_first_row() {
    let mut app = app_with(Host::with_value(OTHER));
    open(&mut app);
    assert_eq!(popup_current(&app), [""; 0]);
    assert_eq!(popup_over(&app).1, item(0));
}

#[test]
fn popup_opens_at_pointer_when_position_of_window_is_not_known() {
    let mut app = test_app_with_font(Host::default());
    open(&mut app);
    // The position of the pointer on the desktop is not known either.
    assert_eq!(
        popup_position(&app),
        PopupPositionRequest::AtPoint(Point::default())
    );
}

#[test]
fn press_closes_open_popup() {
    let mut app = dropdown_app();
    open(&mut app);
    press(&mut app);
    assert!(!is_open(&app));
    assert!(!is_active(&app));
    release(&mut app);
    assert!(!is_open(&app));
    assert_eq!(value(&app), GREEN);
    // The next press opens it again.
    advance_time(&mut app, Duration::from_secs(1));
    press(&mut app);
    assert!(is_open(&app));
}

#[test]
fn other_mouse_buttons_do_nothing() {
    let mut app = dropdown_app();
    move_mouse_to(&mut app, &path(DROPDOWN));
    for button in [MouseButton::Right, MouseButton::Middle] {
        mouse_button(&mut app, &path(DROPDOWN), ElementState::Pressed, button);
        mouse_button(&mut app, &path(DROPDOWN), ElementState::Released, button);
        assert!(!is_open(&app));
    }
}

#[test]
fn dropdown_without_items_does_not_open() {
    let mut app = app_with(Host::with_items(&[]));
    click(&mut app);
    assert!(!is_open(&app));
    assert!(!is_active(&app));
    assert!(key(
        &mut app,
        key_input(KeyCode::Space, ElementState::Pressed)
    ));
    assert!(!is_open(&app));
}

#[test]
fn clicking_item_chooses_it_and_closes_popup() {
    let mut app = dropdown_app();
    open(&mut app);
    click_item(&mut app, 2);
    assert!(!is_open(&app));
    assert!(!is_active(&app));
    assert_eq!(value(&app), BLUE);
    assert_eq!(shown_text(&app), "Blue");

    // The item that was chosen is current when the popup opens again.
    advance_time(&mut app, Duration::from_secs(1));
    open(&mut app);
    assert_eq!(popup_current(&app), ["2"]);
    // Choosing the current item changes nothing.
    click_item(&mut app, 2);
    assert!(!is_open(&app));
    assert_eq!(value(&app), BLUE);
}

#[test]
fn keys_of_popup_move_through_items_and_choose() {
    let mut app = dropdown_app();
    open(&mut app);
    popup_key(&mut app, pressed(NamedKey::ArrowDown));
    assert_eq!(popup_current(&app), ["2"]);
    popup_key(&mut app, pressed(NamedKey::ArrowDown));
    popup_key(&mut app, pressed(NamedKey::ArrowDown));
    assert_eq!(popup_current(&app), ["3"]);
    // The value doesn't change until an item is chosen.
    assert_eq!(value(&app), GREEN);
    popup_key(&mut app, pressed(NamedKey::ArrowUp));
    popup_key(&mut app, pressed(NamedKey::ArrowUp));
    popup_key(&mut app, pressed(NamedKey::ArrowUp));
    assert_eq!(popup_current(&app), ["0"]);
    popup_key(&mut app, key_input(KeyCode::Enter, ElementState::Pressed));
    assert!(!is_open(&app));
    assert_eq!(value(&app), RED);
}

#[test]
fn typing_in_popup_moves_to_item() {
    let mut app = dropdown_app();
    open(&mut app);
    popup_key(&mut app, char_key('b'));
    assert_eq!(popup_current(&app), ["2"]);
    // The same character again: the next item that starts with it.
    popup_key(&mut app, char_key('b'));
    assert_eq!(popup_current(&app), ["3"]);
    popup_key(&mut app, char_key('b'));
    assert_eq!(popup_current(&app), ["2"]);
    assert_eq!(value(&app), GREEN);
    assert!(is_open(&app));
    // A new search after a pause.
    advance_time(&mut app, Duration::from_secs(2));
    popup_key(&mut app, char_key('R'));
    assert_eq!(popup_current(&app), ["0"]);
    popup_key(&mut app, key_input(KeyCode::Space, ElementState::Pressed));
    assert!(!is_open(&app));
    assert_eq!(value(&app), RED);
}

#[test]
fn escape_closes_popup_without_choosing() {
    let mut app = dropdown_app();
    open(&mut app);
    popup_key(&mut app, pressed(NamedKey::ArrowDown));
    popup_key(&mut app, pressed(NamedKey::Escape));
    assert!(!is_open(&app));
    assert!(!is_active(&app));
    assert_eq!(value(&app), GREEN);

    // The dropdown handles the key itself if it receives it.
    advance_time(&mut app, Duration::from_secs(1));
    open(&mut app);
    assert!(key(&mut app, pressed(NamedKey::Escape)));
    assert!(!is_open(&app));
    // Other keys are left alone while the popup is open.
    advance_time(&mut app, Duration::from_secs(1));
    open(&mut app);
    assert!(!key(&mut app, pressed(NamedKey::ArrowDown)));
    assert!(!key(&mut app, char_key('b')));
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn popup_closes_when_its_window_becomes_inactive() {
    let mut app = dropdown_app();
    open(&mut app);
    deactivate_popup(&mut app);
    assert!(!is_open(&app));
    assert!(!is_active(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn press_that_closed_popup_does_not_open_it_again() {
    let mut app = dropdown_app();
    open(&mut app);
    // The press on the dropdown makes the window of the popup inactive first.
    deactivate_popup(&mut app);
    press(&mut app);
    assert!(!is_open(&app));
    release(&mut app);
    assert!(!is_open(&app));
    // Only that press is ignored.
    press(&mut app);
    assert!(is_open(&app));
    release(&mut app);

    // A press that comes later opens the popup.
    deactivate_popup(&mut app);
    advance_time(&mut app, REOPEN_GUARD + Duration::from_millis(1));
    press(&mut app);
    assert!(is_open(&app));
}

#[test]
fn press_after_popup_was_closed_with_pointer_elsewhere_opens_it() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    release(&mut app);
    // The pointer is over another item of the popup, which is not over the dropdown.
    move_mouse_to(&mut app, &path(&item(3)));
    popup_key(&mut app, pressed(NamedKey::Escape));
    assert!(!is_open(&app));
    move_mouse_to(&mut app, &path(DROPDOWN));
    press(&mut app);
    assert!(is_open(&app));
}

#[test]
fn press_shortly_after_popup_was_closed_with_pointer_over_dropdown_is_ignored_once() {
    let mut app = dropdown_app();
    open(&mut app);
    popup_key(&mut app, pressed(NamedKey::Escape));
    advance_time(&mut app, REOPEN_GUARD);
    press(&mut app);
    assert!(!is_open(&app));
    release(&mut app);
    press(&mut app);
    assert!(is_open(&app));
}

#[test]
fn mouse_wheel_does_not_change_value() {
    let mut app = dropdown_app();
    move_mouse_to(&mut app, &path(DROPDOWN));
    let window = id(&app, WINDOW);
    for y in [1.0, -1.0] {
        let delta = MouseScrollDelta::LineDelta(0.0, y);
        app.mouse_wheel(window, DeviceId::dummy(), delta, TouchPhase::Moved)
            .unwrap();
        assert_eq!(value(&app), GREEN);
        assert!(!is_open(&app));
    }
}

// Choosing an item by dragging the pointer from the dropdown.

/// Position of the centre of the widget at `at` on the desktop.
fn center_on_desktop(app: &App, at: &str) -> Point {
    let window = app.ui().widget(window_of(app, &path(at))).unwrap();
    let window = window.downcast_ref::<Window>().unwrap();
    let rect = app.ui().rect_in_window(id(app, at)).unwrap().unwrap();
    let center = Point::new(
        rect.left() + rect.size_x() / 2,
        rect.top() + rect.size_y() / 2,
    );
    window.inner_position().unwrap() + center
}

/// The OS reports a movement of the pointer to a position on the desktop
/// to the window of the dropdown.
fn drag_to(app: &mut App, on_desktop: Point) {
    let window = id(app, WINDOW);
    let pos = on_desktop - point(100, 200);
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

/// Presses the left mouse button on the dropdown. The OS places the window
/// of the popup where it's asked to.
fn press_and_place_popup(app: &mut App) {
    move_mouse_to(app, &path(DROPDOWN));
    press(app);
    assert!(is_open(app));
    let popup = id(app, POPUP);
    let size = app.ui().geometry(popup).unwrap().unwrap().size;
    let request = popup_position(app);
    let item_rect = request
        .item()
        .and_then(|item| app.ui().ref_rect_in_window(popup, item));
    let position = request.resolve(size, None, item_rect);
    app.window_moved(popup, Some(position)).unwrap();
}

#[test]
fn popup_covers_dropdown_with_current_item() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    // The OS window of the popup is also made as wide as the dropdown
    // (see `Window::initial_size`).
    assert_eq!(
        center_on_desktop(&app, &item(1)).y(),
        center_on_desktop(&app, DROPDOWN).y()
    );
    let on_desktop = |at: &str| {
        let rect = app.ui().rect_in_window(id(&app, at)).unwrap().unwrap();
        let window = app.ui().widget(window_of(&app, &path(at))).unwrap();
        let window = window.downcast_ref::<Window>().unwrap();
        window.inner_position().unwrap() + rect.top_left()
    };
    assert_eq!(on_desktop(&item(1)), on_desktop(DROPDOWN));
}

#[test]
fn dragging_to_item_and_releasing_chooses_it() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    let target = center_on_desktop(&app, &item(3));
    drag_to(&mut app, target);
    assert_eq!(popup_current(&app), ["3"]);
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
    release(&mut app);
    assert!(!is_open(&app));
    assert_eq!(value(&app), BLACK);
    // The dropdown doesn't hold the mouse anymore.
    assert_eq!(app.ui().mouse_grabber(id(&app, WINDOW)), None);
}

#[test]
fn dragging_through_items_makes_them_current() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    for index in [2, 3, 0] {
        let target = center_on_desktop(&app, &item(index));
        drag_to(&mut app, target);
        assert_eq!(popup_current(&app), [index.to_string()]);
    }
    // No item is current after the pointer leaves the popup.
    drag_to(&mut app, point(1000, 1000));
    assert_eq!(popup_current(&app), [""; 0]);
    assert!(is_open(&app));
    // Releasing the button outside of the popup chooses nothing.
    release(&mut app);
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
    // The popup works as usual after that.
    click_item(&mut app, 0);
    assert_eq!(value(&app), RED);
}

#[test]
fn small_movement_after_press_is_not_a_drag() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    // The pointer is over the current item of the popup, which covers the dropdown.
    let start = center_on_desktop(&app, DROPDOWN);
    drag_to(&mut app, start + point(3, -2));
    release(&mut app);
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn dragging_away_and_back_chooses_current_item() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    let start = center_on_desktop(&app, DROPDOWN);
    drag_to(&mut app, start + point(40, 0));
    drag_to(&mut app, start);
    assert_eq!(popup_current(&app), ["1"]);
    release(&mut app);
    assert!(!is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn drag_is_not_passed_to_popup_without_known_positions() {
    // The position of the window of the popup is not known.
    let mut app = dropdown_app();
    move_mouse_to(&mut app, &path(DROPDOWN));
    press(&mut app);
    drag_to(&mut app, point(150, 300));
    assert_eq!(popup_current(&app), ["1"]);
    release(&mut app);
    assert!(is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn movement_without_pressed_button_is_not_passed_to_popup() {
    let mut app = dropdown_app();
    press_and_place_popup(&mut app);
    release(&mut app);
    let target = center_on_desktop(&app, &item(3));
    drag_to(&mut app, target);
    assert_eq!(popup_current(&app), ["1"]);
}

// Keys of a closed dropdown.

fn named_key(key: NamedKey) -> KeyboardInput {
    pressed(key)
}

fn with_alt(key: NamedKey) -> KeyboardInput {
    pressed(key).with_modifiers(ModifiersState::ALT)
}

#[test]
fn key_actions_on_linux_and_windows() {
    let action = |input: &KeyboardInput| closed_key_action(input, false);
    assert_eq!(
        action(&named_key(NamedKey::ArrowUp)),
        Some(KeyAction::Previous)
    );
    assert_eq!(
        action(&named_key(NamedKey::PageUp)),
        Some(KeyAction::Previous)
    );
    assert_eq!(
        action(&named_key(NamedKey::ArrowDown)),
        Some(KeyAction::Next)
    );
    assert_eq!(
        action(&named_key(NamedKey::PageDown)),
        Some(KeyAction::Next)
    );
    assert_eq!(action(&named_key(NamedKey::Home)), Some(KeyAction::First));
    assert_eq!(action(&named_key(NamedKey::End)), Some(KeyAction::Last));
    assert_eq!(action(&named_key(NamedKey::F4)), Some(KeyAction::Open));
    assert_eq!(
        action(&with_alt(NamedKey::ArrowDown)),
        Some(KeyAction::Open)
    );
    assert_eq!(action(&with_alt(NamedKey::ArrowUp)), Some(KeyAction::Open));
    let space = key_input(KeyCode::Space, ElementState::Pressed);
    assert_eq!(action(&space), Some(KeyAction::Open));
}

#[test]
fn key_actions_on_macos() {
    let action = |input: &KeyboardInput| closed_key_action(input, true);
    for key in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::F4,
    ] {
        assert_eq!(action(&named_key(key)), Some(KeyAction::Open), "{key:?}");
    }
    assert_eq!(
        action(&with_alt(NamedKey::ArrowDown)),
        Some(KeyAction::Open)
    );
    assert_eq!(action(&named_key(NamedKey::Home)), Some(KeyAction::First));
    assert_eq!(action(&named_key(NamedKey::End)), Some(KeyAction::Last));
    let space = key_input(KeyCode::Space, ElementState::Pressed);
    assert_eq!(action(&space), Some(KeyAction::Open));
}

#[test]
fn keys_without_action() {
    for is_macos in [false, true] {
        let action = |input: &KeyboardInput| closed_key_action(input, is_macos);
        let enter = key_input(KeyCode::Enter, ElementState::Pressed);
        assert_eq!(action(&enter), None);
        for key in [
            NamedKey::Escape,
            NamedKey::Tab,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::F2,
        ] {
            assert_eq!(action(&named_key(key)), None, "{key:?}");
        }
        assert_eq!(action(&char_key('a')), None);
        // Releases.
        let release = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Released);
        assert_eq!(action(&release), None);
        let release = key_input(KeyCode::Space, ElementState::Released);
        assert_eq!(action(&release), None);
        // Other modifiers.
        for modifiers in [ModifiersState::CONTROL, ModifiersState::SUPER] {
            let input = named_key(NamedKey::ArrowDown).with_modifiers(modifiers);
            assert_eq!(action(&input), None);
            let input = key_input(KeyCode::Space, ElementState::Pressed).with_modifiers(modifiers);
            assert_eq!(action(&input), None);
        }
        assert_eq!(action(&with_alt(NamedKey::F4)), None);
    }
}

#[test]
fn up_and_down_keys() {
    let mut app = dropdown_app();
    let opens = cfg!(target_os = "macos");
    assert!(key(&mut app, pressed(NamedKey::ArrowDown)));
    if opens {
        // Like the native widget.
        assert!(is_open(&app));
        assert_eq!(value(&app), GREEN);
        return;
    }
    assert!(!is_open(&app));
    assert_eq!(value(&app), BLUE);
    assert_eq!(shown_text(&app), "Blue");
    assert!(key(&mut app, pressed(NamedKey::PageDown)));
    assert_eq!(value(&app), BLACK);
    // The last item stays.
    assert!(key(&mut app, pressed(NamedKey::ArrowDown)));
    assert_eq!(value(&app), BLACK);
    assert!(key(&mut app, pressed(NamedKey::ArrowUp)));
    assert!(key(&mut app, pressed(NamedKey::PageUp)));
    assert!(key(&mut app, pressed(NamedKey::ArrowUp)));
    assert_eq!(value(&app), RED);
    // The first item stays.
    assert!(key(&mut app, pressed(NamedKey::ArrowUp)));
    assert_eq!(value(&app), RED);
}

#[test]
fn up_and_down_keys_without_current_item() {
    if cfg!(target_os = "macos") {
        return;
    }
    let mut app = app_with(Host::with_value(OTHER));
    assert!(key(&mut app, pressed(NamedKey::ArrowUp)));
    assert_eq!(value(&app), OTHER);
    assert!(key(&mut app, pressed(NamedKey::ArrowDown)));
    assert_eq!(value(&app), RED);

    let mut app = app_with(Host::with_items(&[]));
    assert!(key(&mut app, pressed(NamedKey::ArrowDown)));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn home_and_end_keys() {
    let mut app = dropdown_app();
    assert!(key(&mut app, pressed(NamedKey::End)));
    assert_eq!(value(&app), BLACK);
    assert!(key(&mut app, pressed(NamedKey::Home)));
    assert_eq!(value(&app), RED);
    assert!(!is_open(&app));

    let mut app = app_with(Host::with_items(&[]));
    assert!(key(&mut app, pressed(NamedKey::End)));
    assert!(key(&mut app, pressed(NamedKey::Home)));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn keys_that_open_popup() {
    let keys = [
        key_input(KeyCode::Space, ElementState::Pressed),
        pressed(NamedKey::F4),
        with_alt(NamedKey::ArrowDown),
        with_alt(NamedKey::ArrowUp),
    ];
    for input in keys {
        let mut app = dropdown_app();
        assert!(key(&mut app, input.clone()), "{input:?}");
        assert!(is_open(&app), "{input:?}");
        assert!(is_active(&app));
        assert_eq!(popup_current(&app), ["1"]);
        assert_eq!(value(&app), GREEN);
        assert_eq!(popup_over(&app).1, item(1));
    }
}

#[test]
fn held_key_does_not_open_popup_again() {
    let mut app = dropdown_app();
    let repeat = key_input(KeyCode::Space, ElementState::Pressed).with_repeat(true);
    assert!(key(&mut app, repeat));
    assert!(!is_open(&app));
}

#[test]
fn keys_that_dropdown_does_not_handle() {
    let mut app = dropdown_app();
    let enter = key_input(KeyCode::Enter, ElementState::Pressed);
    assert!(!key(&mut app, enter));
    assert!(!key(&mut app, pressed(NamedKey::Tab)));
    assert!(!key(&mut app, pressed(NamedKey::Escape)));
    let ctrl_down = pressed(NamedKey::ArrowDown).with_modifiers(ModifiersState::CONTROL);
    assert!(!key(&mut app, ctrl_down));
    let ctrl_b = char_key('b').with_modifiers(ModifiersState::CONTROL);
    assert!(!key(&mut app, ctrl_b));
    let release = key_input(KeyCode::Space, ElementState::Released);
    assert!(!key(&mut app, release));
    assert!(!is_open(&app));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn typing_chooses_item() {
    let mut app = dropdown_app();
    assert!(key(&mut app, char_key('b')));
    assert_eq!(value(&app), BLUE);
    assert!(!is_open(&app));
    // "bla" without a pause.
    assert!(key(&mut app, char_key('l')));
    assert_eq!(value(&app), BLUE);
    assert!(key(&mut app, char_key('a')));
    assert_eq!(value(&app), BLACK);
    // A new search after a pause. The case is ignored.
    advance_time(&mut app, Duration::from_secs(2));
    assert!(key(&mut app, char_key('G')));
    assert_eq!(value(&app), GREEN);
    // No match: consumed, nothing changes.
    advance_time(&mut app, Duration::from_secs(2));
    assert!(key(&mut app, char_key('x')));
    assert_eq!(value(&app), GREEN);
}

#[test]
fn typing_same_character_goes_through_matches() {
    let mut app = dropdown_app();
    assert!(key(&mut app, char_key('b')));
    assert_eq!(value(&app), BLUE);
    assert!(key(&mut app, char_key('b')));
    assert_eq!(value(&app), BLACK);
    assert!(key(&mut app, char_key('b')));
    assert_eq!(value(&app), BLUE);
}

#[test]
fn focused_dropdown_receives_keys_of_window() {
    let mut app = dropdown_app();
    let (window, dropdown) = (id(&app, WINDOW), id(&app, DROPDOWN));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(dropdown, FocusReason::Keyboard).unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(dropdown));
    app.window_keyboard_input(window, pressed(NamedKey::End))
        .unwrap();
    assert_eq!(value(&app), BLACK);
    app.window_keyboard_input(window, char_key('r')).unwrap();
    assert_eq!(value(&app), RED);
}

#[test]
fn click_gives_dropdown_focus() {
    let mut app = dropdown_app();
    let (window, dropdown) = (id(&app, WINDOW), id(&app, DROPDOWN));
    app.window_focus_changed(window, true).unwrap();
    click(&mut app);
    assert_eq!(app.ui().focused_widget(window), Some(dropdown));
}

// Accessibility.

/// Requests an accessibility action for the node of the dropdown.
fn accessibility_action(
    app: &mut App,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) -> anyhow::Result<()> {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id(app, DROPDOWN).as_u64()),
        data,
    };
    let window = id(app, WINDOW);
    app.accessibility_action(window, request)
}

#[test]
fn dropdown_is_one_accessibility_node() {
    let mut app = dropdown_app();
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, dropdown, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    assert!(
        window.starts_with(".#0: Window label=\"test\"")
            && window.ends_with("children=[.#0.dropdown]"),
        "{window}"
    );
    // The texts and the image have no nodes.
    assert!(
        dropdown.starts_with(".#0.dropdown: ComboBox value=\"Green\" bounds=")
            && dropdown.ends_with(" expanded=false actions=[Focus, Click]"),
        "{dropdown}"
    );
    // The only widget of the window that can have the keyboard focus.
    assert_eq!(*focus, "focus=.#0.dropdown");
}

#[test]
fn accessibility_node_follows_value_and_popup() {
    let mut app = dropdown_app();
    accessibility_tree(&mut app, &path(WINDOW));
    change_host(&mut app, |host| host.value = BLUE);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(".#0.dropdown: ComboBox value=\"Blue\""),
        "{changes}"
    );
    open(&mut app);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" expanded=true "), "{changes}");

    change_host(&mut app, |host| host.disabled = true);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains(" disabled "), "{changes}");
}

#[test]
fn accessibility_actions_open_and_close_popup() {
    let mut app = dropdown_app();
    accessibility_tree(&mut app, &path(WINDOW));
    accessibility_action(&mut app, accesskit::Action::Click, None).unwrap();
    assert!(is_open(&app));
    assert_eq!(popup_current(&app), ["1"]);
    accessibility_action(&mut app, accesskit::Action::Click, None).unwrap();
    assert!(!is_open(&app));

    accessibility_action(&mut app, accesskit::Action::Expand, None).unwrap();
    assert!(is_open(&app));
    accessibility_action(&mut app, accesskit::Action::Expand, None).unwrap();
    assert!(is_open(&app));
    accessibility_action(&mut app, accesskit::Action::Collapse, None).unwrap();
    assert!(!is_open(&app));
    accessibility_action(&mut app, accesskit::Action::Collapse, None).unwrap();
    assert!(!is_open(&app));
    assert_eq!(value(&app), GREEN);
}
