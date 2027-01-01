use {
    crate::{
        app::App,
        bind::{Bind, bind, bind_some},
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::KeyboardInput,
        key::KeyPath,
        test_widgets::{KeyCode, key_input, test_app_with_font},
        widget::{Build, Widget, WidgetCommon},
        widgets::{Block, TabBar, TextInput},
    },
    derive_more::Debug,
    winit::{event::ElementState, keyboard::NamedKey},
};

#[derive(Debug, Clone, Default)]
struct Address {
    city: String,
}

/// Builds inputs bound to different places.
#[derive(Debug, Clone, Default, Widget)]
struct Form {
    name: String,
    address: Address,
    items: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Form {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let input = TextInput::new;
        let mut layout = Block::vertical()
            .with_child(
                input()
                    .bind_value(ctx, bind!(self.name))
                    .with_key("name")
                    .arc(),
            )?
            // Another view of the same value.
            .with_child(
                input()
                    .bind_value(ctx, bind!(self.name))
                    .with_key("same")
                    .arc(),
            )?
            .with_child(
                input()
                    .bind_value(ctx, bind!(self.address.city))
                    .with_key("city")
                    .arc(),
            )?;
        for index in 0..self.items.len() {
            let item = input().bind_value(ctx, bind!(self.items[index]));
            layout = layout.with_child(item.with_key(index).arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn form(app: &App) -> &Form {
    app.ui().widget_at::<Form>(&path("root")).unwrap()
}

fn value<'a>(app: &'a App, input: &str) -> &'a str {
    app.ui()
        .widget_at::<TextInput>(&path(input))
        .unwrap()
        .value()
}

fn press(app: &mut App, input: &str, char: char) {
    let key = key_input(KeyCode::Char(char), ElementState::Pressed);
    app.keyboard_input(&path(input), key).unwrap();
}

#[test]
fn binding_works_in_both_directions() {
    let mut app = test_app_with_font(Form {
        name: "a".into(),
        ..Form::default()
    });
    assert_eq!(value(&app, ".#0.name"), "a");
    // The cursor is at the start of the text that the input was created with.
    press(&mut app, ".#0.name", 'b');
    assert_eq!(form(&app).name, "ba");
    assert_eq!(value(&app, ".#0.name"), "ba");
    assert_eq!(value(&app, ".#0.same"), "ba");
    // The cursor is at the end of the text that has replaced the text of the input.
    press(&mut app, ".#0.same", 'c');
    assert_eq!(form(&app).name, "bac");
    assert_eq!(value(&app, ".#0.name"), "bac");
}

#[test]
fn place_can_be_nested() {
    let mut app = test_app_with_font(Form {
        items: vec!["x".into(), "y".into()],
        ..Form::default()
    });
    press(&mut app, ".#0.city", 'a');
    press(&mut app, ".#0.1", 'b');
    let form = form(&app);
    assert_eq!(form.address.city, "a");
    assert_eq!(form.items, ["x", "by"]);
    assert_eq!(form.name, "");
}

#[test]
fn new_keeps_value_and_calls_handler() {
    let mut app = test_app_with_font(Form::default());
    let root = app.ui().root();
    let mut form = Form::default();
    let bind = Bind::new(5, |form: &mut Form, event: Event<'_, i32>| {
        form.name = format!("requested {}", event.data());
        Ok(())
    });
    assert_eq!(*bind.value(), 5);
    assert_eq!(format!("{bind:?}"), "Bind { value: 5, .. }");
    let handler = bind.into_handler();
    handler(&mut form, Event::new(7, app.system_mut(), root)).unwrap();
    assert_eq!(form.name, "requested 7");
    handler(&mut form, Event::new(8, app.system_mut(), root)).unwrap();
    assert_eq!(form.name, "requested 8");
}

/// Builds tab bars bound to places that always have a value.
#[derive(Debug, Clone, Default, Widget)]
struct Tabs {
    tab: usize,
    tabs: Vec<usize>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Tabs {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let bar = || TabBar::new().with_tabs(["A", "B", "C"]);
        let mut layout = Block::vertical().with_child(
            bar()
                .bind_current_tab(ctx, bind_some!(self.tab))
                .with_key("tab")
                .arc(),
        )?;
        for index in 0..self.tabs.len() {
            let item = bar().bind_current_tab(ctx, bind_some!(self.tabs[index]));
            layout = layout.with_child(item.with_key(index).arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn current_tab(app: &App, bar: &str) -> Option<usize> {
    let bar = app.ui().widget_at::<TabBar>(&path(bar)).unwrap();
    bar.current_tab().copied()
}

fn press_named(app: &mut App, bar: &str, key: NamedKey) {
    let key = KeyboardInput::named(key, ElementState::Pressed);
    app.keyboard_input(&path(bar), key).unwrap();
}

#[test]
fn optional_property_is_bound_to_place_with_value() {
    let mut app = test_app_with_font(Tabs {
        tab: 1,
        tabs: vec![0, 2],
        ..Tabs::default()
    });
    // The property always has a value.
    assert_eq!(current_tab(&app, ".#0.tab"), Some(1));
    assert_eq!(current_tab(&app, ".#0.0"), Some(0));
    assert_eq!(current_tab(&app, ".#0.1"), Some(2));

    press_named(&mut app, ".#0.tab", NamedKey::ArrowRight);
    let tabs = app.ui().widget_at::<Tabs>(&path("root")).unwrap();
    assert_eq!(tabs.tab, 2);
    assert_eq!(current_tab(&app, ".#0.tab"), Some(2));

    press_named(&mut app, ".#0.1", NamedKey::Home);
    let tabs = app.ui().widget_at::<Tabs>(&path("root")).unwrap();
    assert_eq!(tabs.tabs, [0, 0]);
    assert_eq!(tabs.tab, 2);
}

#[test]
fn some_wraps_value_and_ignores_request_of_none() {
    let mut app = test_app_with_font(Form::default());
    let root = app.ui().root();
    let mut form = Form::default();
    let bind = Bind::some(5, |form: &mut Form, event: Event<'_, i32>| {
        form.name = format!("requested {}", event.data());
        Ok(())
    });
    assert_eq!(*bind.value(), Some(5));
    let handler = bind.into_handler();
    handler(&mut form, Event::new(Some(7), app.system_mut(), root)).unwrap();
    assert_eq!(form.name, "requested 7");
    handler(&mut form, Event::new(None, app.system_mut(), root)).unwrap();
    assert_eq!(form.name, "requested 7");
    handler(&mut form, Event::new(Some(8), app.system_mut(), root)).unwrap();
    assert_eq!(form.name, "requested 8");
}

#[test]
fn error_of_handler_of_some_is_returned() {
    let mut app = test_app_with_font(Form::default());
    let root = app.ui().root();
    let mut form = Form::default();
    let bind = Bind::some(5, |_: &mut Form, _: Event<'_, i32>| {
        anyhow::bail!("rejected")
    });
    let handler = bind.into_handler();
    let result = handler(&mut form, Event::new(Some(7), app.system_mut(), root));
    assert_eq!(result.unwrap_err().to_string(), "rejected");
    handler(&mut form, Event::new(None, app.system_mut(), root)).unwrap();
}
