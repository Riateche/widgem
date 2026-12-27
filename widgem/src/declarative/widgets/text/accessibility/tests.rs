use {
    super::*,
    crate::{
        declarative::{
            app::App,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            input::WidgetWithKeyEvents,
            key::KeyPath,
            style::Theme,
            test_widgets::{
                KeyCode, accessibility_changes, accessibility_tree, key_input, shortcut_press,
                test_app_builder, test_font_path,
            },
            tree::WidgetId,
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon},
            widgets::{Text, TextInput, Window},
        },
        shortcut::standard_shortcuts,
    },
    accesskit::NodeId,
    derive_more::Debug,
    std::sync::{Arc, Mutex},
    tracing_test::traced_test,
    winit::event::ElementState,
};

// Positions in text runs.

/// A text run with characters of one byte.
fn run(line: usize, start: usize, end: usize, has_line_break: bool) -> TextRun {
    let mut character_lengths = vec![1; end - start];
    if has_line_break {
        character_lengths.push(1);
    }
    TextRun {
        line,
        start,
        end,
        character_lengths,
        node: Node::new(Role::TextRun),
    }
}

/// The runs of `Hello big world\nab` that is wrapped after `big`.
fn wrapped_runs() -> Vec<TextRun> {
    vec![
        run(0, 0, 9, false),
        run(0, 10, 15, true),
        run(1, 0, 2, false),
    ]
}

fn position(run: u32, character_index: usize) -> TextPosition {
    TextPosition {
        node: NodeKey(run),
        character_index,
    }
}

fn cursor(line: usize, index: usize) -> (usize, usize) {
    (line, index)
}

fn cursor_of(runs: &[TextRun], position: TextPosition) -> Option<(usize, usize)> {
    cursor_at(runs, position).map(|cursor| (cursor.line, cursor.index))
}

#[test]
fn position_of_cursor() {
    let runs = wrapped_runs();
    let position_of = |line, index| position_of(&runs, Cursor::new(line, index));
    assert_eq!(position_of(0, 0), Some(position(0, 0)));
    assert_eq!(position_of(0, 4), Some(position(0, 4)));
    // The end of a row that is not followed by the next one.
    assert_eq!(position_of(0, 9), Some(position(0, 9)));
    assert_eq!(position_of(0, 10), Some(position(1, 0)));
    assert_eq!(position_of(0, 15), Some(position(1, 5)));
    assert_eq!(position_of(1, 0), Some(position(2, 0)));
    assert_eq!(position_of(1, 2), Some(position(2, 2)));
    // The line is not shown.
    assert_eq!(position_of(2, 0), None);
    assert_eq!(position_of(1, 3), None);
}

#[test]
fn end_of_row_is_start_of_next_row() {
    // A long word that is split into two rows.
    let runs = vec![run(0, 0, 4, false), run(0, 4, 8, false)];
    assert_eq!(position_of(&runs, Cursor::new(0, 4)), Some(position(1, 0)));
    assert_eq!(position_of(&runs, Cursor::new(0, 8)), Some(position(1, 4)));
}

#[test]
fn position_counts_characters() {
    // `aé😀b`: the characters take 1, 2, 4 and 1 bytes.
    let mut run = run(0, 0, 8, false);
    run.character_lengths = vec![1, 2, 4, 1];
    let runs = vec![run];
    assert_eq!(position_of(&runs, Cursor::new(0, 3)), Some(position(0, 2)));
    assert_eq!(position_of(&runs, Cursor::new(0, 7)), Some(position(0, 3)));
    assert_eq!(cursor_of(&runs, position(0, 2)), Some(cursor(0, 3)));
    assert_eq!(cursor_of(&runs, position(0, 4)), Some(cursor(0, 8)));
}

#[test]
fn cursor_at_position() {
    let runs = wrapped_runs();
    assert_eq!(cursor_of(&runs, position(0, 0)), Some(cursor(0, 0)));
    assert_eq!(cursor_of(&runs, position(1, 2)), Some(cursor(0, 12)));
    assert_eq!(cursor_of(&runs, position(2, 1)), Some(cursor(1, 1)));
    // After the line break and after all characters: the end of the row.
    assert_eq!(cursor_of(&runs, position(1, 6)), Some(cursor(0, 15)));
    assert_eq!(cursor_of(&runs, position(2, 100)), Some(cursor(1, 2)));
    assert_eq!(cursor_of(&runs, position(3, 0)), None);
}

// Nodes of `Text`.

const TEXT: &str = ".0.text";

const WINDOW: &str = ".0";

/// Builds a window with a focusable `Text` at `.0.text` that is 60px wide.
/// Stores the texts reported by `text_change_requested` in `edits` and in `value`.
#[derive(Debug, Clone)]
struct Host {
    value: String,
    is_editable: bool,
    is_multiline: bool,
    edits: Arc<Mutex<Vec<String>>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn new(value: &str) -> Self {
        Self {
            value: value.into(),
            is_editable: true,
            is_multiline: true,
            edits: Arc::default(),
            common: WidgetCommon::default(),
        }
    }

    fn label(mut self) -> Self {
        self.is_editable = false;
        self
    }

    fn single_line(mut self) -> Self {
        self.is_multiline = false;
        self
    }

    fn text_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.edits.lock().unwrap().push(event.data().clone());
        self.value = event.into_data();
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_text(&self.value)
            .with_editable(self.is_editable)
            .with_multiline(self.is_multiline)
            .with_focusable(true)
            .on_text_change_requested(ctx, Self::text_change_requested);
        Ok(Window::new("window")
            .with_child("text", text.arc())?
            .arc()
            .into())
    }
}

impl Widget for Host {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let new = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        *self = new.clone();
        Ok(UpdateFlags::data_modified)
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
    app.ui().find(&path(at)).unwrap()
}

fn app(root: impl Widget) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .with_theme(Theme::empty())
        .with_css("Text { width: 60px }")
        .unwrap()
        .build()
        .unwrap()
}

fn edits(app: &App) -> Vec<String> {
    let host = app.ui().widget_at::<Host>(&path("root")).unwrap();
    host.edits.lock().unwrap().clone()
}

fn text(app: &App) -> &Text {
    app.ui().widget_at::<Text>(&path(TEXT)).unwrap()
}

/// The nodes of the text runs of the `Text`, from the whole tree of the window.
fn run_nodes(app: &mut App) -> Vec<(NodeId, Node)> {
    let window = id(app, WINDOW);
    app.set_accessibility_active(window, true).unwrap();
    let update = app.accessibility_update(window).unwrap();
    let nodes = update.nodes.into_iter();
    nodes
        .filter(|(_, node)| node.role() == Role::TextRun)
        .collect()
}

/// Requests an action for the node of the `Text`.
fn request(app: &mut App, action: accesskit::Action, data: accesskit::ActionData) {
    let request = accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: NodeId(id(app, TEXT).as_u64()),
        data: Some(data),
    };
    app.accessibility_action(id(app, WINDOW), request).unwrap();
}

fn press(app: &mut App, key: KeyCode) {
    let input = key_input(key, ElementState::Pressed);
    app.window_keyboard_input(id(app, WINDOW), input).unwrap();
}

#[test]
fn text_is_a_label_with_a_run_for_each_row() {
    let mut app = app(Host::new("Hello big world\nab").label());
    assert_eq!(
        accessibility_tree(&mut app, &path(WINDOW)),
        "tree root=.0\n\
         .0: Window label=\"window\" children=[.0.text]\n\
         .0.text: Label value=\"Hello big world\\nab\" bounds=0,0 60x48 actions=[Focus] \
         children=[+1, +2, +3]\n\
         +1: TextRun value=\"Hello big\" bounds=0,0 60x16\n\
         +2: TextRun value=\"world\\n\" bounds=0,16 60x16\n\
         +3: TextRun value=\"ab\" bounds=0,32 60x16\n\
         focus=.0.text\n"
    );
}

#[test]
fn runs_describe_characters_and_words() {
    let mut app = app(Host::new("Hello big world\nab").label());
    let runs = run_nodes(&mut app);
    let [(_, first), (_, second), (_, third)] = runs.as_slice() else {
        panic!("{runs:?}");
    };
    assert_eq!(first.character_lengths(), [1; 9]);
    assert_eq!(first.word_starts(), [0, 6]);
    assert_eq!(first.text_direction(), Some(TextDirection::LeftToRight));
    let positions = first.character_positions().unwrap();
    let widths = first.character_widths().unwrap();
    assert_eq!(positions.len(), 9);
    assert_eq!(widths.len(), 9);
    assert_eq!(positions[0], 0.0);
    // Each character is right after the previous one.
    for index in 1..positions.len() {
        let end_of_previous = positions[index - 1] + widths[index - 1];
        assert!((positions[index] - end_of_previous).abs() < 0.01, "{index}");
    }
    assert!(positions[8] + widths[8] <= 60.0);

    // The line break is one more character. It has no width.
    assert_eq!(second.character_lengths(), [1; 6]);
    assert_eq!(second.word_starts(), [0]);
    assert_eq!(second.character_widths().unwrap()[5], 0.0);
    let positions = second.character_positions().unwrap();
    assert!(positions[5] > positions[4]);

    assert_eq!(third.character_lengths(), [1, 1]);
    assert_eq!(third.word_starts(), [0]);
}

#[test]
fn row_in_the_middle_of_a_word_does_not_start_a_word() {
    let mut app = app(Host::new("abcdefghijklmnopqrstuvwxyz ab").label());
    let runs = run_nodes(&mut app);
    assert!(runs.len() >= 3, "{runs:?}");
    let (_, first) = &runs[0];
    let (_, second) = &runs[1];
    assert_eq!(first.word_starts(), [0]);
    assert!(second.word_starts().is_empty());
    let value: String = runs.iter().map(|(_, node)| node.value().unwrap()).collect();
    assert_eq!(value, "abcdefghijklmnopqrstuvwxyz ab");
    // The last row ends the word and has the next one.
    let (_, last) = runs.last().unwrap();
    assert_eq!(last.value(), Some("yz ab"));
    assert_eq!(last.word_starts(), [3]);
}

#[test]
fn characters_of_many_bytes() {
    let mut app = app(Host::new("é ж").label());
    let runs = run_nodes(&mut app);
    let [(_, run)] = runs.as_slice() else {
        panic!("{runs:?}");
    };
    assert_eq!(run.value(), Some("é ж"));
    assert_eq!(run.character_lengths(), [2, 1, 2]);
    assert_eq!(run.word_starts(), [0, 2]);
}

#[test]
fn empty_text_has_an_empty_run() {
    let mut app = app(Host::new(""));
    assert_eq!(
        accessibility_tree(&mut app, &path(WINDOW)),
        "tree root=.0\n\
         .0: Window label=\"window\" children=[.0.text]\n\
         .0.text: MultilineTextInput value=\"\" bounds=0,0 60x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"\" bounds=0,0 60x16\n\
         focus=.0.text\n"
    );
}

#[test]
fn runs_follow_the_width() {
    let mut app = app(Host::new("Hello big world").label());
    assert_eq!(run_nodes(&mut app).len(), 2);
    app.system_mut().add_css("Text { width: 300px }").unwrap();
    app.process_events().unwrap();
    assert_eq!(
        accessibility_changes(&mut app, &path(WINDOW)),
        ".0.text: Label value=\"Hello big world\" bounds=0,0 300x16 actions=[Focus] \
         children=[+1]\n\
         +1: TextRun value=\"Hello big world\" bounds=0,0 300x16\n\
         focus=.0.text\n"
    );
}

#[test]
fn text_without_fonts_has_no_runs() {
    let mut app = test_app_builder(Host::new("Hello"))
        .with_theme(Theme::empty())
        .with_css("Text { width: 60px; height: 20px }")
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(
        accessibility_tree(&mut app, &path(WINDOW)),
        "tree root=.0\n\
         .0: Window label=\"window\" children=[.0.text]\n\
         .0.text: MultilineTextInput value=\"Hello\" bounds=0,0 60x20 \
         actions=[Focus, SetValue, SetTextSelection]\n\
         focus=.0.text\n"
    );
}

// Editable text.

#[test]
fn single_line_text_is_a_text_input() {
    let mut app = app(Host::new("one").single_line());
    assert_eq!(
        accessibility_tree(&mut app, &path(WINDOW)),
        "tree root=.0\n\
         .0: Window label=\"window\" children=[.0.text]\n\
         .0.text: TextInput value=\"one\" bounds=0,0 60x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         +1: TextRun value=\"one\" bounds=0,0 60x16\n\
         focus=.0.text\n"
    );
}

#[test]
fn selection_follows_the_cursor_and_the_text() {
    let mut app = app(Host::new("one").single_line());
    accessibility_tree(&mut app, &path(WINDOW));
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        accessibility_changes(&mut app, &path(WINDOW)),
        ".0.text: TextInput value=\"xone\" bounds=0,0 60x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:1..+1:1 children=[+1]\n\
         +1: TextRun value=\"xone\" bounds=0,0 60x16\n\
         focus=.0.text\n"
    );
    let to_start = shortcut_press(&standard_shortcuts().move_to_start_of_line);
    app.window_keyboard_input(id(&app, WINDOW), to_start)
        .unwrap();
    assert_eq!(
        accessibility_changes(&mut app, &path(WINDOW)),
        ".0.text: TextInput value=\"xone\" bounds=0,0 60x16 \
         actions=[Focus, SetValue, SetTextSelection] selection=+1:0..+1:0 children=[+1]\n\
         focus=.0.text\n"
    );
}

#[test]
fn set_value_edits_the_text() {
    let mut app = app(Host::new("one"));
    accessibility_tree(&mut app, &path(WINDOW));
    let value = accesskit::ActionData::Value("two\nthree".into());
    request(&mut app, accesskit::Action::SetValue, value.clone());
    assert_eq!(edits(&app), ["two\nthree"]);
    assert_eq!(text(&app).text(), "two\nthree");
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(
        changes.contains(".0.text: MultilineTextInput value=\"two\\nthree\""),
        "{changes}"
    );
    assert!(changes.contains("TextRun value=\"three\""), "{changes}");

    // The same value is not an edit.
    request(&mut app, accesskit::Action::SetValue, value);
    assert_eq!(edits(&app).len(), 1);
}

#[test]
fn set_value_keeps_the_cursor_where_the_new_text_has_its_place() {
    let mut app = app(Host::new("one").single_line());
    accessibility_tree(&mut app, &path(WINDOW));
    let value = accesskit::ActionData::Value("Hello".into());
    request(&mut app, accesskit::Action::SetValue, value);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains("selection=+1:0..+1:0"), "{changes}");

    let to_end = shortcut_press(&standard_shortcuts().move_to_end_of_line);
    app.window_keyboard_input(id(&app, WINDOW), to_end).unwrap();
    let value = accesskit::ActionData::Value("Hello world".into());
    request(&mut app, accesskit::Action::SetValue, value);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains("selection=+1:5..+1:5"), "{changes}");

    // The text is shorter than the position of the cursor.
    let value = accesskit::ActionData::Value("Hi".into());
    request(&mut app, accesskit::Action::SetValue, value);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains("selection=+1:0..+1:0"), "{changes}");
}

#[test]
fn set_value_of_single_line_text_has_no_line_breaks() {
    let mut app = app(Host::new("one").single_line());
    accessibility_tree(&mut app, &path(WINDOW));
    let value = accesskit::ActionData::Value("a\nb".into());
    request(&mut app, accesskit::Action::SetValue, value);
    assert_eq!(edits(&app), ["a b"]);
}

#[test]
fn set_text_selection_selects_between_runs() {
    let mut app = app(Host::new("Hello big world\nab"));
    let runs = run_nodes(&mut app);
    let position = |run: usize, character_index| accesskit::TextPosition {
        node: runs[run].0,
        character_index,
    };
    let selection = accesskit::ActionData::SetTextSelection(accesskit::TextSelection {
        anchor: position(1, 1),
        focus: position(2, 1),
    });
    request(&mut app, accesskit::Action::SetTextSelection, selection);
    assert_eq!(text(&app).selected_text().as_deref(), Some("orld\na"));
    assert_eq!(edits(&app), [] as [&str; 0]);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains("selection=+2:1..+3:1"), "{changes}");

    // The same position twice is a cursor without a selection.
    let selection = accesskit::ActionData::SetTextSelection(accesskit::TextSelection {
        anchor: position(0, 2),
        focus: position(0, 2),
    });
    request(&mut app, accesskit::Action::SetTextSelection, selection);
    assert_eq!(text(&app).selected_text(), None);
    let changes = accessibility_changes(&mut app, &path(WINDOW));
    assert!(changes.contains("selection=+1:2..+1:2"), "{changes}");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(edits(&app), ["Hexllo big world\nab"]);
}

#[traced_test]
#[test]
fn text_that_is_not_editable_rejects_actions() {
    let mut app = app(Host::new("one").label());
    accessibility_tree(&mut app, &path(WINDOW));
    let value = accesskit::ActionData::Value("two".into());
    request(&mut app, accesskit::Action::SetValue, value);
    assert!(logs_contain(
        "unsupported action of a text that is not editable: SetValue"
    ));
    assert_eq!(edits(&app), [] as [&str; 0]);
    assert_eq!(text(&app).text(), "one");
}

#[traced_test]
#[test]
fn unsupported_action_is_logged() {
    let mut app = app(Host::new("one"));
    accessibility_tree(&mut app, &path(WINDOW));
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: NodeId(id(&app, TEXT).as_u64()),
        data: None,
    };
    app.accessibility_action(id(&app, WINDOW), request).unwrap();
    assert!(logs_contain(
        "unsupported action of an editable text: Click"
    ));

    // The action is supported, but it has no data.
    let request = accesskit::ActionRequest {
        action: accesskit::Action::SetTextSelection,
        target_tree: accesskit::TreeId::ROOT,
        target_node: NodeId(id(&app, TEXT).as_u64()),
        data: None,
    };
    app.accessibility_action(id(&app, WINDOW), request).unwrap();
    assert!(logs_contain("unexpected data of SetTextSelection: None"));
    assert_eq!(edits(&app), [] as [&str; 0]);
}

#[traced_test]
#[test]
fn action_with_unexpected_data_is_logged() {
    let mut app = app(Host::new("one"));
    accessibility_tree(&mut app, &path(WINDOW));
    let data = accesskit::ActionData::ScrollUnit(accesskit::ScrollUnit::Item);
    request(&mut app, accesskit::Action::SetValue, data);
    assert!(logs_contain("unexpected data of SetValue"));
    assert_eq!(edits(&app), [] as [&str; 0]);
}

// Text inputs.

#[test]
fn text_input_is_the_node_of_its_text() {
    let window = Window::new("window")
        .with_child("a", TextInput::new().with_value("one").arc())
        .unwrap()
        .with_child("b", TextInput::new().arc())
        .unwrap();
    let mut app = app(window);
    let root = path("root");
    let tree = accessibility_tree(&mut app, &root);
    assert!(
        tree.contains("root: Window label=\"window\" children=[.a.0, .b.0]"),
        "{tree}"
    );
    assert!(
        tree.contains(".a.0: TextInput value=\"one\" bounds=0,0 60x16 actions=[Focus, SetValue, SetTextSelection]"),
        "{tree}"
    );
    assert!(tree.ends_with("focus=.a.0\n"), "{tree}");

    // Focusing the node of the text focuses the input.
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Focus,
        target_tree: accesskit::TreeId::ROOT,
        target_node: NodeId(id(&app, ".b.0").as_u64()),
        data: None,
    };
    let window = app.ui().root();
    app.accessibility_action(window, request).unwrap();
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ".b")));
    assert_eq!(accessibility_changes(&mut app, &root), "focus=.b.0\n");
}
