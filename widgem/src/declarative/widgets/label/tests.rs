use {
    super::*,
    crate::declarative::{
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
fn plain_label_has_no_slot() {
    let label = Label::new("Name");
    assert_eq!(accessibility(&label).label_for(), None);
    assert_eq!(accessibility(&label).labelled_by(), None);
    assert_eq!(label.accessibility_delegate(), Some(path(".text")));
}

#[test]
fn slot_label_carries_text_and_slot() {
    let slot = LabelSlot::new("Name");
    assert_eq!(slot.text(), "Name");
    assert_ne!(slot.id(), LabelSlot::new("Name").id());
    assert_eq!(slot.clone(), slot);

    let label = slot.label();
    assert_eq!(label.text(), "Name");
    assert_eq!(accessibility(&label).label_for(), Some(slot.id()));
    assert_eq!(accessibility(&label).labelled_by(), None);

    let by_reference = TextInput::new().with_label(&slot);
    assert_eq!(accessibility(&by_reference).labelled_by(), Some(slot.id()));
    assert_eq!(accessibility(&by_reference).label_for(), None);
    let id = slot.id();
    let by_value = TextInput::new().with_label(slot);
    assert_eq!(accessibility(&by_value).labelled_by(), Some(id));
}

#[test]
fn slot_change_does_not_rebuild_label_or_input() {
    let mut label = LabelSlot::new("Name").label();
    let new = LabelSlot::new("Name");
    assert_eq!(
        label.update_for_tests(&new.label()),
        Ok(UpdateFlags::accessibility_modified)
    );
    assert_eq!(accessibility(&label).label_for(), Some(new.id()));

    let mut input = TextInput::new().with_label(LabelSlot::new("Name"));
    assert_eq!(
        input.update_for_tests(&TextInput::new().with_label(&new)),
        Ok(UpdateFlags::accessibility_modified)
    );
    assert_eq!(accessibility(&input).labelled_by(), Some(new.id()));
}

// Accessibility.

/// Creates an application without a theme whose root widget is a window
/// with a `TextInput` at `.input` and its label with a padding at `.label`.
fn labelled_input_app() -> App {
    let slot = LabelSlot::new("Name");
    let window = Window::new("window")
        .with_child("input", TextInput::new().with_label(&slot).arc())
        .unwrap()
        .with_child("label", slot.label().arc())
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
         root: Window label=\"window\" bounds=0,0 100x40 children=[.input.text, .label.text]\n\
         .input.text: TextInput labelled_by=[.label.text] value=\"\" bounds=0,0 100x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=0,0 1x16\n\
         .label.text: Label value=\"Name\" bounds=0,16 45x24 children=[+2]\n\
         +2: TextRun value=\"Name\" bounds=4,20 37x16\n\
         focus=.input.text\n"
    );
}

#[test]
fn plain_label_is_not_reported_as_a_label_of_anything() {
    let window = Window::new("window")
        .with_child("input", TextInput::new().arc())
        .unwrap()
        .with_child("label", Label::new("Name").arc())
        .unwrap();
    let mut app = test_app_with_font(window);
    let tree = accessibility_tree(&mut app, &path("root"));
    assert!(tree.contains(".label.text: Label value=\"Name\""));
    assert!(!tree.contains("labelled_by"));
}

// Focus.

/// Builds a window with the text input `a`, a label and the text input `b`
/// inside the layout `form`. A new label slot is created each time it is built.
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
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let slot = LabelSlot::new("Name");
        let label = if self.is_unlinked {
            Label::new("Name")
        } else {
            slot.label()
        };
        let b = TextInput::new()
            .with_label(slot)
            .with_enabled(!self.is_target_disabled);
        let form = Block::vertical()
            .with_child("a", TextInput::new().arc())?
            .with_child("label", label.arc())?
            .with_child("b", b.arc())?;
        Ok(Window::new("window")
            .with_child("form", form.arc())?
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
        ".0.form.a",
        ".0.form.a.text",
        ".0.form.label",
        ".0.form.label.text",
        ".0.form.b",
        ".0.form.b.text",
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
    let window = id(&app, ".0");
    // Labels cannot receive the focus.
    assert_eq!(app.ui().focusable_widgets(window).count(), 2);
    assert_eq!(with_focus(&app), [".0.form.a", ".0.form.a.text"]);

    click_at(&mut app, &path(".0.form.label"));
    assert_eq!(with_focus(&app), [".0.form.b", ".0.form.b.text"]);
    let key = key_input(KeyCode::Char('x'), ElementState::Pressed);
    app.window_keyboard_input(window, key).unwrap();
    assert_eq!(input_value(&app, ".0.form.b"), "x");
    assert_eq!(input_value(&app, ".0.form.a"), "");
}

#[test]
fn click_on_plain_label_keeps_focus() {
    let mut app = test_app_with_font(Form::new());
    change_form(&mut app, |form| form.is_unlinked = true);
    click_at(&mut app, &path(".0.form.label"));
    assert_eq!(with_focus(&app), [".0.form.a", ".0.form.a.text"]);
}

#[test]
fn click_on_label_of_disabled_input_keeps_focus() {
    let mut app = test_app_with_font(Form::new());
    change_form(&mut app, |form| form.is_target_disabled = true);
    click_at(&mut app, &path(".0.form.label"));
    assert_eq!(with_focus(&app), [".0.form.a", ".0.form.a.text"]);

    // The link works again when the input is enabled.
    change_form(&mut app, |form| form.is_target_disabled = false);
    click_at(&mut app, &path(".0.form.label"));
    assert_eq!(with_focus(&app), [".0.form.b", ".0.form.b.text"]);
}

#[test]
fn rebuild_with_new_slot_ids_only_checks_the_slots() {
    let mut app = test_app_with_font(Form::new());
    let tree = accessibility_tree(&mut app, &path(".0"));
    assert!(tree.contains(" labelled_by=[.0.form.label.text] "));
    let slot = |app: &App| {
        let label = app.ui().widget_at::<Label>(&path(".0.form.label"));
        accessibility(label.unwrap()).label_for().unwrap()
    };
    let old_slot = slot(&app);

    let builds = log_builds(app.ui_mut());
    let events = log_events(app.ui_mut());
    let styles = log_styles(app.ui_mut());
    let layouts = log_layouts(app.ui_mut());
    let size_hints = log_size_hints(app.ui_mut());
    let lifecycle = log_lifecycle(app.ui_mut());
    change_form(&mut app, |_| {});
    app.update_styles();
    app.update_layout();

    // The label and the labelled input have the new slot.
    assert_ne!(slot(&app), old_slot);
    let input = app.ui().widget_at::<TextInput>(&path(".0.form.b"));
    assert_eq!(
        accessibility(input.unwrap()).labelled_by(),
        Some(slot(&app))
    );
    // Only the widgets whose built widgets are compared with the new ones are built
    // again: the label, the inputs and their texts are not.
    assert_eq!(
        builds.take(),
        [id(&app, "root"), id(&app, ".0"), id(&app, ".0.form")]
    );
    // Nothing else is done: no widget is added or removed, no handler is called,
    // no style or size is calculated, nothing is arranged again, and assistive
    // technologies are not told anything, as the link is between the same widgets.
    assert_eq!(lifecycle.take(), []);
    assert_eq!(events.take(), []);
    assert_eq!(styles.take(), []);
    assert_eq!(size_hints.take(), []);
    assert_eq!(layouts.take(), []);
    assert_eq!(accessibility_changes(&mut app, &path(".0")), "");

    click_at(&mut app, &path(".0.form.label"));
    assert_eq!(with_focus(&app), [".0.form.b", ".0.form.b.text"]);
}
