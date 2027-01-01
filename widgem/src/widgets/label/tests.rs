use {
    super::*,
    crate::{
        app::App,
        key::{Key, KeyPath},
        style::Theme,
        test_widgets::{
            KeyCode, UpdateForTests, accessibility_changes, accessibility_tree, built_children,
            click_at, key_input, log_builds, log_events, log_layouts, log_lifecycle,
            log_size_hints, log_styles, test_app_builder, test_app_with_font, test_font_path,
        },
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags},
        widget_ref::WidgetRef,
        widgets::{Block, TextInput, Window},
    },
    derive_more::Debug,
    winit::event::ElementState,
};

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn accessibility(widget: &impl AsRef<Accessibility>) -> &Accessibility {
    widget.as_ref()
}

// Properties.

#[test]
fn label_builds_text() {
    let label = Label::new("Name");
    assert_eq!(label.text(), "Name");
    let children = built_children(&label);
    assert_eq!(children.keys().collect::<Vec<_>>(), [&Key::from("text")]);
    let text = children.get(&Key::from("text")).unwrap();
    let text = text.downcast_ref::<Text>().unwrap();
    assert_eq!(text.text(), "Name");
    assert!(!text.is_editable());
    assert!(text.is_multiline());
}

#[test]
fn text_change_is_data_modified() {
    let mut label = Label::new("old");
    assert_eq!(
        label.update_for_tests(&Label::new("new")),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(label.text(), "new");
    assert_eq!(
        label.update_for_tests(&Label::new("new")),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(
        label.update_for_tests(&Text::new().with_text("new")),
        Err(TypeMismatch)
    );
}

#[test]
fn plain_label_has_no_refs() {
    let label = Label::new("Name");
    assert_eq!(label.common().refs(), []);
    assert_eq!(accessibility(&label).labelled_by(), []);
    assert_eq!(label.accessibility_delegate(), Some(path(".text")));
}

#[test]
fn ref_is_attached_to_label_and_names_label_of_input() {
    let label_ref = WidgetRef::new();
    let label = Label::new("Name").with_ref(label_ref);
    assert_eq!(label.text(), "Name");
    assert_eq!(label.common().refs(), [label_ref.id()]);
    assert_eq!(accessibility(&label).labelled_by(), []);

    let input = TextInput::new().with_labelled_by(label_ref);
    assert_eq!(accessibility(&input).labelled_by(), [label_ref.id()]);
    assert_eq!(input.common().refs(), []);
}

#[test]
fn ref_change_of_label_or_input_is_not_data_modified() {
    let mut label = Label::new("Name").with_ref(WidgetRef::new());
    let new = WidgetRef::new();
    assert_eq!(
        label.update_for_tests(&Label::new("Name").with_ref(new)),
        Ok(UpdateFlags::refs_modified)
    );
    assert_eq!(label.common().refs(), [new.id()]);
    assert_eq!(
        label.update_for_tests(&Label::new("Name").with_ref(new)),
        Ok(UpdateFlags::empty())
    );

    let mut input = TextInput::new().with_labelled_by(WidgetRef::<Label>::new());
    assert_eq!(
        input.update_for_tests(&TextInput::new().with_labelled_by(new)),
        Ok(UpdateFlags::accessibility_modified)
    );
    assert_eq!(accessibility(&input).labelled_by(), [new.id()]);
}

// Accessibility.

/// Creates an application without a theme whose root widget is a window
/// with a `TextInput` at `.input` and its label with a padding at `.label`.
fn labelled_input_app() -> App {
    let label = WidgetRef::new();
    let window = Window::new("window")
        .with_child(
            TextInput::new()
                .with_labelled_by(label)
                .with_key("input")
                .arc(),
        )
        .unwrap()
        .with_child(Label::new("Name").with_ref(label).with_key("label").arc())
        .unwrap();
    test_app_builder(window)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css(
            "
            TextInput { width: 100px }
            Label { padding: 4px }
            ",
        )
        .unwrap()
        .build()
        .unwrap()
}

#[test]
fn input_reports_its_label_and_label_is_described_by_its_text() {
    let mut app = labelled_input_app();
    let tree = accessibility_tree(&mut app, &path("root"));
    // The node of the text of the label has the bounds of the label,
    // and the run has the position of the text.
    assert_eq!(
        tree,
        "tree root=root\n\
         root: Window label=\"window\" children=[.input.#0, .label.text]\n\
         .input.#0: TextInput labelled_by=[.label.text] value=\"\" bounds=0,0 100x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=0,0 100x16\n\
         .label.text: Label value=\"Name\" bounds=0,16 45x24 children=[+2]\n\
         +2: TextRun value=\"Name\" bounds=4,20 37x16\n\
         focus=.input.#0\n"
    );
}

#[test]
fn plain_label_is_not_reported_as_a_label_of_anything() {
    let window = Window::new("window")
        .with_child(TextInput::new().with_key("input").arc())
        .unwrap()
        .with_child(Label::new("Name").with_key("label").arc())
        .unwrap();
    let mut app = test_app_with_font(window);
    let tree = accessibility_tree(&mut app, &path("root"));
    assert!(tree.contains(".label.text: Label value=\"Name\""));
    assert!(!tree.contains("labelled_by"));
}

// Focus.

/// Builds a window with the text input `a`, a label and the text input `b`
/// inside the layout `form`. The label is linked to `b` with a reference created in `build`.
#[derive(Debug, Clone, Default, Widget)]
struct Form {
    /// Whether the label is not linked to `b`.
    is_unlinked: bool,
    /// Whether `b` is disabled.
    is_target_disabled: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Form {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let label_ref = ctx.new_ref();
        let label = if self.is_unlinked {
            Label::new("Name")
        } else {
            Label::new("Name").with_ref(label_ref)
        };
        let b = TextInput::new()
            .with_labelled_by(label_ref)
            .with_enabled(!self.is_target_disabled);
        let form = Block::vertical()
            .with_child(TextInput::new().with_key("a").arc())?
            .with_child(label.with_key("label").arc())?
            .with_child(b.with_key("b").arc())?;
        Ok(Window::new("window")
            .with_child(form.with_key("form").arc())?
            .arc()
            .into())
    }
}

/// Changes the `Form` and builds it again.
fn change_form(app: &mut App, change: impl FnOnce(&mut Form)) {
    let root = app.ui().root();
    let widget = app.ui_mut().widget_mut(root).unwrap();
    change(widget.downcast_mut().unwrap());
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
}

/// Paths of the widgets of a `Form` that have the `:focus` pseudo-class.
fn with_focus(app: &App) -> Vec<&'static str> {
    let paths = [
        ".#0.form.a",
        ".#0.form.a.#0",
        ".#0.form.label",
        ".#0.form.label.text",
        ".#0.form.b",
        ".#0.form.b.#0",
    ];
    let is_focused = |at: &&str| app.ui().is_focused(id(app, at)).unwrap();
    paths.into_iter().filter(is_focused).collect()
}

fn input_value<'a>(app: &'a App, at: &str) -> &'a str {
    app.ui().widget_at::<TextInput>(&path(at)).unwrap().value()
}

#[test]
fn click_on_label_focuses_input() {
    let mut app = test_app_with_font(Form::new());
    let window = id(&app, ".#0");
    // Labels cannot receive the focus.
    assert_eq!(app.ui().focusable_widgets(window).count(), 2);
    assert_eq!(with_focus(&app), [".#0.form.a", ".#0.form.a.#0"]);

    click_at(&mut app, &path(".#0.form.label"));
    assert_eq!(with_focus(&app), [".#0.form.b", ".#0.form.b.#0"]);
    let key = key_input(KeyCode::Char('x'), ElementState::Pressed);
    app.window_keyboard_input(window, key).unwrap();
    assert_eq!(input_value(&app, ".#0.form.b"), "x");
    assert_eq!(input_value(&app, ".#0.form.a"), "");
}

#[test]
fn click_on_plain_label_keeps_focus() {
    let mut app = test_app_with_font(Form::new());
    change_form(&mut app, |form| form.is_unlinked = true);
    click_at(&mut app, &path(".#0.form.label"));
    assert_eq!(with_focus(&app), [".#0.form.a", ".#0.form.a.#0"]);
}

#[test]
fn click_on_label_of_disabled_input_keeps_focus() {
    let mut app = test_app_with_font(Form::new());
    change_form(&mut app, |form| form.is_target_disabled = true);
    click_at(&mut app, &path(".#0.form.label"));
    assert_eq!(with_focus(&app), [".#0.form.a", ".#0.form.a.#0"]);

    // The link works again when the input is enabled.
    change_form(&mut app, |form| form.is_target_disabled = false);
    click_at(&mut app, &path(".#0.form.label"));
    assert_eq!(with_focus(&app), [".#0.form.b", ".#0.form.b.#0"]);
}

#[test]
fn rebuild_keeps_the_refs_and_does_nothing_else() {
    let mut app = test_app_with_font(Form::new());
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(tree.contains(" labelled_by=[.#0.form.label.text] "));
    let label_ref = |app: &App| {
        let label = app.ui().widget_at::<Label>(&path(".#0.form.label"));
        label.unwrap().common().refs()[0]
    };
    let old_ref = label_ref(&app);

    let builds = log_builds(app.ui_mut());
    let events = log_events(app.ui_mut());
    let styles = log_styles(app.ui_mut());
    let layouts = log_layouts(app.ui_mut());
    let size_hints = log_size_hints(app.ui_mut());
    let lifecycle = log_lifecycle(app.ui_mut());
    change_form(&mut app, |_| {});
    app.update_styles();
    app.update_layout();

    // The label and the labelled input have the same reference.
    assert_eq!(label_ref(&app), old_ref);
    let input = app.ui().widget_at::<TextInput>(&path(".#0.form.b"));
    assert_eq!(
        accessibility(input.unwrap()).labelled_by(),
        [label_ref(&app)]
    );
    // Only the widgets whose built widgets are compared with the new ones are built
    // again: the label, the inputs and their texts are not.
    assert_eq!(
        builds.take(),
        [id(&app, "root"), id(&app, ".#0"), id(&app, ".#0.form")]
    );
    // Nothing else is done: no widget is added or removed, no handler is called,
    // no style or size is calculated, nothing is arranged again, and assistive
    // technologies are not told anything, as the link is between the same widgets.
    assert_eq!(lifecycle.take(), []);
    assert_eq!(events.take(), []);
    assert_eq!(styles.take(), []);
    assert_eq!(size_hints.take(), []);
    assert_eq!(layouts.take(), []);
    assert_eq!(accessibility_changes(&mut app, &path(".#0")), "");

    click_at(&mut app, &path(".#0.form.label"));
    assert_eq!(with_focus(&app), [".#0.form.b", ".#0.form.b.#0"]);
}
