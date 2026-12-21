use {
    super::*,
    crate::declarative::{
        app::App,
        event::event_queue,
        key::{Key, KeyPath},
        test_widgets::{
            emit_mouse_input, log_events, log_renders, mouse_input_event, render_standalone,
            rendered_children, test_app,
        },
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags, WidgetBox, WidgetCommon, update_field},
    },
    winit::event::ElementState,
};

/// Renders a text input and records the values reported by `value_edited`.
#[derive(Debug, Clone, Default)]
struct Host {
    /// Whether the value of the input is specified (as `name`).
    controlled: bool,
    /// Whether edits of a controlled input are accepted.
    read_only: bool,
    name: String,
    edits: Vec<String>,
    common: WidgetCommon,
}

impl Host {
    fn controlled(name: &str) -> Self {
        Self {
            controlled: true,
            name: name.into(),
            ..Self::default()
        }
    }

    fn name_edited(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        let value = event.into_data();
        self.edits.push(value.clone());
        if !self.read_only {
            self.name = value;
        }
        Ok(())
    }
}

impl Render for Host {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut input = TextInput::new().on_value_edited(ctx, Self::name_edited);
        if self.controlled {
            input = input.with_value(&self.name);
        }
        Ok(input.arc().into())
    }
}

impl Widget for Host {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            controlled,
            read_only,
            name: _,
            edits: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.controlled, controlled);
        flags |= update_field(&mut self.read_only, read_only);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.tree().find(&path(at)).unwrap()
}

fn host(app: &App) -> &Host {
    app.tree().widget_at::<Host>(&path("root")).unwrap()
}

fn host_mut(app: &mut App) -> &mut Host {
    let root = app.tree().root();
    let widget = app.tree_mut().widget_mut(root).unwrap();
    widget.downcast_mut().unwrap()
}

/// Value of the text input.
fn value(app: &App) -> &str {
    app.tree()
        .widget_at::<TextInput>(&path(".0"))
        .unwrap()
        .value()
}

/// Text displayed by the text input.
fn displayed(app: &App) -> &str {
    app.tree()
        .widget_at::<Text>(&path(".0.0.text"))
        .unwrap()
        .text()
}

fn press(app: &mut App, key: KeyCode) {
    app.keyboard_input(&path(".0.0"), KeyboardInput::new(key, Action::Down))
        .unwrap();
}

fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

// Properties.

#[test]
fn new_has_empty_value() {
    assert_eq!(TextInput::new().value(), "");
}

#[test]
fn with_value() {
    assert_eq!(TextInput::new().with_value("abc").value(), "abc");
}

#[test]
fn update_takes_specified_value() {
    let mut input = TextInput::new().with_value("old");
    assert!(
        input
            .update(&TextInput::new().with_value("new"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "new");
    assert!(
        !input
            .update(&TextInput::new().with_value("new"))
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
}

#[test]
fn update_retains_unspecified_value() {
    let mut input = TextInput::new();
    input.value.set_if_unspecified("typed".into());
    assert!(
        !input
            .update(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "typed");
}

#[test]
fn update_resets_value_that_is_no_longer_specified() {
    let mut input = TextInput::new().with_value("old");
    assert!(
        input
            .update(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    assert_eq!(input.value(), "");
}

#[test]
fn update_rejects_other_type() {
    let mut input = TextInput::new().with_value("old");
    assert_eq!(input.update(&Text::new("new")), Err(TypeMismatch));
    assert_eq!(input.value(), "old");
}

#[test]
fn update_replaces_handlers_without_modification() {
    let (sender, queue) = event_queue(10);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut input = TextInput::new();
    let new = TextInput::new().on_value_edited(&ctx, Host::name_edited);
    assert!(
        !input
            .update(&new)
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    input.value_edited.emit("a".into());
    assert_eq!(queue.pop().unwrap().target(), WidgetId::for_tests(1));

    assert!(
        !input
            .update(&TextInput::new())
            .unwrap()
            .contains(UpdateFlags::data_modified)
    );
    input.value_edited.emit("a".into());
    assert!(queue.is_empty());
}

#[test]
fn clone_box() {
    let copy = TextInput::new().with_value("abc").clone_box();
    assert_eq!(copy.downcast_ref::<TextInput>().unwrap().value(), "abc");
}

// Rendered widgets.

#[test]
fn renders_layout_with_text() {
    let rendered = render_standalone(&TextInput::new().with_value("abc")).unwrap();
    let layout = rendered.downcast_ref::<Layout>().unwrap();
    let children = rendered_children(layout);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("text")]);
    let text = children.get(&Key::from("text")).unwrap();
    assert_eq!(text.downcast_ref::<Text>().unwrap().text(), "abc");
    assert_eq!(
        layout
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        1
    );
    assert_eq!(
        layout
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
}

#[test]
fn tree_shape() {
    let app = test_app(Host::controlled("abc")).unwrap();
    let paths: Vec<_> = app
        .tree()
        .dump()
        .lines()
        .map(|line| line.split(" {").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        paths,
        ["root Host", ".0 TextInput", ".0.0 Layout", ".0.0.text Text",]
    );
    assert_eq!(displayed(&app), "abc");
}

// Editing an input without a specified value.

#[test]
fn typing_updates_unspecified_value() {
    let mut app = test_app(Host::default()).unwrap();
    type_text(&mut app, "ab");
    press(&mut app, KeyCode::Space);
    type_text(&mut app, "c");
    assert_eq!(value(&app), "ab c");
    assert_eq!(displayed(&app), "ab c");
    assert_eq!(host(&app).edits, ["a", "ab", "ab ", "ab c"]);
}

#[test]
fn backspace_removes_last_character() {
    let mut app = test_app(Host::default()).unwrap();
    type_text(&mut app, "aé");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(value(&app), "a");
    assert_eq!(displayed(&app), "a");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(value(&app), "");
    assert_eq!(host(&app).edits, ["a", "aé", "a", ""]);
}

#[test]
fn input_that_does_not_change_value_emits_nothing() {
    let mut app = test_app(Host::default()).unwrap();
    let input = id(&app, ".0");
    let events = log_events(app.tree_mut());
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Enter);
    let release = KeyboardInput::new(KeyCode::Char('a'), Action::Up);
    app.keyboard_input(&path(".0.0"), release).unwrap();
    // Only the text input itself is called.
    assert_eq!(events.take(), [input, input, input]);
    assert_eq!(value(&app), "");
    assert!(host(&app).edits.is_empty());
}

#[test]
fn mouse_input_is_ignored() {
    let mut app = test_app(Host::default()).unwrap();
    let events = log_events(app.tree_mut());
    let click = mouse_input_event(ElementState::Pressed);
    emit_mouse_input(&mut app, &path(".0.0"), click).unwrap();
    assert_eq!(events.take(), []);
}

#[test]
fn unspecified_value_survives_render_of_parent() {
    let mut app = test_app(Host::default()).unwrap();
    type_text(&mut app, "ab");
    let root = app.tree().root();
    let (tree, system) = app.tree_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "ab");
    assert_eq!(displayed(&app), "ab");
}

#[test]
fn typing_without_handler_updates_unspecified_value() {
    let mut app = test_app(TextInput::new()).unwrap();
    let key = KeyboardInput::new(KeyCode::Char('a'), Action::Down);
    app.keyboard_input(&path(".0"), key).unwrap();
    let input = app.tree().widget_at::<TextInput>(&path("root")).unwrap();
    assert_eq!(input.value(), "a");
    let text = app.tree().widget_at::<Text>(&path(".0.text")).unwrap();
    assert_eq!(text.text(), "a");
}

// Editing an input with a specified value.

#[test]
fn specified_value_follows_handler() {
    let mut app = test_app(Host::controlled("ab")).unwrap();
    let (host_id, input) = (id(&app, "root"), id(&app, ".0"));
    let events = log_events(app.tree_mut());
    let renders = log_renders(app.tree_mut());

    type_text(&mut app, "c");
    assert_eq!(events.take(), [input, host_id]);
    // The layout that receives the key is rendered. Both handlers run before
    // the rest is rendered, so the input is rendered once, with the new value.
    let layout = id(&app, ".0.0");
    assert_eq!(
        renders.take(),
        [layout, host_id, input, layout, id(&app, ".0.0.text")]
    );
    assert_eq!(host(&app).name, "abc");
    assert_eq!(value(&app), "abc");
    assert_eq!(displayed(&app), "abc");

    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(host(&app).edits, ["abc", "ab", "a"]);
    assert_eq!(displayed(&app), "a");
}

#[test]
fn specified_value_stays_if_handler_does_not_change_it() {
    let mut app = test_app(Host::controlled("ab")).unwrap();
    host_mut(&mut app).read_only = true;
    type_text(&mut app, "cd");
    press(&mut app, KeyCode::Backspace);
    // Each edit is reported relative to the value that stayed.
    assert_eq!(host(&app).edits, ["abc", "abd", "a"]);
    assert_eq!(value(&app), "ab");
    assert_eq!(displayed(&app), "ab");
}

#[test]
fn value_specified_by_parent_replaces_typed_value() {
    let mut app = test_app(Host::default()).unwrap();
    type_text(&mut app, "typed");
    let root = app.tree().root();
    let host = host_mut(&mut app);
    host.controlled = true;
    host.name = "given".into();
    let (tree, system) = app.tree_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "given");
    assert_eq!(displayed(&app), "given");

    // Without a specified value the input starts from the default again.
    host_mut(&mut app).controlled = false;
    let (tree, system) = app.tree_and_system_mut();
    tree.expand(system, root).unwrap();
    assert_eq!(value(&app), "");
    assert_eq!(displayed(&app), "");
}
