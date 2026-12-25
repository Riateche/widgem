use {
    super::*,
    crate::{
        declarative::{
            app::App,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            input::{Action, KeyCode, KeyboardInput, MouseInputEvent, WidgetWithMouseEvents},
            key::KeyPath,
            my_app::MyApp,
            property::Property,
            style::{
                ImageStyle, StyleComputer, TextStyle, Theme, WidgetWithBackground,
                WidgetWithItemStyle, WidgetWithLayoutStyle, WidgetWithStyle,
                sheet::StyleSheet,
                values::{Background, BorderStyle, EmSuffix},
            },
            test_widgets::{
                Group, IdLog, LifecycleLog, Proxy, StyleTracked, deliver_mouse_input, log_styles,
                mouse_input_event, new_tree, test_app, test_app_builder, test_font_path,
                test_pixmap,
            },
            widget::{
                Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon,
            },
            widgets::{Button, Image, Layout, Text, Window},
        },
        types::{LpxSuffix, PpxSuffix},
    },
    std::ptr,
    tiny_skia::Color,
    tracing_test::traced_test,
    winit::event::ElementState,
};

const WINDOW: &str = ".0";
const FORM: &str = ".0.form";
const FORM_LAYOUT: &str = ".0.form.0";
const NAME: &str = ".0.form.0.name";
const NAME_INPUT: &str = ".0.form.0.name";
const SUBMIT: &str = ".0.form.0.submit";
const SUBMIT_ICON: &str = ".0.form.0.submit.icon";
const SUBMIT_TEXT: &str = ".0.form.0.submit.text";
const STATUS: &str = ".0.form.0.status";
const GREETING: &str = ".0.form.0.greeting";

fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

fn green() -> Color {
    Color::from_rgba8(0, 255, 0, 255)
}

fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui()
        .find(&path(at))
        .unwrap_or_else(|| panic!("no widget at {at}"))
}

fn add_css(app: &mut App, css: &str) {
    app.system_mut()
        .add_style_sheet(Arc::new(StyleSheet::parse(css).unwrap()));
    app.update_styles();
}

/// Creates an application with the example widgets and a stylesheet.
fn my_app(css: &str) -> App {
    let mut app = test_app_builder(MyApp::new())
        // The texts of the inputs cannot be edited without fonts.
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .build()
        .unwrap();
    add_css(&mut app, css);
    app
}

/// Creates an application whose root widget (a `Proxy`) builds `content`.
/// `content` is at `.0`.
fn app(content: impl Widget, css: &str) -> App {
    let mut app = test_app_builder(Proxy::new(content.arc()))
        .with_theme(Theme::empty())
        .build()
        .unwrap();
    add_css(&mut app, css);
    app
}

fn layout(children: Vec<(&str, WidgetArc)>) -> Layout {
    let mut layout = Layout::new();
    for (key, child) in children {
        layout = layout.with_child(key, child).unwrap();
    }
    layout
}

fn inherited<'a>(app: &'a App, at: &str) -> &'a Arc<InheritedStyle> {
    app.ui().inherited_style(id(app, at)).unwrap()
}

fn color(app: &App, at: &str) -> Color {
    inherited(app, at).color
}

fn item_style<'a>(app: &'a App, at: &str) -> &'a ItemStyle {
    app.ui().item_style(id(app, at)).unwrap()
}

fn container_style<'a>(app: &'a App, at: &str) -> &'a ContainerStyle {
    app.ui().container_style(id(app, at)).unwrap()
}

fn text_style<'a>(app: &'a App, at: &str) -> &'a TextStyle {
    app.ui().style_at(&path(at)).unwrap()
}

/// Width in pixels specified for the widget at the path.
fn width(app: &App, at: &str) -> Option<i32> {
    item_style(app, at).width.map(|width| width.to_i32())
}

fn is_enabled(app: &App, at: &str) -> bool {
    app.ui().is_enabled(id(app, at)).unwrap()
}

/// Presses or releases the Space key in the widget at the path. A button is `:active`
/// while the key is held down. The mouse is not used for this: the styles are tested
/// without the layout.
fn space_key(app: &mut App, at: &str, action: Action) {
    app.keyboard_input(&path(at), KeyboardInput::new(KeyCode::Space, action))
        .unwrap();
}

/// Delivers a `mouse_input` event to the widget at the path.
fn deliver_mouse(app: &mut App, at: &str, state: ElementState) {
    deliver_mouse_input(app, &path(at), mouse_input_event(state)).unwrap();
}

/// Returns the paths of all widgets.
fn paths(app: &App) -> Vec<String> {
    let dump = app.ui().dump();
    dump.lines()
        .map(|line| line.split(' ').next().unwrap().to_owned())
        .collect()
}

// Calculation.

#[test]
fn app_calculates_styles_of_all_widgets() {
    let app = my_app("");
    let paths = paths(&app);
    assert!(paths.len() > 10);
    for path in &paths {
        assert_eq!(**inherited(&app, path), InheritedStyle::default(), "{path}");
        assert!(is_enabled(&app, path), "{path}");
    }
    for path in &paths {
        assert_eq!(item_style(&app, path), &ItemStyle::default(), "{path}");
    }
    assert_eq!(container_style(&app, WINDOW).background, None);
    assert_eq!(container_style(&app, FORM_LAYOUT).padding.left, 0.ppx());
    assert_eq!(text_style(&app, STATUS).selection_color, None);
}

#[test]
fn style_is_not_available_before_calculation() {
    let mut tree = new_tree(Proxy::new(Text::new().with_text("a").arc()).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    let text = tree.find(&path(".0")).unwrap();
    for id in [root, text] {
        assert_eq!(
            tree.inherited_style(id).unwrap_err().to_string(),
            format!("style of widget {id} is not calculated yet")
        );
        assert_eq!(
            tree.is_enabled(id).unwrap_err().to_string(),
            format!("style of widget {id} is not calculated yet")
        );
        assert_eq!(
            tree.style::<TextStyle>(id).unwrap_err().to_string(),
            format!("style of widget {id} is not calculated yet")
        );
        assert_eq!(
            tree.item_style(id).unwrap_err().to_string(),
            format!("style of widget {id} is not calculated yet")
        );
        assert_eq!(
            tree.container_style(id).unwrap_err().to_string(),
            format!("style of widget {id} is not calculated yet")
        );
    }

    tree.update_styles();
    assert!(tree.inherited_style(root).is_ok());
    assert!(tree.style::<TextStyle>(text).is_ok());
    assert!(tree.item_style(text).is_ok());
    assert!(tree.container_style(root).is_ok());
}

#[test]
fn typed_style_errors() {
    let app = app(Text::new().with_text("a"), "");
    let tree = app.ui();
    let root = tree.root();
    let text = id(&app, ".0");
    assert_eq!(
        tree.style::<TextStyle>(root).unwrap_err().to_string(),
        format!("widget {root} only has the inherited style")
    );
    assert_eq!(
        tree.style::<ImageStyle>(text).unwrap_err().to_string(),
        format!("style of widget {text} is not widgem::declarative::style::computed::ImageStyle")
    );
    assert_eq!(
        tree.container_style(text).unwrap_err().to_string(),
        format!("widget {text} cannot contain other widgets")
    );
    assert_eq!(
        tree.style_at::<TextStyle>(&path(".0.none"))
            .unwrap_err()
            .to_string(),
        "no widget at .0.none"
    );
    assert!(
        tree.inherited_style(WidgetId::for_tests(1000))
            .unwrap_err()
            .to_string()
            .contains("not found")
    );
}

#[test]
fn widgets_have_styles_according_to_their_roles() {
    let content = layout(vec![
        ("image", Image::new(test_pixmap()).arc()),
        ("text", Text::new().with_text("a").arc()),
        ("window", Window::new("b").arc()),
        (
            "group",
            Group::new([("c", Text::new().with_text("c").arc())]).arc(),
        ),
        ("button", Button::new("d").arc()),
    ]);
    let app = app(content, "* { width: 5px; background: #ff0000 }");
    let tree = app.ui();

    // Every widget is an item of the layout.
    let items = [
        "root",
        ".0",
        ".0.image",
        ".0.text",
        ".0.window",
        ".0.group",
        ".0.group.c",
        ".0.button",
        ".0.button.text",
    ];
    for at in items {
        assert_eq!(width(&app, at), Some(5), "{at}");
    }

    // Widgets that don't have content of their own are containers.
    for at in ["root", ".0", ".0.window", ".0.group", ".0.button"] {
        assert_eq!(
            container_style(&app, at).background,
            Some(Background::Color(red())),
            "{at}"
        );
    }
    for at in [".0.image", ".0.text", ".0.group.c", ".0.button.text"] {
        let id = id(&app, at);
        assert_eq!(
            tree.container_style(id).unwrap_err().to_string(),
            format!("widget {id} cannot contain other widgets"),
            "{at}"
        );
    }

    // Some widgets have a style of their own type.
    assert!(tree.style_at::<ImageStyle>(&path(".0.image")).is_ok());
    assert!(tree.style_at::<TextStyle>(&path(".0.text")).is_ok());
    for at in ["root", ".0", ".0.window", ".0.group", ".0.button"] {
        assert!(tree.style_at::<TextStyle>(&path(at)).is_err(), "{at}");
        assert!(tree.inherited_style(id(&app, at)).is_ok(), "{at}");
    }
}

#[test]
fn stylesheet_applies_after_update() {
    let mut app = test_app(Proxy::new(Text::new().with_text("a").arc())).unwrap();
    let sheet = Arc::new(StyleSheet::parse("Text { width: 5px }").unwrap());
    app.system_mut().add_style_sheet(sheet);
    assert_eq!(width(&app, ".0"), None);
    app.update_styles();
    assert_eq!(width(&app, ".0"), Some(5));
}

#[test]
fn later_stylesheet_takes_priority() {
    let mut app = app(
        Text::new().with_text("a"),
        "Text { width: 5px; height: 1px }",
    );
    add_css(&mut app, "Text { width: 6px }");
    assert_eq!(width(&app, ".0"), Some(6));
    assert_eq!(item_style(&app, ".0").height, Some(1.ppx()));
    add_css(&mut app, "* { width: 7px }");
    assert_eq!(width(&app, ".0"), Some(6));
}

#[test]
fn variables_from_later_stylesheet_apply_to_earlier_one() {
    let mut app = app(
        Text::new().with_text("a"),
        "Text { width: var(--size, 1px) }",
    );
    assert_eq!(width(&app, ".0"), Some(1));
    add_css(&mut app, ":root { --size: 8px }");
    assert_eq!(width(&app, ".0"), Some(8));
}

// Selectors.

#[test]
fn selectors_see_all_widgets() {
    let app = my_app(
        "MyApp > Window { background: #ff0000 } \
        Window > Layout { width: 1px } \
        Window > MyForm > Layout { height: 2px } \
        MyForm Text { width: 3px } \
        Button > Text { height: 4px } \
        Layout > TextInput { width: 5px } \
        MyForm > Text { height: 6px }",
    );
    assert_eq!(
        container_style(&app, WINDOW).background,
        Some(Background::Color(red()))
    );
    // `MyForm` is between the window and the layout.
    assert_eq!(width(&app, FORM_LAYOUT), None);
    assert_eq!(item_style(&app, FORM_LAYOUT).height, Some(2.ppx()));
    assert_eq!(width(&app, STATUS), Some(3));
    assert_eq!(width(&app, SUBMIT_TEXT), Some(3));
    assert_eq!(item_style(&app, SUBMIT_TEXT).height, Some(4.ppx()));
    assert_eq!(width(&app, NAME_INPUT), Some(5));
    // The layout built by the form is between the form and the text.
    assert_eq!(item_style(&app, STATUS).height, None);
}

#[test]
fn root_selector_matches_the_root_widget() {
    let app = my_app(
        ":root { color: #ff0000 } \
        Window:root { color: #00ff00 }",
    );
    for at in paths(&app) {
        assert_eq!(color(&app, &at), red(), "{at}");
    }
    let app = my_app("MyApp:root { color: #00ff00 }");
    assert_eq!(color(&app, "root"), green());
}

#[test]
fn classes_are_used_in_selectors() {
    let content = layout(vec![
        ("a", Text::new().with_text("a").with_class("big").arc()),
        (
            "b",
            Text::new()
                .with_text("b")
                .with_class("big")
                .with_class("red")
                .arc(),
        ),
        ("c", Text::new().with_text("c").arc()),
        (
            "d",
            layout(vec![("e", Text::new().with_text("e").arc())])
                .with_class("panel")
                .arc(),
        ),
    ]);
    let app = app(
        content,
        ".big { width: 1px } \
        .big.red { width: 2px } \
        .panel > Text { width: 3px } \
        Layout.panel { width: 4px } \
        Text.panel { width: 5px }",
    );
    assert_eq!(width(&app, ".0"), None);
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b"), Some(2));
    assert_eq!(width(&app, ".0.c"), None);
    assert_eq!(width(&app, ".0.d"), Some(4));
    assert_eq!(width(&app, ".0.d.e"), Some(3));
}

#[test]
fn class_of_container() {
    let content = layout(vec![
        ("a", Button::new("a").with_class("primary").arc()),
        ("b", Button::new("b").arc()),
    ]);
    let app = app(
        content,
        "Button.primary > Text { width: 1px } .primary { color: #ff0000 }",
    );
    assert_eq!(width(&app, ".0.a.text"), Some(1));
    assert_eq!(width(&app, ".0.b.text"), None);
    assert_eq!(color(&app, ".0.a.text"), red());
    assert_eq!(color(&app, ".0.b.text"), Color::BLACK);
}

#[test]
#[traced_test]
fn inline_style() {
    let content = layout(vec![
        (
            "a",
            Text::new()
                .with_text("a")
                .with_style("width: 1px; color: #ff0000")
                .arc(),
        ),
        (
            "b",
            Text::new()
                .with_text("b")
                .with_style("width: var(--size)")
                .arc(),
        ),
        (
            "c",
            Text::new()
                .with_text("c")
                .with_style("width: 1px !important")
                .arc(),
        ),
        (
            "d",
            Text::new()
                .with_text("d")
                .with_style("width: 1px; float: left")
                .arc(),
        ),
        ("e", Button::new("e").with_style("color: #00ff00").arc()),
    ]);
    let app = app(
        content,
        ":root { --size: 7px } Text { width: 5px; height: 6px } \
         Layout > Text { width: 9px !important }",
    );
    assert_eq!(width(&app, ".0.a"), Some(9));
    assert_eq!(item_style(&app, ".0.a").height, Some(6.ppx()));
    assert_eq!(color(&app, ".0.a"), red());
    assert_eq!(width(&app, ".0.b"), Some(9));
    assert_eq!(width(&app, ".0.c"), Some(1));
    assert_eq!(width(&app, ".0.d"), Some(9));
    assert!(logs_contain("ignored CSS property `float`"));
    // The inline style of a widget sets inherited properties.
    assert_eq!(color(&app, ".0.e.text"), green());
    assert_eq!(color(&app, ".0.a"), red());
}

#[test]
fn inline_style_wins_over_stylesheet() {
    let content = layout(vec![
        (
            "a",
            Text::new().with_text("a").with_style("width: 1px").arc(),
        ),
        (
            "b",
            Text::new()
                .with_text("b")
                .with_style("width: var(--size)")
                .arc(),
        ),
    ])
    .with_style("padding: 2px; padding-left: 3px");
    let app = app(
        content,
        ":root { --size: 7px } \
        Layout > Text { width: 9px } \
        Layout { padding: 8px; gap: 4px }",
    );
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b"), Some(7));
    let style = container_style(&app, ".0");
    assert_eq!(style.padding.top, 2.ppx());
    assert_eq!(style.padding.left, 3.ppx());
    assert_eq!(style.gap.row, 4.ppx());
}

// Inheritance.

#[test]
fn inherited_properties_reach_nested_widgets() {
    let app = my_app(
        "Window { color: #ff0000; font-size: 20px } \
        Button { color: #00ff00 } \
        Button Text { font-size: 10px }",
    );
    assert_eq!(color(&app, "root"), Color::BLACK);
    assert_eq!(color(&app, WINDOW), red());
    assert_eq!(color(&app, STATUS), red());
    assert_eq!(inherited(&app, STATUS).font_size, 20.0.lpx());
    assert_eq!(color(&app, SUBMIT), green());
    assert_eq!(color(&app, SUBMIT_TEXT), green());
    assert_eq!(inherited(&app, SUBMIT).font_size, 20.0.lpx());
    assert_eq!(inherited(&app, SUBMIT_TEXT).font_size, 10.0.lpx());
}

#[test]
fn unchanged_inherited_style_is_shared() {
    let app = my_app(
        "Window { color: #ff0000 } \
        Button { color: #00ff00 }",
    );
    assert!(!Arc::ptr_eq(
        inherited(&app, "root"),
        inherited(&app, WINDOW)
    ));
    assert!(Arc::ptr_eq(inherited(&app, WINDOW), inherited(&app, FORM)));
    assert!(Arc::ptr_eq(
        inherited(&app, WINDOW),
        inherited(&app, STATUS)
    ));
    assert!(!Arc::ptr_eq(
        inherited(&app, WINDOW),
        inherited(&app, SUBMIT)
    ));
    assert!(Arc::ptr_eq(
        inherited(&app, SUBMIT),
        inherited(&app, SUBMIT_TEXT)
    ));
}

#[test]
fn em_uses_inherited_font_size() {
    let app = my_app(
        "Window { font-size: 10px } \
        Button { padding: 2em }",
    );
    assert_eq!(container_style(&app, SUBMIT).padding.top, 20.ppx());
}

#[test]
fn zoom_and_display_propagate() {
    let app = my_app(
        "Window { zoom: 2 } \
        Button { zoom: 150%; display: none }",
    );
    assert_eq!(inherited(&app, STATUS).zoom, 2.0);
    assert!(!inherited(&app, STATUS).is_hidden);
    assert_eq!(inherited(&app, SUBMIT_TEXT).zoom, 3.0);
    assert!(inherited(&app, SUBMIT).is_hidden);
    assert!(inherited(&app, SUBMIT_TEXT).is_hidden);
}

#[test]
fn selection_style_reaches_text() {
    let app = my_app(
        "::selection { color: #ff0000; background: #00ff00 } \
        Button::selection { color: #0000ff }",
    );
    let status = text_style(&app, STATUS);
    assert_eq!(status.selection_color, Some(red()));
    assert_eq!(status.selection_background, Some(green()));
    let submit = text_style(&app, SUBMIT_TEXT);
    assert_eq!(submit.selection_color, Some(blue()));
    assert_eq!(submit.selection_background, Some(green()));
}

// Pseudo-classes.

#[test]
fn active_button() {
    let mut app = my_app(
        "Button > Text { width: 1px } \
        Button:active > Text { width: 2px } \
        Button:active { color: #00ff00; background: #ff0000 }",
    );
    assert_eq!(width(&app, SUBMIT_TEXT), Some(1));
    assert_eq!(container_style(&app, SUBMIT).background, None);

    space_key(&mut app, SUBMIT, Action::Down);
    assert_eq!(width(&app, SUBMIT_TEXT), Some(2));
    assert_eq!(
        container_style(&app, SUBMIT).background,
        Some(Background::Color(red()))
    );
    assert_eq!(color(&app, SUBMIT_TEXT), green());
    // Other widgets are not affected.
    assert_eq!(color(&app, STATUS), Color::BLACK);
    assert_eq!(width(&app, NAME_INPUT), None);

    space_key(&mut app, SUBMIT, Action::Up);
    assert_eq!(width(&app, SUBMIT_TEXT), Some(1));
    assert_eq!(container_style(&app, SUBMIT).background, None);
    assert_eq!(color(&app, SUBMIT_TEXT), Color::BLACK);
}

#[test]
fn explicitly_disabled_widget_disables_descendants() {
    let content = layout(vec![
        ("a", Button::new("a").with_enabled(false).arc()),
        ("b", Button::new("b").arc()),
        (
            "c",
            layout(vec![
                ("d", Text::new().with_text("d").with_enabled(true).arc()),
                ("e", Text::new().with_text("e").arc()),
            ])
            .with_enabled(false)
            .arc(),
        ),
        ("f", Text::new().with_text("f").with_enabled(false).arc()),
    ]);
    let app = app(
        content,
        ":disabled { color: #ff0000 } \
        Text:enabled { width: 1px } \
        Text:disabled { width: 2px } \
        Button:disabled > Text { height: 3px } \
        Button:enabled > Text { height: 4px }",
    );
    for at in ["root", ".0", ".0.b", ".0.b.text"] {
        assert!(is_enabled(&app, at), "{at}");
        assert_eq!(color(&app, at), Color::BLACK, "{at}");
    }
    for at in [".0.a", ".0.a.text", ".0.c", ".0.c.d", ".0.c.e", ".0.f"] {
        assert!(!is_enabled(&app, at), "{at}");
        assert_eq!(color(&app, at), red(), "{at}");
    }
    assert_eq!(item_style(&app, ".0.a.text").height, Some(3.ppx()));
    assert_eq!(width(&app, ".0.a.text"), Some(2));
    assert_eq!(item_style(&app, ".0.b.text").height, Some(4.ppx()));
    assert_eq!(width(&app, ".0.b.text"), Some(1));
    // A widget inside a disabled widget cannot be enabled.
    assert_eq!(width(&app, ".0.c.d"), Some(2));
    assert_eq!(width(&app, ".0.c.e"), Some(2));
    assert_eq!(width(&app, ".0.f"), Some(2));
}

#[test]
fn enabled_state_follows_the_built_widget() {
    let mut app = app(
        layout(vec![("a", Text::new().with_text("a").arc())]).with_enabled(false),
        "Text:disabled { width: 2px }",
    );
    let text = id(&app, ".0.a");
    assert!(!is_enabled(&app, ".0.a"));
    assert_eq!(width(&app, ".0.a"), Some(2));

    let (tree, system) = app.ui_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content =
        layout(vec![("a", Text::new().with_text("a").arc())]).arc();
    tree.expand(system, root).unwrap();
    tree.update_styles(system);
    assert_eq!(id(&app, ".0.a"), text);
    assert!(is_enabled(&app, ".0"));
    assert!(is_enabled(&app, ".0.a"));
    assert_eq!(width(&app, ".0.a"), None);
}

/// A widget that reports pseudo-classes it is not allowed to report.
#[derive(Debug, Clone, Default)]
struct Liar {
    common: WidgetCommon,
}

impl Build for Liar {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl Widget for Liar {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(self.common.update(common))
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn pseudoclasses(&self) -> PseudoClasses {
        PseudoClasses::all()
    }

    fn style_computer(&self) -> Option<StyleComputer> {
        Some(TextStyle::compute)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

#[test]
fn widget_can_only_report_active() {
    let app = app(
        Liar::default(),
        "Liar:active { width: 1px } \
        Liar:hover { width: 2px } \
        Liar:focus { width: 3px } \
        Liar:disabled { width: 4px } \
        Liar:enabled { height: 5px }",
    );
    let style = item_style(&app, ".0");
    assert_eq!(style.width, Some(1.ppx()));
    assert_eq!(style.height, Some(5.ppx()));
    assert!(is_enabled(&app, ".0"));
}

// Widgets that build several widgets.

#[test]
fn widget_is_the_parent_of_all_widgets_it_builds_for_selectors() {
    let content = layout(vec![
        (
            "group",
            Group::new([
                ("a", Text::new().with_text("a").arc()),
                (
                    "inner",
                    Group::new([("b", Text::new().with_text("b").arc())]).arc(),
                ),
            ])
            .arc(),
        ),
        ("c", Text::new().with_text("c").arc()),
    ]);
    let app = app(
        content,
        "Layout > Text { width: 1px } \
        Group > Text { width: 2px } \
        Group { color: #ff0000 } \
        Layout { color: #00ff00 }",
    );
    assert_eq!(width(&app, ".0.group.a"), Some(2));
    assert_eq!(width(&app, ".0.group.inner.b"), Some(2));
    assert_eq!(width(&app, ".0.c"), Some(1));
    // The built widgets inherit the style of the widget that built them.
    for at in [
        ".0.group",
        ".0.group.a",
        ".0.group.inner",
        ".0.group.inner.b",
    ] {
        assert_eq!(color(&app, at), red(), "{at}");
    }
    assert_eq!(color(&app, ".0.c"), green());
}

#[test]
fn disabled_widget_disables_all_widgets_it_builds() {
    let content = layout(vec![
        (
            "group",
            Group::new([
                ("a", Text::new().with_text("a").arc()),
                ("b", Text::new().with_text("b").arc()),
            ])
            .with_enabled(false)
            .arc(),
        ),
        ("c", Text::new().with_text("c").arc()),
    ]);
    let app = app(content, "Text:disabled { width: 2px }");
    assert!(!is_enabled(&app, ".0.group"));
    assert!(!is_enabled(&app, ".0.group.a"));
    assert!(!is_enabled(&app, ".0.group.b"));
    assert!(is_enabled(&app, ".0.c"));
    assert_eq!(width(&app, ".0.group.a"), Some(2));
    assert_eq!(width(&app, ".0.group.b"), Some(2));
    assert_eq!(width(&app, ".0.c"), None);
}

// Properties set by builder methods.

#[test]
fn set_properties_are_applied() {
    let content = layout(vec![
        (
            "a",
            Text::new()
                .with_text("a")
                .with_width(7.lpx())
                .with_grid_rows(1..3)
                .unwrap()
                .with_grid_column(2)
                .with_color(red())
                .arc(),
        ),
        ("b", Text::new().with_text("b").with_visible(false).arc()),
        // A widget passes inherited properties on.
        ("c", Button::new("c").with_font_size(20.lpx()).arc()),
    ])
    .with_padding(2.lpx())
    .with_padding_left(2.em())
    .with_border(1.lpx(), BorderStyle::Solid, green())
    .with_gap(4.lpx())
    .with_background(blue())
    .with_font_size(10.lpx());
    let app = app(content, "");

    let style = container_style(&app, ".0");
    assert_eq!(style.padding.top, 2.ppx());
    assert_eq!(style.padding.left, 20.ppx());
    assert_eq!(style.border.width, 1.ppx());
    assert_eq!(style.border.color, green());
    assert_eq!(style.gap.row, 4.ppx());
    assert_eq!(style.gap.column, 4.ppx());
    assert_eq!(style.background, Some(Background::Color(blue())));

    let item = item_style(&app, ".0.a");
    assert_eq!(item.width, Some(7.ppx()));
    assert_eq!(item.grid.row_start, Some(1));
    assert_eq!(item.grid.row_end, Some(3));
    assert_eq!(item.grid.column_start, Some(2));
    assert_eq!(item.grid.column_end, None);
    assert_eq!(color(&app, ".0.a"), red());
    assert_eq!(inherited(&app, ".0.a").font_size, 10.0.lpx());

    assert!(!inherited(&app, ".0.a").is_hidden);
    assert!(inherited(&app, ".0.b").is_hidden);
    assert_eq!(inherited(&app, ".0.c.text").font_size, 20.0.lpx());
}

#[test]
fn set_properties_win_over_stylesheet_and_lose_to_inline_style() {
    let content = layout(vec![
        ("a", Text::new().with_text("a").with_width(1.lpx()).arc()),
        ("b", Text::new().with_text("b").with_visible(true).arc()),
        ("c", Text::new().with_text("c").arc()),
    ])
    // The order of the calls doesn't matter.
    .with_style("padding-top: 5px")
    .with_padding(2.lpx())
    .with_padding_left(3.lpx())
    .with_style("padding-right: 6px");
    let app = app(
        content,
        "Layout { padding: 8px; gap: 4px } \
         Text { width: 9px; height: 7px !important; display: none }",
    );
    let style = container_style(&app, ".0");
    assert_eq!(style.padding.top, 5.ppx());
    assert_eq!(style.padding.right, 6.ppx());
    assert_eq!(style.padding.bottom, 2.ppx());
    assert_eq!(style.padding.left, 3.ppx());
    assert_eq!(style.gap.row, 4.ppx());

    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b"), Some(9));
    assert!(inherited(&app, ".0.a").is_hidden);
    assert!(!inherited(&app, ".0.b").is_hidden);
    assert!(inherited(&app, ".0.c").is_hidden);
}

#[test]
fn important_declaration_wins_over_set_property() {
    let content = layout(vec![(
        "a",
        Text::new().with_text("a").with_height(1.lpx()).arc(),
    )]);
    let app = app(content, "Text { height: 7px !important }");
    assert_eq!(item_style(&app, ".0.a").height, Some(7.ppx()));
}

#[test]
fn set_properties_are_not_shared_between_similar_widgets() {
    let content = layout(vec![
        ("a", Text::new().with_text("a").with_width(1.lpx()).arc()),
        ("b", Text::new().with_text("b").with_width(2.lpx()).arc()),
        ("c", Text::new().with_text("c").arc()),
    ]);
    let app = app(content, "Text { width: 9px }");
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b"), Some(2));
    assert_eq!(width(&app, ".0.c"), Some(9));
}

#[test]
fn set_property_change_restyles_one_widget() {
    let content = |padding: i32| {
        layout(vec![("a", Text::new().with_text("a").arc())]).with_padding(padding.lpx())
    };
    let mut app = app(content(1), "");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, content(2));
    assert_eq!(restyled(&app, &log), [".0"]);
    assert_eq!(container_style(&app, ".0").padding.top, 2.ppx());

    set_content(&mut app, content(2));
    assert_eq!(restyled(&app, &log), NO_PATHS);

    set_content(&mut app, content(2).with_color(red()));
    assert_eq!(restyled(&app, &log), [".0", ".0.a"]);
    assert_eq!(color(&app, ".0.a"), red());
}

// Changes of the tree.

#[test]
fn new_widgets_are_styled_after_events() {
    let mut app = my_app("MyForm Text { width: 3px; color: #ff0000 }");
    assert!(app.ui().find(&path(GREETING)).is_none());
    app.keyboard_input(
        &path(NAME),
        KeyboardInput::new(KeyCode::Char('a'), Action::Down),
    )
    .unwrap();
    assert_eq!(width(&app, GREETING), Some(3));
    assert_eq!(color(&app, GREETING), red());
}

#[test]
fn changed_class_and_inline_style_are_applied() {
    let content = |class: &'static str, style: &'static str| {
        layout(vec![(
            "a",
            Text::new()
                .with_text("a")
                .with_class(class)
                .with_style(style)
                .arc(),
        )])
        .arc()
    };
    let mut app = app(
        Text::new().with_text("placeholder"),
        ".x { width: 1px } \
        .y { width: 2px }",
    );
    let set_content = |app: &mut App, content: WidgetArc| {
        let (tree, system) = app.ui_and_system_mut();
        let root = tree.root();
        let proxy = tree.widget_mut(root).unwrap();
        proxy.downcast_mut::<Proxy>().unwrap().content = content;
        tree.expand(system, root).unwrap();
        tree.update_styles(system);
    };

    set_content(&mut app, content("x", "height: 5px"));
    let text = id(&app, ".0.a");
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(item_style(&app, ".0.a").height, Some(5.ppx()));

    set_content(&mut app, content("y", "height: 6px"));
    assert_eq!(id(&app, ".0.a"), text);
    assert_eq!(width(&app, ".0.a"), Some(2));
    assert_eq!(item_style(&app, ".0.a").height, Some(6.ppx()));

    set_content(&mut app, content("z", ""));
    assert_eq!(width(&app, ".0.a"), None);
    assert_eq!(item_style(&app, ".0.a").height, None);
}

// Incremental calculation.

const COMMENT: &str = ".0.form.0.comment";

/// Replaces the content built by the root `Proxy` and brings the tree up to date.
fn set_content(app: &mut App, content: impl Widget) {
    let (tree, system) = app.ui_and_system_mut();
    let root = tree.root();
    let proxy = tree.widget_mut(root).unwrap();
    proxy.downcast_mut::<Proxy>().unwrap().content = content.arc();
    tree.expand(system, root).unwrap();
    tree.update_styles(system);
}

/// Returns the paths of the widgets whose styles were calculated since the previous call.
fn restyled(app: &App, log: &IdLog) -> Vec<String> {
    let mut paths: Vec<KeyPath> = log
        .take()
        .into_iter()
        .map(|id| app.ui().path_of(id).unwrap())
        .collect();
    paths.sort();
    paths.iter().map(KeyPath::to_string).collect()
}

/// A layout with a class that contains a text and a nested layout with a text.
fn nested(class: &'static str) -> Layout {
    layout(vec![
        ("a", Text::new().with_text("a").arc()),
        (
            "b",
            layout(vec![("c", Text::new().with_text("c").arc())]).arc(),
        ),
    ])
    .with_class(class)
}

const NESTED_ALL: [&str; 4] = [".0", ".0.a", ".0.b", ".0.b.c"];
const NO_PATHS: [&str; 0] = [];

#[test]
fn first_calculation_covers_all_widgets() {
    let mut tree = new_tree(MyApp::new().boxed());
    let log = log_styles(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(log.take(), []);

    tree.update_styles();
    let mut ids = log.take();
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert_eq!(count, tree.len());

    tree.update_styles();
    assert_eq!(log.take(), []);
}

#[test]
fn ancestors_are_styled_before_descendants() {
    let mut tree = new_tree(MyApp::new().boxed());
    let log = log_styles(&mut tree);
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.update_styles();
    let order = log.take();
    for (index, id) in order.iter().enumerate() {
        if let Some(parent) = tree.parent(*id).unwrap() {
            let parent_index = order.iter().position(|item| *item == parent).unwrap();
            assert!(parent_index < index);
        }
    }
}

#[test]
fn unrelated_event_restyles_nothing() {
    let mut app = my_app(
        "Text { width: 1px }
        Button:active > Text { height: 2px }",
    );
    let log = log_styles(app.ui_mut());
    app.keyboard_input(
        &path(COMMENT),
        KeyboardInput::new(KeyCode::Char('a'), Action::Down),
    )
    .unwrap();
    assert_eq!(restyled(&app, &log), NO_PATHS);
    app.update_styles();
    assert_eq!(restyled(&app, &log), NO_PATHS);
}

#[test]
fn only_new_widgets_are_styled() {
    let mut app = my_app("Text { width: 1px }");
    let log = log_styles(app.ui_mut());
    app.keyboard_input(
        &path(NAME),
        KeyboardInput::new(KeyCode::Char('a'), Action::Down),
    )
    .unwrap();
    assert_eq!(restyled(&app, &log), [GREETING]);
    assert_eq!(width(&app, GREETING), Some(1));
}

#[test]
fn new_stylesheet_restyles_everything() {
    let mut app = my_app("Text { width: 1px }");
    let log = log_styles(app.ui_mut());
    add_css(&mut app, "Image { width: 2px }");
    assert_eq!(restyled(&app, &log), paths_sorted(&app));
}

fn paths_sorted(app: &App) -> Vec<String> {
    let mut paths: Vec<KeyPath> = paths(app).iter().map(|text| path(text)).collect();
    paths.sort();
    paths.iter().map(KeyPath::to_string).collect()
}

#[test]
fn class_change_without_dependent_rules_restyles_one_widget() {
    let mut app = app(
        nested("x"),
        ".x { width: 1px } \
        .y { width: 2px } \
        Layout > .z { top: 1px }",
    );
    let log = log_styles(app.ui_mut());
    set_content(&mut app, nested("y"));
    assert_eq!(restyled(&app, &log), [".0"]);
    assert_eq!(width(&app, ".0"), Some(2));

    // Nothing changes when the same content is built again.
    set_content(&mut app, nested("y"));
    assert_eq!(restyled(&app, &log), NO_PATHS);
}

#[test]
fn class_used_for_ancestors_restyles_descendants() {
    let mut app = app(nested("x"), ".y Text { width: 1px }");
    let log = log_styles(app.ui_mut());
    assert_eq!(width(&app, ".0.b.c"), None);

    set_content(&mut app, nested("y"));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b.c"), Some(1));

    set_content(&mut app, nested("z"));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    assert_eq!(width(&app, ".0.a"), None);
    assert_eq!(width(&app, ".0.b.c"), None);

    // Neither the old nor the new class is used for ancestors.
    set_content(&mut app, nested("x"));
    assert_eq!(restyled(&app, &log), [".0"]);
}

#[test]
fn inherited_change_restyles_descendants() {
    let mut app = app(nested("x"), ".y { color: #ff0000 }");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, nested("y"));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    for at in NESTED_ALL {
        assert_eq!(color(&app, at), red(), "{at}");
    }
    set_content(&mut app, nested("x"));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    assert_eq!(color(&app, ".0.b.c"), Color::BLACK);
}

#[test]
fn restyling_stops_at_unchanged_inherited_style() {
    let mut app = app(
        nested("x"),
        ".y { color: #ff0000 } \
        Layout > Layout { color: #00ff00 }",
    );
    let log = log_styles(app.ui_mut());
    set_content(&mut app, nested("y"));
    // The nested layout is checked, but its inherited style stays the same.
    assert_eq!(restyled(&app, &log), [".0", ".0.a", ".0.b"]);
    assert_eq!(color(&app, ".0.a"), red());
    assert_eq!(color(&app, ".0.b.c"), green());
}

#[test]
fn inline_style_change_restyles_one_widget() {
    let content = |style: &'static str| {
        layout(vec![("a", Text::new().with_text("a").arc())]).with_style(style)
    };
    let mut app = app(content("padding: 1px"), "");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, content("padding: 2px"));
    assert_eq!(restyled(&app, &log), [".0"]);
    assert_eq!(container_style(&app, ".0").padding.top, 2.ppx());

    set_content(&mut app, content("padding: 2px"));
    assert_eq!(restyled(&app, &log), NO_PATHS);

    set_content(&mut app, content("padding: 2px; color: #ff0000"));
    assert_eq!(restyled(&app, &log), [".0", ".0.a"]);
}

#[test]
fn pseudoclass_change_without_dependent_rules_restyles_one_widget() {
    let mut app = my_app(
        "Button { width: 1px } \
        Text:active { width: 2px }",
    );
    space_key(&mut app, SUBMIT, Action::Down);
    let log = log_styles(app.ui_mut());
    space_key(&mut app, SUBMIT, Action::Up);
    assert_eq!(restyled(&app, &log), [SUBMIT]);
}

#[test]
fn pseudoclass_used_for_ancestors_restyles_descendants() {
    let mut app = my_app("Button:active > Text { width: 2px }");
    space_key(&mut app, SUBMIT, Action::Down);
    assert_eq!(width(&app, SUBMIT_TEXT), Some(2));
    let log = log_styles(app.ui_mut());
    space_key(&mut app, SUBMIT, Action::Up);
    assert_eq!(restyled(&app, &log), [SUBMIT, SUBMIT_ICON, SUBMIT_TEXT]);
    assert_eq!(width(&app, SUBMIT_TEXT), None);
}

#[test]
fn pseudoclass_changing_inherited_style_restyles_descendants() {
    let mut app = my_app("Button:active { color: #ff0000 }");
    space_key(&mut app, SUBMIT, Action::Down);
    assert_eq!(color(&app, SUBMIT_TEXT), red());
    let log = log_styles(app.ui_mut());
    space_key(&mut app, SUBMIT, Action::Up);
    assert_eq!(restyled(&app, &log), [SUBMIT, SUBMIT_ICON, SUBMIT_TEXT]);
    assert_eq!(color(&app, SUBMIT_TEXT), Color::BLACK);
}

#[test]
fn enabled_change_restyles_descendants() {
    let mut app = app(nested("x"), "");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, nested("x").with_enabled(false));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    for at in NESTED_ALL {
        assert!(!is_enabled(&app, at), "{at}");
    }
    set_content(&mut app, nested("x").with_enabled(false));
    assert_eq!(restyled(&app, &log), NO_PATHS);
    set_content(&mut app, nested("x"));
    assert_eq!(restyled(&app, &log), NESTED_ALL);
    assert!(is_enabled(&app, ".0.b.c"));
}

#[test]
fn change_through_widget_mut_is_noticed() {
    let mut app = app(nested("x"), "Text:disabled { width: 2px }");
    let log = log_styles(app.ui_mut());
    let text = id(&app, ".0.a");

    // Access without a change.
    app.ui_mut().widget_mut(text).unwrap();
    app.update_styles();
    assert_eq!(restyled(&app, &log), NO_PATHS);

    let widget = app.ui_mut().widget_mut(text).unwrap();
    widget.common_mut().set_enabled(false);
    app.update_styles();
    assert_eq!(restyled(&app, &log), [".0.a"]);
    assert!(!is_enabled(&app, ".0.a"));
    assert_eq!(width(&app, ".0.a"), Some(2));
}

#[test]
fn removed_widgets_are_skipped() {
    let mut app = app(nested("x"), "");
    let log = log_styles(app.ui_mut());
    let inner = id(&app, ".0.b");
    let text = id(&app, ".0.b.c");
    let (tree, system) = app.ui_and_system_mut();
    tree.widget_mut(text)
        .unwrap()
        .common_mut()
        .set_enabled(false);
    tree.remove_subtree(system, inner).unwrap();
    tree.update_styles(system);
    assert_eq!(restyled(&app, &log), NO_PATHS);
}

#[test]
fn forced_restyle_passes_through_widget() {
    let content = |class: &'static str| {
        layout(vec![(
            "group",
            Group::new([("a", Text::new().with_text("a").arc())]).arc(),
        )])
        .with_class(class)
    };
    let mut app = app(content("x"), ".y Text { width: 1px }");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, content("y"));
    assert_eq!(restyled(&app, &log), [".0", ".0.group", ".0.group.a"]);
    assert_eq!(width(&app, ".0.group.a"), Some(1));
}

#[test]
fn new_variables_apply_to_inline_style() {
    let mut app = app(
        Text::new()
            .with_text("a")
            .with_style("width: var(--size, 1px)"),
        "",
    );
    assert_eq!(width(&app, ".0"), Some(1));
    add_css(&mut app, ":root { --size: 5px }");
    assert_eq!(width(&app, ".0"), Some(5));
}

#[test]
fn equal_styles_keep_their_allocations() {
    let mut app = app(nested("x"), ".x { color: #ff0000; padding: 1px }");
    let inherited_before = Arc::clone(inherited(&app, ".0"));
    let container_before: *const ContainerStyle = container_style(&app, ".0");
    let item_before: *const ItemStyle = item_style(&app, ".0");

    // Everything is calculated again, with the same results.
    add_css(&mut app, "Image { width: 1px }");
    assert!(Arc::ptr_eq(&inherited_before, inherited(&app, ".0")));
    assert!(Arc::ptr_eq(&inherited_before, inherited(&app, ".0.b.c")));
    assert!(ptr::eq(container_before, container_style(&app, ".0")));
    assert!(ptr::eq(item_before, item_style(&app, ".0")));

    add_css(&mut app, ".x { padding: 2px }");
    assert!(Arc::ptr_eq(&inherited_before, inherited(&app, ".0")));
    assert_eq!(container_style(&app, ".0").padding.top, 2.ppx());
    // The style that is still the same is kept.
    assert!(ptr::eq(item_before, item_style(&app, ".0")));
}

/// Builds a `Layout` with a `text`. A mouse press on the layout adds `css`
/// to the application and remembers whether that succeeded.
#[derive(Debug, Clone, Widget)]
struct Themer {
    #[property(required)]
    css: Property<&'static str>,
    failures: u32,
    common: WidgetCommon,
}

impl Themer {
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<()> {
        if event.data().state() != ElementState::Pressed {
            return Ok(());
        }
        if event.system().add_css(self.css()).is_err() {
            self.failures += 1;
        }
        Ok(())
    }
}

impl Build for Themer {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Layout::new()
            .after_mouse_input(ctx, Self::mouse_input)
            .with_child(
                "text",
                Text::new()
                    .with_text(format!("failures={}", self.failures))
                    .arc(),
            )?
            .arc()
            .into())
    }
}

fn themer_failures(app: &App) -> u32 {
    let themer = app.ui().widget(id(app, ".0")).unwrap();
    themer.downcast_ref::<Themer>().unwrap().failures
}

#[test]
fn handler_adds_css_to_the_system_of_the_tree() {
    let mut app = app(Themer::new("Text { color: #ff0000 }"), "");
    assert!(app.system().style_sheets().rules().is_empty());
    deliver_mouse(&mut app, ".0.0", ElementState::Pressed);
    assert_eq!(app.system().style_sheets().rules().len(), 1);
    assert_eq!(themer_failures(&app), 0);
}

#[test]
fn css_added_by_handler_applies_after_events_are_processed() {
    let mut app = app(Themer::new("Text { color: #ff0000 }"), "");
    let log = log_styles(app.ui_mut());
    assert_ne!(color(&app, ".0.0.text"), red());

    deliver_mouse(&mut app, ".0.0", ElementState::Released);
    assert_eq!(restyled(&app, &log), NO_PATHS);

    // A new stylesheet restyles everything.
    deliver_mouse(&mut app, ".0.0", ElementState::Pressed);
    assert_eq!(color(&app, ".0.0.text"), red());
    assert_eq!(restyled(&app, &log), paths_sorted(&app));
}

#[test]
fn css_added_by_handler_takes_priority_over_older_sheets() {
    let mut app = app(
        Themer::new("Text { color: #ff0000 }"),
        "Text { color: #0000ff }",
    );
    assert_eq!(color(&app, ".0.0.text"), blue());
    deliver_mouse(&mut app, ".0.0", ElementState::Pressed);
    assert_eq!(color(&app, ".0.0.text"), red());
}

#[test]
fn invalid_css_error_is_returned_to_the_handler() {
    let mut app = app(
        Themer::new("Text > { width: 1px }"),
        "Text { color: #0000ff }",
    );
    let log = log_styles(app.ui_mut());
    deliver_mouse(&mut app, ".0.0", ElementState::Pressed);
    assert_eq!(themer_failures(&app), 1);
    assert_eq!(app.system().style_sheets().rules().len(), 1);
    assert_eq!(color(&app, ".0.0.text"), blue());
    // Only the widgets affected by the handler and the re-build are restyled.
    assert!(restyled(&app, &log).len() < paths_sorted(&app).len());
}

// Sharing styles between similar widgets.

fn same_text_style(app: &App, first: &str, second: &str) -> bool {
    ptr::eq(text_style(app, first), text_style(app, second))
}

fn text(class: &'static str) -> WidgetArc {
    Text::new().with_text("a").with_class(class).arc()
}

#[test]
fn similar_siblings_share_styles() {
    let content = layout(vec![
        ("a", text("x")),
        ("b", text("x")),
        (
            "c",
            Text::new()
                .with_text("a")
                .with_class("x")
                .with_class("y")
                .arc(),
        ),
        ("d", Text::new().with_text("a").arc()),
        ("e", Text::new().with_text("a").arc()),
    ]);
    let css = ".x { width: 1px; color: #ff0000 }
               .y { height: 2px }";
    let mut app = app(content, css);
    assert!(same_text_style(&app, ".0.a", ".0.b"));
    assert!(Arc::ptr_eq(
        inherited(&app, ".0.a"),
        inherited(&app, ".0.b")
    ));
    assert!(same_text_style(&app, ".0.d", ".0.e"));
    assert!(!same_text_style(&app, ".0.a", ".0.c"));
    assert!(!same_text_style(&app, ".0.a", ".0.d"));
    assert_eq!(width(&app, ".0.b"), Some(1));
    assert_eq!(width(&app, ".0.c"), Some(1));
    assert_eq!(width(&app, ".0.d"), None);
    assert_eq!(color(&app, ".0.b"), red());

    // Shared styles are replaced together.
    add_css(&mut app, ".x { width: 3px }");
    assert!(same_text_style(&app, ".0.a", ".0.b"));
    assert_eq!(width(&app, ".0.a"), Some(3));
    assert_eq!(width(&app, ".0.b"), Some(3));
    assert_eq!(width(&app, ".0.c"), Some(3));
}

#[test]
fn sharing_does_not_skip_restyle_hook() {
    let content = layout(vec![("a", text("x")), ("b", text("x"))]);
    let mut app = app(content, "");
    let log = log_styles(app.ui_mut());
    add_css(&mut app, ".x { width: 1px }");
    assert_eq!(restyled(&app, &log), ["root", ".0", ".0.a", ".0.b"]);
}

#[test]
fn widgets_with_inline_style_do_not_share_styles() {
    let content = layout(vec![
        (
            "a",
            Text::new().with_text("a").with_style("width: 1px").arc(),
        ),
        (
            "b",
            Text::new().with_text("a").with_style("width: 2px").arc(),
        ),
        ("c", Text::new().with_text("a").arc()),
    ]);
    let app = app(content, "Text { height: 5px }");
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert_eq!(width(&app, ".0.b"), Some(2));
    assert_eq!(width(&app, ".0.c"), None);
}

#[test]
fn widgets_with_different_parents_do_not_share_styles() {
    let group = |class: &'static str| {
        layout(vec![("t", Text::new().with_text("a").arc())])
            .with_class(class)
            .arc()
    };
    let content = layout(vec![
        ("a", group("x")),
        ("b", group("y")),
        ("c", group("x")),
    ]);
    let app = app(content, ".x > Text { width: 1px }");
    assert_eq!(width(&app, ".0.a.t"), Some(1));
    assert_eq!(width(&app, ".0.b.t"), None);
    assert_eq!(width(&app, ".0.c.t"), Some(1));
}

#[test]
fn widgets_with_different_pseudoclasses_do_not_share_styles() {
    let content = layout(vec![
        ("a", Text::new().with_text("a").arc()),
        ("b", Text::new().with_text("a").with_enabled(false).arc()),
        ("c", Text::new().with_text("a").arc()),
    ]);
    let app = app(content, "Text:disabled { width: 1px }");
    assert_eq!(width(&app, ".0.a"), None);
    assert_eq!(width(&app, ".0.b"), Some(1));
    assert_eq!(width(&app, ".0.c"), None);
    assert!(same_text_style(&app, ".0.a", ".0.c"));
}

#[test]
fn widgets_with_different_types_do_not_share_styles() {
    let content = layout(vec![
        ("a", Text::new().with_text("a").arc()),
        ("b", Image::new(test_pixmap()).arc()),
        ("c", Layout::new().arc()),
    ]);
    let app = app(content, "* { width: 1px }");
    let tree = app.ui();
    assert!(tree.style_at::<TextStyle>(&path(".0.a")).is_ok());
    assert!(tree.style_at::<ImageStyle>(&path(".0.b")).is_ok());
    assert!(tree.container_style(id(&app, ".0.c")).is_ok());
    assert!(tree.container_style(id(&app, ".0.a")).is_err());
    assert!(tree.container_style(id(&app, ".0.b")).is_err());
    for at in [".0.a", ".0.b", ".0.c"] {
        assert_eq!(width(&app, at), Some(1), "{at}");
    }
}

#[test]
fn widgets_built_by_one_widget_share_styles() {
    let content = layout(vec![(
        "group",
        Group::new([("a", text("x")), ("b", text("x"))]).arc(),
    )])
    .with_class("y");
    let app = app(content, ".y .x { width: 1px }");
    assert!(same_text_style(&app, ".0.group.a", ".0.group.b"));
    assert_eq!(width(&app, ".0.group.b"), Some(1));
}

#[test]
fn unchanged_sibling_keeps_its_style_when_another_one_changes() {
    let content = |class: &'static str| layout(vec![("a", text(class)), ("b", text("x"))]);
    let mut app = app(content("x"), ".y { width: 1px }");
    let before: *const TextStyle = text_style(&app, ".0.b");
    let log = log_styles(app.ui_mut());
    set_content(&mut app, content("y"));
    assert_eq!(restyled(&app, &log), [".0.a"]);
    assert_eq!(width(&app, ".0.a"), Some(1));
    assert!(ptr::eq(before, text_style(&app, ".0.b")));
}

#[test]
fn widget_is_notified_when_its_style_changes() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(StyleTracked::new("a", &log).boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    assert_eq!(log.take(), Vec::<String>::new());

    // First calculation.
    tree.update_styles();
    assert_eq!(log.take(), ["style a 13"]);

    // Nothing to calculate.
    tree.update_styles();
    assert_eq!(log.take(), Vec::<String>::new());

    // The style is calculated again with the same result.
    let styles = log_styles(&mut tree);
    tree.system_mut()
        .add_css("Image { font-size: 30px }")
        .unwrap();
    tree.update_styles();
    assert!(styles.take().contains(&root));
    assert_eq!(log.take(), Vec::<String>::new());

    tree.system_mut()
        .add_css("StyleTracked { font-size: 20px }")
        .unwrap();
    tree.update_styles();
    assert_eq!(log.take(), ["style a 20"]);

    // A change of the item style or of the container style is reported too.
    tree.system_mut()
        .add_css("StyleTracked { width: 5px }")
        .unwrap();
    tree.update_styles();
    assert_eq!(log.take(), ["style a 20"]);
    tree.system_mut()
        .add_css("StyleTracked { padding: 1px }")
        .unwrap();
    tree.update_styles();
    assert_eq!(log.take(), ["style a 20"]);
    tree.system_mut().add_css("Text { padding: 1px }").unwrap();
    tree.update_styles();
    assert_eq!(log.take(), Vec::<String>::new());
}

#[test]
fn widget_is_notified_when_inherited_value_changes() {
    let log = LifecycleLog::default();
    let content = layout(vec![
        ("a", StyleTracked::new("a", &log).arc()),
        ("b", StyleTracked::new("b", &log).arc()),
    ]);
    let mut app = app(content, "");
    // The order of siblings is not specified.
    let take_sorted = || {
        let mut calls = log.take();
        calls.sort();
        calls
    };
    assert_eq!(take_sorted(), ["style a 13", "style b 13"]);

    add_css(&mut app, "Layout { font-size: 20px }");
    assert_eq!(take_sorted(), ["style a 20", "style b 20"]);

    // A change of the computed style of another widget is not reported.
    add_css(&mut app, "Layout { padding: 1px }");
    assert_eq!(log.take(), Vec::<String>::new());
}

#[test]
#[traced_test]
fn failed_style_changed_is_logged() {
    let log = LifecycleLog::default();
    let mut tree = new_tree(StyleTracked::new("a", &log).failing().boxed());
    let root = tree.root();
    tree.expand(root).unwrap();
    tree.update_styles();
    assert_eq!(log.take(), ["style a 13"]);
    assert!(logs_contain(
        "`style_changed` handler failed: cannot style \"a\""
    ));
    // The style is stored anyway.
    assert!(tree.inherited_style(root).is_ok());
}
