use {
    crate::{
        app::App,
        bind::{Bind, bind},
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        key::KeyPath,
        test_widgets::{KeyCode, key_input, test_app_with_font},
        widget::{Build, Widget, WidgetCommon},
        widgets::{Block, TextInput},
    },
    derive_more::Debug,
    winit::event::ElementState,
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
            .with_child("name", input().bind_value(ctx, bind!(self.name)).arc())?
            // Another view of the same value.
            .with_child("same", input().bind_value(ctx, bind!(self.name)).arc())?
            .with_child(
                "city",
                input().bind_value(ctx, bind!(self.address.city)).arc(),
            )?;
        for index in 0..self.items.len() {
            let item = input().bind_value(ctx, bind!(self.items[index]));
            layout = layout.with_child(index, item.arc())?;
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
    assert_eq!(value(&app, ".0.name"), "a");
    // The cursor is at the start of the text that the input was created with.
    press(&mut app, ".0.name", 'b');
    assert_eq!(form(&app).name, "ba");
    assert_eq!(value(&app, ".0.name"), "ba");
    assert_eq!(value(&app, ".0.same"), "ba");
    // The cursor is at the end of the text that has replaced the text of the input.
    press(&mut app, ".0.same", 'c');
    assert_eq!(form(&app).name, "bac");
    assert_eq!(value(&app, ".0.name"), "bac");
}

#[test]
fn place_can_be_nested() {
    let mut app = test_app_with_font(Form {
        items: vec!["x".into(), "y".into()],
        ..Form::default()
    });
    press(&mut app, ".0.city", 'a');
    press(&mut app, ".0.1", 'b');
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
