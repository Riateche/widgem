use {
    super::*,
    crate::{
        app::App,
        bind::bind,
        input::{FocusReason, KeyboardInput},
        key::KeyPath,
        style::declaration::{Property, Value},
        test_widgets::{accessibility_tree, built_children, click_at, test_app_with_font},
        tree::WidgetId,
        types::{PpxSuffix, Size},
        widgets::{Button, Checkbox, Tab, Text, Window},
    },
    derive_more::Debug,
    winit::{event::ElementState, keyboard::NamedKey},
};

/// Path of the window built by `Host`.
const WINDOW: &str = ".#0";
/// Path of the tab view built by `Host`.
const VIEW: &str = ".#0.view";
const BAR: &str = ".#0.view.bar";
const PANE: &str = ".#0.view.pane";
/// Path of the button that `Host` builds after the tab view.
const AFTER: &str = ".#0.z";

const RED: u32 = 0xFF0000;
const GREEN: u32 = 0x00FF00;
const BLUE: u32 = 0x0000FF;
/// A value that no item has.
const OTHER: u32 = 7;

/// How `Host` provides `current_tab` of its tab view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    /// The tab view keeps the value.
    #[default]
    Unspecified,
    /// The host specifies `value` and handles the requests to change it.
    Specified,
    /// The host binds `value`.
    Bound,
}

/// Builds a window with a tab view followed by a button, and records the events
/// of the tab view. The page of each item is a button with the title of the item:
///
/// ```text
/// 0  Red
/// 1  Green
/// 2  Blue
/// ```
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct Host {
    mode: Mode,
    /// Whether the requests to change a specified value are ignored.
    read_only: bool,
    disabled: bool,
    /// Whether the tab bar can receive the focus, if it's not the default.
    tab_bar_focusable: Option<bool>,
    items: Vec<(u32, &'static str)>,
    /// The value of `current_tab`, unless it's unspecified.
    value: Option<u32>,
    /// The values that `current_tab_changed` was emitted with.
    changed: Vec<Option<u32>>,
    /// The values that `current_tab_change_requested` was emitted with.
    requested: Vec<Option<u32>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            read_only: false,
            disabled: false,
            tab_bar_focusable: None,
            items: vec![(RED, "Red"), (GREEN, "Green"), (BLUE, "Blue")],
            value: None,
            changed: Vec::new(),
            requested: Vec::new(),
            common: WidgetCommon::default(),
        }
    }
}

impl Host {
    fn with_mode(mode: Mode, value: Option<u32>) -> Self {
        Self {
            mode,
            value,
            ..Self::default()
        }
    }

    fn tab_changed(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        self.changed.push(event.into_data());
        Ok(())
    }

    fn change_requested(&mut self, event: Event<'_, Option<u32>>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.requested.push(value);
        if !self.read_only {
            self.value = value;
        }
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let items = self.items.iter();
        let mut view =
            TabView::new()
                .with_data_items(items.map(|(data, title)| {
                    TabViewItem::new(*data, *title, Button::new(*title).arc())
                }))
                .with_enabled(!self.disabled)
                .on_current_tab_changed(ctx, Self::tab_changed);
        if let Some(focusable) = self.tab_bar_focusable {
            view = view.with_tab_bar_focusable(focusable);
        }
        match self.mode {
            Mode::Unspecified => {}
            Mode::Specified => {
                view = view.on_current_tab_change_requested(ctx, Self::change_requested);
                if let Some(value) = self.value {
                    view = view.with_current_tab(value);
                }
            }
            Mode::Bound => view = view.bind_current_tab(ctx, bind!(self.value)),
        }
        let window = Window::new("test")
            .with_child(view.with_key("view").arc())?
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

fn app_with(host: Host) -> App {
    test_app_with_font(host)
}

fn host(app: &App) -> &Host {
    app.ui().widget_at::<Host>(&path("root")).unwrap()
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

fn view(app: &App) -> &TabView<u32> {
    app.ui().widget_at(&path(VIEW)).unwrap()
}

fn bar(app: &App) -> &TabBar<u32> {
    app.ui().widget_at(&path(BAR)).unwrap()
}

/// Path of the tab with this index.
fn tab_path(index: usize) -> String {
    format!("{BAR}.{index}")
}

/// Path of the content of the item with this index.
fn page_path(index: usize) -> String {
    format!("{PANE}.{index}.content")
}

/// The texts of the pages that are in the pane, in the order of their keys,
/// which are checked to be the indexes of the items.
fn pages(app: &App) -> Vec<String> {
    let pane = app.ui().node(id(app, PANE)).unwrap();
    let keys: Vec<String> = pane.children().keys().map(|key| key.to_string()).collect();
    let indexes: Vec<String> = (0..keys.len()).map(|index| index.to_string()).collect();
    assert_eq!(keys, indexes);
    (0..keys.len())
        .map(|index| {
            let page = app.ui().widget_at::<Button>(&path(&page_path(index)));
            page.unwrap().text().to_owned()
        })
        .collect()
}

/// Indexes of the items whose pages are displayed.
fn shown_pages(app: &App) -> Vec<usize> {
    let is_shown = |at: &str| !app.ui().inherited_style(id(app, at)).unwrap().is_hidden;
    let count = view(app).items().len();
    let shown = (0..count).filter(|index| is_shown(&page_path(*index)));
    shown.collect()
}

/// Index of the current item of the tab view. Checks that the tab bar has
/// the same current tab, that the pane contains the pages of all items
/// and that only the page of the current item is displayed.
fn current(app: &App) -> usize {
    let current = view(app).current_index().unwrap();
    assert_eq!(bar(app).current_index(), Some(current));
    let items = view(app).items().iter();
    let titles: Vec<String> = items.map(|item| item.title().to_owned()).collect();
    assert_eq!(pages(app), titles);
    assert_eq!(shown_pages(app), [current]);
    current
}

fn click(app: &mut App, index: usize) {
    click_at(app, &path(&tab_path(index)));
}

fn pressed(key: NamedKey) -> KeyboardInput {
    KeyboardInput::named(key, ElementState::Pressed)
}

/// Sends a key event to the window.
fn window_key(app: &mut App, key: NamedKey) {
    let window = id(app, WINDOW);
    app.window_keyboard_input(window, pressed(key)).unwrap();
}

/// Makes the window active and gives the tab bar the keyboard focus.
fn focus_bar(app: &mut App) {
    let (window, bar) = (id(app, WINDOW), id(app, BAR));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(bar, FocusReason::Keyboard).unwrap();
}

fn label(text: &str) -> WidgetArc {
    Text::new().with_text(text).arc()
}

/// The values and the titles of the items of a tab view.
fn items_of<T: ItemValue + Copy>(view: &TabView<T>) -> Vec<(T, &str)> {
    let items = view.items().iter();
    items.map(|item| (*item.data(), item.title())).collect()
}

// Items.

#[test]
fn item_has_data_title_and_content() {
    let content = label("Page");
    let item = TabViewItem::new(RED, "Red", content.clone());
    assert_eq!(*item.data(), RED);
    assert_eq!(item.title(), "Red");
    assert!(item.content().ptr_eq(&content));

    assert_eq!(item, item.clone());
    assert_eq!(
        item,
        TabViewItem::new(RED, String::from("Red"), content.clone())
    );
    assert_ne!(item, TabViewItem::new(GREEN, "Red", content.clone()));
    assert_ne!(item, TabViewItem::new(RED, "Green", content));
    // The same widget built again is another content.
    assert_ne!(item, TabViewItem::new(RED, "Red", label("Page")));
}

#[test]
fn new_tab_view_is_empty() {
    let view = TabView::<u32>::new();
    assert!(view.items().is_empty());
    assert_eq!(view.current_tab(), None);
    assert_eq!(view.current_index(), None);
    assert!(!view.items.is_specified());
    assert!(!view.current_tab.is_specified());
    assert!(view.is_tab_bar_focusable());
    assert!(!view.with_tab_bar_focusable(false).is_tab_bar_focusable());
}

#[test]
fn values_of_items_are_their_indexes_by_default() {
    let (general, advanced) = (label("General page"), label("Advanced page"));
    let view = TabView::new()
        .with_item("General", general.clone())
        .with_item(String::from("Advanced"), advanced.clone());
    assert_eq!(items_of(&view), [(0, "General"), (1, "Advanced")]);
    assert!(view.items()[0].content().ptr_eq(&general));
    assert!(view.items()[1].content().ptr_eq(&advanced));

    let view = view
        .with_items([
            ("Fonts", label("Fonts page")),
            ("Colors", label("Colors page")),
        ])
        .with_item("Keys", label("Keys page"));
    assert_eq!(
        items_of(&view),
        [
            (0, "General"),
            (1, "Advanced"),
            (2, "Fonts"),
            (3, "Colors"),
            (4, "Keys")
        ]
    );
    assert_eq!(view.with_current_tab(3).current_index(), Some(3));
}

#[test]
fn items_with_data_are_in_order_of_setters() {
    let view = TabView::new()
        .with_data_item("red", "Red", label("Red page"))
        .with_data_items([
            TabViewItem::new("green", "Green", label("Green page")),
            TabViewItem::new("blue", "Blue", label("Blue page")),
        ])
        .with_data_item("black", String::from("Black"), label("Black page"));
    assert_eq!(
        items_of(&view),
        [
            ("red", "Red"),
            ("green", "Green"),
            ("blue", "Blue"),
            ("black", "Black")
        ]
    );
    assert_eq!(view.with_current_tab("blue").current_index(), Some(2));
}

#[test]
fn first_item_is_current_without_matching_value() {
    let view = || {
        TabView::new()
            .with_data_item(RED, "Red", label("Red page"))
            .with_data_item(GREEN, "Green", label("Green page"))
            .with_data_item(GREEN, "Lime", label("Lime page"))
    };
    assert_eq!(view().current_index(), Some(0));
    assert_eq!(view().with_current_tab(RED).current_index(), Some(0));
    // The first of the items with the same value.
    assert_eq!(view().with_current_tab(GREEN).current_index(), Some(1));
    assert_eq!(view().with_current_tab(OTHER).current_index(), Some(0));
    assert_eq!(
        TabView::<u32>::new().with_current_tab(RED).current_index(),
        None
    );
}

// Content.

#[test]
fn tab_view_builds_tab_bar_and_pane_with_pages() {
    let (red, green) = (label("Red page"), label("Green page"));
    let view = TabView::new()
        .with_data_item(RED, "Red", red.clone())
        .with_data_item(GREEN, "Green", green.clone())
        .with_current_tab(GREEN);
    let children = built_children(&view);
    let keys: Vec<String> = children.keys().map(|key| key.to_string()).collect();
    assert_eq!(keys, ["bar", "pane"]);

    let bar = children.get(&"bar".into()).unwrap();
    let bar = bar.downcast_ref::<TabBar<u32>>().unwrap();
    assert_eq!(
        bar.tabs(),
        &[(RED, "Red".to_owned()), (GREEN, "Green".to_owned())]
    );
    assert_eq!(bar.current_tab(), Some(&GREEN));
    assert!(bar.is_focusable());

    let pane = children.get(&"pane".into()).unwrap();
    let pane = pane.downcast_ref::<Block>().unwrap();
    let style: &Style = pane.as_ref();
    assert!(style.has_class(PANE_CLASS));
    // Each page is a block with the content of its item. Only the current one
    // is displayed.
    let pages = built_children(pane);
    assert_eq!(pages.len(), 2);
    for (index, content, is_shown) in [(0usize, red, false), (1, green, true)] {
        let page = pages.get(&index.into()).unwrap();
        let page = page.downcast_ref::<Block>().unwrap();
        let style: &Style = page.as_ref();
        assert!(style.has_class(PAGE_CLASS));
        let is_hidden = style.declarations().iter().any(|declaration| {
            declaration.property == Property::Display && declaration.value == Value::DisplayNone
        });
        assert_eq!(is_hidden, !is_shown, "{index}");
        let contents = built_children(page);
        assert_eq!(contents.len(), 1);
        assert!(contents.get(&CONTENT_KEY.into()).unwrap().ptr_eq(&content));
    }
}

#[test]
fn empty_tab_view_has_empty_tab_bar_and_pane() {
    let children = built_children(&TabView::<u32>::new());
    let bar = children.get(&"bar".into()).unwrap();
    let bar = bar.downcast_ref::<TabBar<u32>>().unwrap();
    assert!(bar.tabs().is_empty());
    assert_eq!(bar.current_tab(), None);
    let pane = children.get(&"pane".into()).unwrap();
    assert!(built_children(&**pane).is_empty());

    let mut app = app_with(Host {
        items: Vec::new(),
        ..Host::default()
    });
    assert_eq!(view(&app).current_index(), None);
    assert!(pages(&app).is_empty());
    assert!(shown_pages(&app).is_empty());
    change_host(&mut app, |host| host.items = vec![(GREEN, "Green")]);
    assert_eq!(current(&app), 0);
}

#[test]
fn pages_stay_in_tree_when_another_tab_is_chosen() {
    let mut app = app_with(Host::default());
    assert_eq!(current(&app), 0);
    let ids =
        |app: &App| -> Vec<WidgetId> { (0..3).map(|index| id(app, &page_path(index))).collect() };
    let pages = ids(&app);
    click(&mut app, 2);
    assert_eq!(current(&app), 2);
    assert_eq!(ids(&app), pages);
    click(&mut app, 0);
    assert_eq!(current(&app), 0);
    assert_eq!(ids(&app), pages);
}

#[test]
fn page_keeps_its_state_while_it_is_hidden() {
    let view = TabView::new()
        .with_item("First", Checkbox::new("Option").arc())
        .with_item("Second", Button::new("Button").arc());
    let window = Window::new("test")
        .with_child(view.with_key("view").arc())
        .unwrap();
    let mut app = test_app_with_font(window);
    let option = path(".view.pane.0.content");
    let is_checked = |app: &App| {
        app.ui()
            .widget_at::<Checkbox>(&option)
            .unwrap()
            .is_checked()
    };
    click_at(&mut app, &option);
    assert!(is_checked(&app));

    click_at(&mut app, &path(".view.bar.1"));
    let tabs = app.ui().widget_at::<TabView>(&path(".view")).unwrap();
    assert_eq!(tabs.current_index(), Some(1));
    assert!(
        app.ui()
            .inherited_style(id(&app, ".view.pane.0"))
            .unwrap()
            .is_hidden
    );
    assert!(is_checked(&app));
    // A hidden page takes no space: the second page is in its place.
    let rect = |app: &App, at: &str| app.ui().rect_in_window(id(app, at)).unwrap();
    assert_eq!(rect(&app, ".view.pane.0"), None);
    let second = rect(&app, ".view.pane.1").unwrap();

    click_at(&mut app, &path(".view.bar.0"));
    assert!(is_checked(&app));
    assert_eq!(
        rect(&app, ".view.pane.0").unwrap().top_left(),
        second.top_left()
    );
    assert_eq!(rect(&app, ".view.pane.1"), None);
}

#[test]
fn hidden_page_loses_focus() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    app.window_focus_changed(window, true).unwrap();
    let red = id(&app, &page_path(0));
    app.set_focus(red, FocusReason::Keyboard).unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(red));
    change_host(&mut app, |host| {
        host.mode = Mode::Specified;
        host.value = Some(BLUE);
    });
    assert_eq!(current(&app), 2);
    assert_ne!(app.ui().focused_widget(window), Some(red));
}

#[test]
fn tab_view_follows_host() {
    let mut app = app_with(Host::with_mode(Mode::Specified, Some(BLUE)));
    assert_eq!(current(&app), 2);
    change_host(&mut app, |host| host.value = Some(RED));
    assert_eq!(current(&app), 0);
    // The current item is found by its value.
    change_host(&mut app, |host| {
        host.items = vec![(GREEN, "Green"), (OTHER, "Other"), (RED, "Crimson")]
    });
    assert_eq!(current(&app), 2);
    let tab = app.ui().widget_at::<Tab>(&path(&tab_path(2))).unwrap();
    assert_eq!(tab.title(), "Crimson");
    // Without the current item, the first item is current.
    change_host(&mut app, |host| host.items.truncate(2));
    assert_eq!(current(&app), 0);
    assert_eq!(view(&app).current_tab(), Some(&RED));
}

// Current tab.

#[test]
fn unspecified_current_tab_is_changed_by_tab_view() {
    let mut app = app_with(Host::default());
    assert_eq!(view(&app).current_tab(), None);
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    assert_eq!(view(&app).current_tab(), Some(&GREEN));
    assert_eq!(host(&app).changed, [Some(GREEN)]);
    click(&mut app, 2);
    assert_eq!(current(&app), 2);
    // The current tab is not chosen again.
    click(&mut app, 2);
    assert_eq!(host(&app).changed, [Some(GREEN), Some(BLUE)]);
    assert!(host(&app).requested.is_empty());
}

#[test]
fn first_tab_is_not_chosen_while_it_is_current() {
    let mut app = app_with(Host::default());
    click(&mut app, 0);
    assert_eq!(view(&app).current_tab(), None);
    assert!(host(&app).changed.is_empty());
}

#[test]
fn specified_current_tab_is_changed_by_owner() {
    let mut app = app_with(Host::with_mode(Mode::Specified, Some(GREEN)));
    assert_eq!(current(&app), 1);
    click(&mut app, 2);
    assert_eq!(host(&app).requested, [Some(BLUE)]);
    assert_eq!(host(&app).value, Some(BLUE));
    assert_eq!(current(&app), 2);
    assert_eq!(host(&app).changed, [Some(BLUE)]);
}

#[test]
fn owner_can_keep_current_tab() {
    let mut app = app_with(Host {
        read_only: true,
        ..Host::with_mode(Mode::Specified, Some(GREEN))
    });
    click(&mut app, 2);
    assert_eq!(host(&app).requested, [Some(BLUE)]);
    assert_eq!(current(&app), 1);
    assert!(host(&app).changed.is_empty());
    // The same tab can be requested again after the owner has answered.
    change_host(&mut app, |_| {});
    click(&mut app, 2);
    assert_eq!(host(&app).requested, [Some(BLUE), Some(BLUE)]);
    assert_eq!(current(&app), 1);
}

#[test]
fn bound_current_tab_is_stored_in_owner() {
    let mut app = app_with(Host::with_mode(Mode::Bound, None));
    assert_eq!(current(&app), 0);
    click(&mut app, 2);
    assert_eq!(host(&app).value, Some(BLUE));
    assert_eq!(current(&app), 2);
    change_host(&mut app, |host| host.value = Some(GREEN));
    assert_eq!(current(&app), 1);
    assert_eq!(host(&app).changed, [Some(BLUE), Some(GREEN)]);
}

#[test]
fn disabled_tab_view_ignores_user() {
    let mut app = app_with(Host {
        disabled: true,
        ..Host::default()
    });
    click(&mut app, 1);
    assert_eq!(current(&app), 0);
    assert!(host(&app).changed.is_empty());
}

// Keyboard.

#[test]
fn keys_of_focused_tab_bar_choose_page() {
    let mut app = app_with(Host::default());
    focus_bar(&mut app);
    window_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(current(&app), 1);
    window_key(&mut app, NamedKey::End);
    assert_eq!(current(&app), 2);
    window_key(&mut app, NamedKey::ArrowRight);
    assert_eq!(current(&app), 2);
    window_key(&mut app, NamedKey::Home);
    assert_eq!(current(&app), 0);
    let window = id(&app, WINDOW);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BAR)));
}

#[test]
fn tab_key_goes_from_tab_bar_to_page() {
    let mut app = app_with(Host::default());
    let window = id(&app, WINDOW);
    focus_bar(&mut app);
    window_key(&mut app, NamedKey::End);
    window_key(&mut app, NamedKey::Tab);
    assert_eq!(
        app.ui().focused_widget(window),
        Some(id(&app, &page_path(2)))
    );
    // The arrow keys don't choose a tab while the focus is in the page.
    window_key(&mut app, NamedKey::ArrowLeft);
    assert_eq!(current(&app), 2);
    window_key(&mut app, NamedKey::Tab);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, AFTER)));
    window_key(&mut app, NamedKey::Tab);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BAR)));
}

#[test]
fn click_on_tab_gives_tab_bar_focus() {
    let mut app = app_with(Host::default());
    let (window, after) = (id(&app, WINDOW), id(&app, AFTER));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(after, FocusReason::Keyboard).unwrap();
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, BAR)));
}

#[test]
fn tab_bar_that_is_not_focusable_is_skipped_by_tab_key() {
    let mut app = app_with(Host {
        tab_bar_focusable: Some(false),
        ..Host::default()
    });
    assert!(!bar(&app).is_focusable());
    let (window, after) = (id(&app, WINDOW), id(&app, AFTER));
    app.window_focus_changed(window, true).unwrap();
    app.set_focus(after, FocusReason::Keyboard).unwrap();
    click(&mut app, 1);
    assert_eq!(current(&app), 1);
    assert_eq!(app.ui().focused_widget(window), Some(after));
    window_key(&mut app, NamedKey::Tab);
    assert_eq!(
        app.ui().focused_widget(window),
        Some(id(&app, &page_path(1)))
    );
    window_key(&mut app, NamedKey::Tab);
    assert_eq!(app.ui().focused_widget(window), Some(after));

    change_host(&mut app, |host| host.tab_bar_focusable = Some(true));
    assert!(bar(&app).is_focusable());
}

// Layout.

/// Left, top, right and bottom of the widget at `at` in its window.
fn edges(app: &App, at: &str) -> (i32, i32, i32, i32) {
    let rect = app.ui().rect_in_window(id(app, at)).unwrap().unwrap();
    (
        rect.left().to_i32(),
        rect.top().to_i32(),
        rect.right().to_i32(),
        rect.bottom().to_i32(),
    )
}

#[test]
fn selected_tab_is_taller_and_covers_border_of_pane() {
    let mut app = app_with(Host::with_mode(Mode::Bound, Some(GREEN)));
    let (bar_left, bar_top, bar_right, bar_bottom) = edges(&app, BAR);
    let (pane_left, pane_top, pane_right, _) = edges(&app, PANE);
    // The pane starts under the tab bar and has the same width.
    assert_eq!((pane_left, pane_right), (bar_left, bar_right));
    assert_eq!(pane_top, bar_bottom);

    let (red, green, blue) = (
        edges(&app, &tab_path(0)),
        edges(&app, &tab_path(1)),
        edges(&app, &tab_path(2)),
    );
    // The selected tab takes the whole height of the tab bar. The other tabs
    // are lower by two pixels. All of them end at the bottom of the tab bar.
    assert_eq!((green.1, green.3), (bar_top, bar_bottom));
    assert_eq!(green.3 - green.1, 26);
    assert_eq!((red.1, red.3), (bar_top + 2, bar_bottom));
    assert_eq!((blue.1, blue.3), (bar_top + 2, bar_bottom));
    // The first tab starts at the left side of the pane, and the borders
    // of adjacent tabs are in the same place.
    assert_eq!(red.0, pane_left);
    assert_eq!(green.0, red.2 - 1);
    assert_eq!(blue.0, green.2 - 1);

    // In a larger window the tab bar and the pane take the space,
    // and the tabs are not stretched.
    let window = id(&app, WINDOW);
    let size = Size::new(600.ppx(), 300.ppx());
    app.resized(window, Some(size)).unwrap();
    let (_, _, wide_right, wide_bottom) = edges(&app, BAR);
    assert!(wide_right > bar_right, "{wide_right}");
    assert_eq!(wide_bottom, bar_bottom);
    assert_eq!(edges(&app, &tab_path(2)), blue);
    let pane = edges(&app, PANE);
    assert_eq!(
        (pane.0, pane.1, pane.2),
        (pane_left, bar_bottom, wide_right)
    );
    assert!(pane.3 > 200, "{}", pane.3);

    // The tabs keep their places when another tab is selected.
    click(&mut app, 0);
    let now = (
        edges(&app, &tab_path(0)),
        edges(&app, &tab_path(1)),
        edges(&app, &tab_path(2)),
    );
    assert_eq!((now.0.0, now.0.2), (red.0, red.2));
    assert_eq!((now.1.0, now.1.2), (green.0, green.2));
    assert_eq!((now.2.0, now.2.2), (blue.0, blue.2));
    assert_eq!(now.0.1, bar_top);
    assert_eq!(now.1.1, bar_top + 2);
    // The texts of the tabs are at the same height, whether the tab is selected or not.
    let text_top = |index: usize| {
        let (_, top, _, _) = edges(&app, &format!("{}.text", tab_path(index)));
        top
    };
    assert_eq!(text_top(0) + 1, text_top(1));
}

// Accessibility.

#[test]
fn accessibility_tree_has_tabs_and_current_page() {
    let mut app = app_with(Host::with_mode(Mode::Specified, Some(GREEN)));
    focus_bar(&mut app);
    let tree = accessibility_tree(&mut app, &path(WINDOW));
    let lines: Vec<&str> = tree.lines().collect();
    let [root, window, bar, red, green, blue, page, after, focus] = lines.as_slice() else {
        panic!("{tree}");
    };
    assert_eq!(*root, "tree root=.#0");
    // The tab view, the pane and the blocks of the pages have no nodes,
    // and the hidden pages are not in the tree.
    assert!(
        window.ends_with("children=[.#0.view.bar, .#0.view.pane.1.content, .#0.z]"),
        "{window}"
    );
    assert!(
        bar.starts_with(".#0.view.bar: TabList bounds=")
            && bar.ends_with(" children=[.#0.view.bar.0, .#0.view.bar.1, .#0.view.bar.2]"),
        "{bar}"
    );
    assert!(
        red.contains("Tab label=\"Red\"") && red.contains(" selectable "),
        "{red}"
    );
    assert!(
        green.contains("Tab label=\"Green\"") && green.contains(" selected "),
        "{green}"
    );
    assert!(
        blue.contains("Tab label=\"Blue\"") && blue.contains(" selectable "),
        "{blue}"
    );
    assert!(
        page.starts_with(".#0.view.pane.1.content: Button label=\"Green\""),
        "{page}"
    );
    assert!(
        after.starts_with(".#0.z: Button label=\"After\""),
        "{after}"
    );
    assert_eq!(*focus, "focus=.#0.view.bar.1");
}

#[tracing_test::traced_test]
#[test]
fn key_of_content_has_no_effect() {
    let view = TabView::new()
        .with_item("A", Text::new().with_text("a").arc())
        .with_item("B", Text::new().with_text("b").with_key("other").arc());
    let children = built_children(&view);
    let pane = children.get(&"pane".into()).unwrap();
    let pages = built_children(pane.downcast_ref::<Block>().unwrap());
    assert_eq!(pages.len(), 2);
    for (_, page) in &pages {
        let contents = built_children(page.downcast_ref::<Block>().unwrap());
        let keys: Vec<String> = contents.keys().map(ToString::to_string).collect();
        assert_eq!(keys, ["content"]);
    }
    assert!(logs_contain(
        "the key of the widget has no effect here ignored=other used=content"
    ));
}
