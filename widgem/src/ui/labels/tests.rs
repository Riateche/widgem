use {
    super::*,
    crate::{
        accessibility::WidgetWithAccessibility,
        app::App,
        input::FocusReason,
        key::KeyPath,
        test_widgets::{Proxy, accessibility_tree, click_at, keyed, test_app_with_font},
        widget::{Widget, WidgetArc},
        widget_ref::DynWidgetRef,
        widgets::{Block, Label, TextInput, Window},
    },
    std::cell::Cell,
    tracing_test::traced_test,
};

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

fn id(app: &App, at: &str) -> WidgetId {
    app.ui().find(&path(at)).unwrap()
}

fn window(children: Vec<(&'static str, WidgetArc)>) -> Window {
    let mut window = Window::new("window");
    for (key, child) in children {
        window = window.with_child(keyed(key, child)).unwrap();
    }
    window
}

fn layout(children: Vec<(&'static str, WidgetArc)>) -> Block {
    let mut layout = Block::new();
    for (key, child) in children {
        layout = layout.with_child(keyed(key, child)).unwrap();
    }
    layout
}

/// Creates an application whose root widget is a `Proxy` that builds `content` at `.0`.
fn app(content: impl Widget) -> App {
    test_app_with_font(Proxy::new(content.arc()))
}

/// Replaces the widget built by the root `Proxy`.
fn set_content(app: &mut App, content: impl Widget) {
    let root = app.ui().root();
    let widget = app.ui_mut().widget_mut(root).unwrap();
    widget.downcast_mut::<Proxy>().unwrap().content = content.arc();
    let (ui, system) = app.ui_and_system_mut();
    ui.expand(system, root).unwrap();
    app.process_events().unwrap();
}

/// Paths of the labels that describe the widget at `at`.
fn labels_of(app: &App, at: &str) -> Vec<String> {
    let links = app.ui().labels.links(&app.ui().refs);
    links
        .labels_of(id(app, at))
        .map(|label| app.ui().path_of(label).unwrap().to_string())
        .collect()
}

/// Paths of the widgets that the widget at `at` describes.
fn targets_of(app: &App, at: &str) -> Vec<String> {
    let links = app.ui().labels.links(&app.ui().refs);
    links
        .targets_of(id(app, at))
        .map(|target| app.ui().path_of(target).unwrap().to_string())
        .collect()
}

/// Numbers of the widgets with references (attached to them or to their labels),
/// of the references attached to widgets and of the references with labelled widgets
/// that are remembered.
fn sizes(app: &App) -> (usize, usize, usize) {
    let (labels, refs) = (&app.ui().labels, &app.ui().refs);
    let (widgets_with_refs, attached_refs) = refs.sizes();
    (
        widgets_with_refs + labels.labelled_by.len(),
        attached_refs,
        labels.targets.len(),
    )
}

/// A label that the reference is attached to.
fn name_label(label: DynWidgetRef) -> WidgetArc {
    Label::new("Name").with_dyn_ref(label).arc()
}

/// A window with a label at `.label` and the input that it describes at `.g.h.input`.
fn nested_form() -> Window {
    let label_ref = DynWidgetRef::new();
    let input = TextInput::new().with_labelled_by(label_ref).arc();
    let group = layout(vec![("h", layout(vec![("input", input)]).arc())]);
    window(vec![("label", name_label(label_ref)), ("g", group.arc())])
}

#[test]
fn link_is_found_at_different_depths() {
    let app = app(nested_form());
    assert_eq!(labels_of(&app, ".#0.g.h.input"), [".#0.label"]);
    assert_eq!(targets_of(&app, ".#0.label"), [".#0.g.h.input"]);
    // The link has a direction, and the other widgets are not part of it.
    assert_eq!(labels_of(&app, ".#0.label"), [""; 0]);
    assert_eq!(targets_of(&app, ".#0.g.h.input"), [""; 0]);
    assert_eq!(targets_of(&app, ".#0.label.text"), [""; 0]);
    assert_eq!(labels_of(&app, ".#0.g.h.input.#0"), [""; 0]);
    assert_eq!(sizes(&app), (2, 1, 1));
}

#[test]
fn unmatched_label_and_input_are_not_linked() {
    let (a, b) = (DynWidgetRef::new(), DynWidgetRef::new());
    let app = app(window(vec![
        ("label", name_label(a)),
        ("input", TextInput::new().with_labelled_by(b).arc()),
        ("plain_label", Label::new("C").arc()),
        ("plain_input", TextInput::new().arc()),
    ]));
    for at in [
        ".#0.label",
        ".#0.input",
        ".#0.plain_label",
        ".#0.plain_input",
    ] {
        assert_eq!(labels_of(&app, at), [""; 0], "{at}");
        assert_eq!(targets_of(&app, at), [""; 0], "{at}");
    }
    // Only the widgets with references are remembered.
    assert_eq!(sizes(&app), (2, 1, 1));
}

#[test]
fn removing_either_side_removes_link() {
    let label_ref = DynWidgetRef::new();
    let label = || ("label", name_label(label_ref));
    let input = || ("input", TextInput::new().with_labelled_by(label_ref).arc());
    let mut app = app(window(vec![label(), input()]));
    assert_eq!(targets_of(&app, ".#0.label"), [".#0.input"]);

    set_content(&mut app, window(vec![label()]));
    assert_eq!(targets_of(&app, ".#0.label"), [""; 0]);
    assert_eq!(sizes(&app), (1, 1, 0));

    set_content(&mut app, window(vec![label(), input()]));
    assert_eq!(targets_of(&app, ".#0.label"), [".#0.input"]);
    assert_eq!(labels_of(&app, ".#0.input"), [".#0.label"]);

    set_content(&mut app, window(vec![input()]));
    assert_eq!(labels_of(&app, ".#0.input"), [""; 0]);
    assert_eq!(sizes(&app), (1, 0, 1));
}

#[test]
fn refs_of_removed_and_updated_widgets_are_forgotten() {
    let mut app = app(nested_form());
    let (label, input) = (id(&app, ".#0.label"), id(&app, ".#0.g.h.input"));
    for _ in 0..3 {
        // The reference has a new id each time, and the widgets stay the same.
        set_content(&mut app, nested_form());
        assert_eq!(sizes(&app), (2, 1, 1));
        assert_eq!(
            (id(&app, ".#0.label"), id(&app, ".#0.g.h.input")),
            (label, input)
        );
        assert_eq!(targets_of(&app, ".#0.label"), [".#0.g.h.input"]);
    }

    // A widget that no longer has a reference is forgotten.
    let unlinked = window(vec![
        ("label", Label::new("Name").arc()),
        ("g", layout(vec![]).arc()),
    ]);
    set_content(&mut app, unlinked);
    assert_eq!(id(&app, ".#0.label"), label);
    assert_eq!(sizes(&app), (0, 0, 0));

    set_content(&mut app, nested_form());
    assert_eq!(sizes(&app), (2, 1, 1));
    set_content(&mut app, layout(vec![]));
    assert_eq!(sizes(&app), (0, 0, 0));
}

#[test]
fn two_labels_label_one_input() {
    let label_ref = DynWidgetRef::new();
    let mut app = app(window(vec![
        ("first", name_label(label_ref)),
        ("input", TextInput::new().with_labelled_by(label_ref).arc()),
        ("second", name_label(label_ref)),
    ]));
    assert_eq!(labels_of(&app, ".#0.input"), [".#0.first", ".#0.second"]);
    assert_eq!(sizes(&app), (3, 1, 1));
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(tree.contains(" labelled_by=[.#0.first.text, .#0.second.text] "));
}

#[test]
fn one_input_is_labelled_by_two_references() {
    let (a, b) = (DynWidgetRef::new(), DynWidgetRef::new());
    let input = TextInput::new().with_labelled_by(b).with_labelled_by(a);
    let mut app = app(window(vec![
        ("first", name_label(a)),
        ("input", input.arc()),
        ("second", name_label(b)),
        // Both references are attached to it.
        (
            "third",
            Label::new("Name").with_dyn_ref(a).with_dyn_ref(b).arc(),
        ),
    ]));
    // The labels go in the order of the references, without duplicates.
    assert_eq!(
        labels_of(&app, ".#0.input"),
        [".#0.second", ".#0.third", ".#0.first"]
    );
    for at in [".#0.first", ".#0.second", ".#0.third"] {
        assert_eq!(targets_of(&app, at), [".#0.input"], "{at}");
    }
    assert_eq!(sizes(&app), (4, 2, 2));
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(tree.contains(" labelled_by=[.#0.second.text, .#0.third.text, .#0.first.text] "));
}

#[test]
fn any_widget_can_be_a_label() {
    let label_ref = DynWidgetRef::new();
    let mut app = app(window(vec![
        ("a", TextInput::new().arc()),
        ("group", layout(vec![]).with_dyn_ref(label_ref).arc()),
        ("input", TextInput::new().with_labelled_by(label_ref).arc()),
    ]));
    assert_eq!(labels_of(&app, ".#0.input"), [".#0.group"]);
    assert_eq!(targets_of(&app, ".#0.group"), [".#0.input"]);
    // A widget that is not visible to assistive technologies is not reported.
    let tree = accessibility_tree(&mut app, &path(".#0"));
    assert!(!tree.contains("labelled_by"));
}

#[test]
fn label_of_two_inputs_focuses_first_focusable() {
    let form = |is_first_enabled: bool| {
        let label_ref = DynWidgetRef::new();
        let first = TextInput::new()
            .with_labelled_by(label_ref)
            .with_enabled(is_first_enabled);
        window(vec![
            ("a", TextInput::new().arc()),
            ("first", first.arc()),
            ("label", name_label(label_ref)),
            ("second", TextInput::new().with_labelled_by(label_ref).arc()),
        ])
    };
    let mut app = app(form(true));
    let window = id(&app, ".#0");
    assert_eq!(targets_of(&app, ".#0.label"), [".#0.first", ".#0.second"]);
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ".#0.a")));
    click_at(&mut app, &path(".#0.label"));
    assert_eq!(app.ui().focused_widget(window), Some(id(&app, ".#0.first")));

    // A widget that cannot receive the focus is skipped.
    set_content(&mut app, form(false));
    app.set_focus(id(&app, ".#0.a"), FocusReason::Keyboard)
        .unwrap();
    click_at(&mut app, &path(".#0.label"));
    assert_eq!(
        app.ui().focused_widget(window),
        Some(id(&app, ".#0.second"))
    );
}

/// Two windows inside a layout: `inputs` with the inputs `a` and `input`,
/// and `labels` with the input `b` and the label of `input`.
fn two_windows() -> Block {
    let label_ref = DynWidgetRef::new();
    let inputs = window(vec![
        ("a", TextInput::new().arc()),
        ("input", TextInput::new().with_labelled_by(label_ref).arc()),
    ]);
    let labels = window(vec![
        ("b", TextInput::new().arc()),
        ("label", name_label(label_ref)),
    ]);
    layout(vec![("inputs", inputs.arc()), ("labels", labels.arc())])
}

const OTHER_WINDOW_WARNING: &str =
    "label and the widget that it describes are in different windows";

#[traced_test]
#[test]
fn link_in_one_window_is_not_warned_about() {
    let mut app = app(nested_form());
    set_content(&mut app, nested_form());
    assert!(!logs_contain(OTHER_WINDOW_WARNING));
}

#[traced_test]
#[test]
fn link_across_windows_is_warned_about_once() {
    let warnings = || {
        let count = Cell::new(0);
        logs_assert(|lines: &[&str]| {
            let warnings = lines
                .iter()
                .filter(|line| line.contains(OTHER_WINDOW_WARNING));
            count.set(warnings.count());
            Ok(())
        });
        count.get()
    };
    let mut app = app(two_windows());
    assert_eq!(warnings(), 1);
    assert!(logs_contain("WARN"));
    // The same widgets with a new reference are not reported again.
    set_content(&mut app, two_windows());
    assert_eq!(warnings(), 1);
    assert_eq!(app.ui().labels.warned.len(), 1);

    // The link is forgotten with its widgets, and new widgets are reported.
    set_content(&mut app, layout(vec![]));
    assert!(app.ui().labels.warned.is_empty());
    set_content(&mut app, two_windows());
    assert_eq!(warnings(), 2);
}

#[test]
fn link_across_windows_is_ignored() {
    let mut app = app(two_windows());
    let (inputs, labels) = (id(&app, ".#0.inputs"), id(&app, ".#0.labels"));
    // The link is known, but nothing uses it.
    assert_eq!(targets_of(&app, ".#0.labels.label"), [".#0.inputs.input"]);

    click_at(&mut app, &path(".#0.labels.label"));
    let focused = |app: &App, window| app.ui().focused_widget(window);
    assert_eq!(focused(&app, inputs), Some(id(&app, ".#0.inputs.a")));
    assert_eq!(focused(&app, labels), Some(id(&app, ".#0.labels.b")));

    let tree = accessibility_tree(&mut app, &path(".#0.inputs"));
    assert!(tree.contains(".#0.inputs.input.#0: TextInput value="));
    assert!(!tree.contains("labelled_by"));
}
