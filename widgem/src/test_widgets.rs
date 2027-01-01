//! Widgets used in tests.

use {
    crate::{
        app::{App, AppBuilder},
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::{Event, EventEmitter, EventQueueSender, QueuedCall, event_queue},
        input::{
            KeyEvents, KeyboardInput, MouseInputEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
        },
        key::{Key, KeyPath},
        pixmap::Pixmap,
        property::{ObservableProperty, Property},
        shortcut::{KeyCombinations, Modifiers, ShortcutKey},
        system::System,
        tree::{LifecycleAction, NodeChildren, WidgetId},
        types::{PhysicalPixels, Point, Size},
        ui::{SizeHintKind, SizeHints, Ui},
        widget::{
            Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon,
            update_field,
        },
        widgets::{Block, Text},
    },
    anyhow::{Context, bail},
    derive_more::Debug,
    std::{
        mem,
        ops::{Deref, DerefMut},
        path::PathBuf,
        sync::{Arc, Mutex},
        time::Duration,
    },
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::{self, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey, SmolStr},
    },
};

/// Returns a `mouse_input` event of the left mouse button at zero position.
pub(crate) fn mouse_input_event(state: ElementState) -> MouseInputEvent {
    let pos = Point::default();
    MouseInputEvent::new(
        DeviceId::dummy(),
        state,
        MouseButton::Left,
        1,
        pos,
        pos,
        true,
    )
}

/// Delivers a `mouse_input` event to the widget at `path` and processes all events.
///
/// The event is only delivered to this widget and to the handlers registered
/// by its parent (`before_mouse_input`, `after_mouse_input`): it's not dispatched
/// (see `move_mouse_to` and `mouse_button` for that), so the widget doesn't have
/// to be in a `Window`.
pub(crate) fn deliver_mouse_input(
    app: &mut App,
    path: &KeyPath,
    event: MouseInputEvent,
) -> anyhow::Result<()> {
    app.deliver_mouse_input(path, event)
}

/// Returns the window that contains the widget at `path`.
pub(crate) fn window_of(app: &App, path: &KeyPath) -> WidgetId {
    let id = app.ui().find(path).unwrap();
    app.ui().window_of(id).unwrap().unwrap()
}

/// Returns the position of the centre of the widget at `path` in its window.
fn center_of(app: &App, path: &KeyPath) -> Point {
    let id = app.ui().find(path).unwrap();
    let rect = app.ui().rect_in_window(id).unwrap().unwrap();
    Point::new(
        rect.left() + rect.size_x() / 2,
        rect.top() + rect.size_y() / 2,
    )
}

/// Moves the mouse pointer to the centre of the widget at `path`.
pub(crate) fn move_mouse_to(app: &mut App, path: &KeyPath) {
    let (window, pos) = (window_of(app, path), center_of(app, path));
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

/// Presses or releases a mouse button in the window that contains the widget at `path`,
/// at the current position of the mouse pointer.
pub(crate) fn mouse_button(
    app: &mut App,
    path: &KeyPath,
    state: ElementState,
    button: MouseButton,
) {
    let window = window_of(app, path);
    app.mouse_input(window, DeviceId::dummy(), state, button)
        .unwrap();
}

/// A simple description of a key, sufficient for the keys that type text.
///
/// `key_input` creates a key event from it, and `key_code` returns it
/// for the events that can be described this way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyCode {
    /// A key that produces a character.
    Char(char),
    Space,
    Backspace,
    Enter,
}

/// Creates an event of a key that types text, without modifiers.
///
/// The key of `KeyCode::Char` is the key that produces this character. If it's an ASCII
/// letter or digit, the physical key is the key of the US layout with that character,
/// otherwise the physical key is unknown.
pub(crate) fn key_input(key: KeyCode, state: ElementState) -> KeyboardInput {
    match key {
        KeyCode::Char(char) => {
            let text = SmolStr::new(char.encode_utf8(&mut [0; 4]));
            KeyboardInput {
                logical_key: keyboard::Key::Character(text.clone()),
                physical_key: physical_key_of_char(char),
                text: Some(text),
                state,
                is_repeat: false,
                modifiers: ModifiersState::empty(),
            }
        }
        KeyCode::Space => {
            KeyboardInput::named(NamedKey::Space, state).with_physical_key(keyboard::KeyCode::Space)
        }
        KeyCode::Backspace => KeyboardInput::named(NamedKey::Backspace, state)
            .with_physical_key(keyboard::KeyCode::Backspace),
        KeyCode::Enter => {
            KeyboardInput::named(NamedKey::Enter, state).with_physical_key(keyboard::KeyCode::Enter)
        }
    }
}

/// The key of the event as a `KeyCode`, or `None` if it's not one of the keys
/// that `KeyCode` describes. Modifiers are not taken into account.
pub(crate) fn key_code(input: &KeyboardInput) -> Option<KeyCode> {
    match &input.logical_key {
        keyboard::Key::Named(NamedKey::Space) => Some(KeyCode::Space),
        keyboard::Key::Named(NamedKey::Backspace) => Some(KeyCode::Backspace),
        keyboard::Key::Named(NamedKey::Enter) => Some(KeyCode::Enter),
        keyboard::Key::Character(text) => {
            let mut chars = text.chars();
            let char = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Some(KeyCode::Char(char))
        }
        _ => None,
    }
}

fn physical_key_of_char(char: char) -> PhysicalKey {
    use keyboard::KeyCode::*;

    const LETTERS: [keyboard::KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [keyboard::KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];

    if char.is_ascii_alphabetic() {
        let index = char.to_ascii_lowercase() as usize - 'a' as usize;
        PhysicalKey::Code(LETTERS[index])
    } else if char.is_ascii_digit() {
        PhysicalKey::Code(DIGITS[char as usize - '0' as usize])
    } else {
        PhysicalKey::Unidentified(NativeKeyCode::Unidentified)
    }
}

/// Returns a press of the first key combination of a shortcut on this platform.
pub(crate) fn shortcut_press(shortcut: &KeyCombinations) -> KeyboardInput {
    let combination = &shortcut.0[0];
    let input = match &combination.key {
        ShortcutKey::Logical(key) => KeyboardInput::named(*key, ElementState::Pressed),
        ShortcutKey::Physical(key) => {
            key_input(KeyCode::Char('?'), ElementState::Pressed).with_physical_key(*key)
        }
    };
    let (ctrl_or_mac_cmd, meta_or_mac_ctrl) = if cfg!(target_os = "macos") {
        (ModifiersState::SUPER, ModifiersState::CONTROL)
    } else {
        (ModifiersState::CONTROL, ModifiersState::SUPER)
    };
    let mut modifiers = ModifiersState::empty();
    for (modifier, state) in [
        (Modifiers::SHIFT, ModifiersState::SHIFT),
        (Modifiers::ALT, ModifiersState::ALT),
        (Modifiers::CTRL_OR_MAC_CMD, ctrl_or_mac_cmd),
        (Modifiers::META_OR_MAC_CTRL, meta_or_mac_ctrl),
    ] {
        if combination.modifiers.contains(modifier) {
            modifiers |= state;
        }
    }
    input.with_modifiers(modifiers)
}

/// Moves the mouse pointer to the centre of the widget at `path`,
/// then presses and releases the left mouse button.
pub(crate) fn click_at(app: &mut App, path: &KeyPath) {
    move_mouse_to(app, path);
    mouse_button(app, path, ElementState::Pressed, MouseButton::Left);
    mouse_button(app, path, ElementState::Released, MouseButton::Left);
}

/// Returns the size of the text of a `Text` widget when its height is not restricted.
///
/// If `width` is specified, the text is wrapped at that width. Otherwise, its width
/// is not restricted either. The size depends on the style of the widget:
/// the default style is used until it's calculated (see `Ui::update_styles`).
///
/// Returns an error if there is no such widget, if it's not a `Text`,
/// or if no fonts are loaded (see `AppBuilder`).
pub(crate) fn measure_text(
    ui: &Ui,
    system: &mut System,
    id: WidgetId,
    width: Option<PhysicalPixels>,
) -> anyhow::Result<Size> {
    let text = ui
        .widget(id)?
        .downcast_ref::<Text>()
        .with_context(|| format!("widget {id} is not a Text"))?;
    let style = match ui.inherited_style(id) {
        Ok(style) => Arc::clone(style),
        Err(_) => Arc::default(),
    };
    text.unrestricted_text_size(system.font_system_mut(), &style, width)
}

/// List of widgets reported by a hook of a `Tree`. Clones share the list.
#[derive(Debug, Clone, Default)]
pub(crate) struct IdLog(Arc<Mutex<Vec<WidgetId>>>);

impl IdLog {
    /// Returns the widgets reported since the previous call, in the order of the reports.
    pub(crate) fn take(&self) -> Vec<WidgetId> {
        mem::take(&mut *self.0.lock().unwrap())
    }

    fn push(&self, id: WidgetId) {
        self.0.lock().unwrap().push(id);
    }
}

/// List of calls reported by `Tracked` and `StyleTracked` widgets.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub(crate) struct LifecycleLog(Arc<Mutex<Vec<String>>>);

impl LifecycleLog {
    /// Returns the calls reported since the previous call, in the order of the reports:
    /// `added <name>` or `removed <name>` for each of them.
    pub(crate) fn take(&self) -> Vec<String> {
        mem::take(&mut *self.0.lock().unwrap())
    }

    fn push(&self, entry: String) {
        self.0.lock().unwrap().push(entry);
    }
}

/// Starts recording the widgets built by `tree`.
pub(crate) fn log_builds(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_build(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose event handlers are called by `tree`.
pub(crate) fn log_events(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_event(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose styles are calculated by `tree`.
pub(crate) fn log_styles(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_style(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose content is arranged in `tree`.
pub(crate) fn log_layouts(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_layout(move |id| hook_log.push(id));
    log
}

/// A size hint reported by the `on_size_hint` hook of a `Tree`: the widget
/// and the kind of the hint that is calculated.
type SizeHintReport = (WidgetId, SizeHintKind);

/// List of size hints reported by the `on_size_hint` hook of a `Tree`.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub(crate) struct SizeHintLog(Arc<Mutex<Vec<SizeHintReport>>>);

impl SizeHintLog {
    /// Returns the reports since the previous call, in the order they were made.
    pub(crate) fn take(&self) -> Vec<SizeHintReport> {
        mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Starts recording the size hints calculated by `tree`.
pub(crate) fn log_size_hints(ui: &mut Ui) -> SizeHintLog {
    let log = SizeHintLog::default();
    let hook_log = log.clone();
    ui.on_size_hint(move |id, kind| hook_log.0.lock().unwrap().push((id, kind)));
    log
}

/// List of widgets and actions reported by the `on_lifecycle` hook of a `Tree`.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActionLog(Arc<Mutex<Vec<(WidgetId, LifecycleAction)>>>);

impl ActionLog {
    /// Returns the reports since the previous call, in the order they were made.
    pub(crate) fn take(&self) -> Vec<(WidgetId, LifecycleAction)> {
        mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Starts recording the widgets added to `tree` and removed from it.
pub(crate) fn log_lifecycle(ui: &mut Ui) -> ActionLog {
    let log = ActionLog::default();
    let hook_log = log.clone();
    ui.on_lifecycle(move |id, action| hook_log.0.lock().unwrap().push((id, action)));
    log
}

/// Calls `build` of a widget that is not in a tree. Returns the widgets it builds.
pub(crate) fn built_children(widget: &dyn Widget) -> Children {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = BuildContext::new(WidgetId::for_tests(0), &sender);
    widget.build(&mut ctx).unwrap().children().clone()
}

/// Returns the widget of an output of `build` that was created from a single widget.
pub(crate) fn single_built(output: &BuildOutput) -> anyhow::Result<WidgetArc> {
    let children = output.children();
    let widget = children.iter().next();
    match widget {
        Some((_, widget)) if children.len() == 1 => Ok(widget.clone()),
        _ => bail!("expected a single built widget, got {output:?}"),
    }
}

/// Starts creating an application that doesn't load the fonts installed in the OS:
/// loading them is slow and makes the result depend on the environment.
pub(crate) fn test_app_builder(root: impl Widget) -> AppBuilder {
    App::builder(root).with_system_fonts(false)
}

/// Creates an application with the built-in theme that doesn't load
/// the fonts installed in the OS.
pub(crate) fn test_app(root: impl Widget) -> anyhow::Result<App> {
    test_app_builder(root).build()
}

/// Creates an application with the built-in theme and the test font:
/// a text cannot be measured, drawn or edited without fonts.
pub(crate) fn test_app_with_font(root: impl Widget) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .build()
        .unwrap()
}

/// Requests the accessibility tree of the `Window` at `path`
/// and returns it as a text (see `accessibility_dump`).
pub(crate) fn accessibility_tree(app: &mut App, path: &KeyPath) -> String {
    let window = app.ui().find(path).unwrap();
    app.set_accessibility_active(window, true).unwrap();
    accessibility_changes(app, path)
}

/// Returns what has changed in the accessibility tree of the `Window` at `path`
/// as a text (see `accessibility_dump`). Returns an empty text if nothing has changed.
pub(crate) fn accessibility_changes(app: &mut App, path: &KeyPath) -> String {
    let window = app.ui().find(path).unwrap();
    match app.accessibility_update(window) {
        Some(update) => accessibility_dump(app.ui(), &update),
        None => String::new(),
    }
}

/// Returns a text representation of an update of an accessibility tree
/// (see `Ui::accessibility_update`).
///
/// Contains one line for each node of the update: its name, its role,
/// and the properties it has, in this order: the label, the nodes that label it,
/// the value, the bounds
/// (the position and the size), whether it's hidden, whether it's disabled,
/// whether multiple nodes inside it can be selected (`multiselectable`), whether it's selected
/// (`selected`) or can be selected (`selectable`), whether it's toggled, whether it's expanded,
/// the radio buttons of its group and its position among them, the actions (only `Focus`,
/// `Click`, `SetValue`, `SetTextSelection`, `Select`, `AddToSelection`
/// and `RemoveFromSelection` are shown), the text selection
/// (the anchor and the focus) and the children. The name of the primary node
/// of a widget is the path of the widget. The name of an additional node
/// is `+` and its number. The name of the node of a radio group is `group+` and its number. The first line names the root if the update
/// is the whole tree, and the last line names the focused node.
fn accessibility_dump(ui: &Ui, update: &accesskit::TreeUpdate) -> String {
    use std::fmt::Write;

    const ADDITIONAL_NODE_BIT: u64 = 1 << 63;
    const GROUP_NODE_BIT: u64 = 1 << 62;
    let name = |id: accesskit::NodeId| {
        if id.0 & ADDITIONAL_NODE_BIT != 0 {
            return format!("+{}", id.0 & !ADDITIONAL_NODE_BIT);
        }
        if id.0 & GROUP_NODE_BIT != 0 {
            return format!("group+{}", id.0 & !GROUP_NODE_BIT);
        }
        match ui.path_of(WidgetId::from_u64(id.0)) {
            Ok(path) => path.to_string(),
            Err(_) => format!("#{}", id.0),
        }
    };
    let names = |ids: &[accesskit::NodeId]| {
        let names: Vec<String> = ids.iter().map(|id| name(*id)).collect();
        names.join(", ")
    };
    let mut output = String::new();
    // Writing to a `String` cannot fail.
    if let Some(tree) = &update.tree {
        let _ = writeln!(output, "tree root={}", name(tree.root));
    }
    for (id, node) in &update.nodes {
        let _ = write!(output, "{}: {:?}", name(*id), node.role());
        if let Some(label) = node.label() {
            let _ = write!(output, " label={label:?}");
        }
        if !node.labelled_by().is_empty() {
            let _ = write!(output, " labelled_by=[{}]", names(node.labelled_by()));
        }
        if let Some(value) = node.value() {
            let _ = write!(output, " value={value:?}");
        }
        if let Some(bounds) = node.bounds() {
            let _ = write!(
                output,
                " bounds={},{} {}x{}",
                bounds.x0,
                bounds.y0,
                bounds.x1 - bounds.x0,
                bounds.y1 - bounds.y0
            );
        }
        if node.is_hidden() {
            let _ = write!(output, " hidden");
        }
        if node.is_disabled() {
            let _ = write!(output, " disabled");
        }
        if node.is_multiselectable() {
            let _ = write!(output, " multiselectable");
        }
        match node.is_selected() {
            Some(true) => {
                let _ = write!(output, " selected");
            }
            Some(false) => {
                let _ = write!(output, " selectable");
            }
            None => {}
        }
        if let Some(toggled) = node.toggled() {
            let _ = write!(output, " toggled={toggled:?}");
        }
        if let Some(expanded) = node.is_expanded() {
            let _ = write!(output, " expanded={expanded}");
        }
        if !node.radio_group().is_empty() {
            let _ = write!(output, " radio_group=[{}]", names(node.radio_group()));
        }
        if let (Some(position), Some(size)) = (node.position_in_set(), node.size_of_set()) {
            let _ = write!(output, " position={position}/{size}");
        }
        let actions = [
            accesskit::Action::Focus,
            accesskit::Action::Click,
            accesskit::Action::SetValue,
            accesskit::Action::SetTextSelection,
            accesskit::Action::Select,
            accesskit::Action::AddToSelection,
            accesskit::Action::RemoveFromSelection,
        ];
        let actions: Vec<String> = actions
            .iter()
            .filter(|action| node.supports_action(**action))
            .map(|action| format!("{action:?}"))
            .collect();
        if !actions.is_empty() {
            let _ = write!(output, " actions=[{}]", actions.join(", "));
        }
        if let Some(selection) = node.text_selection() {
            let _ = write!(
                output,
                " selection={}:{}..{}:{}",
                name(selection.anchor.node),
                selection.anchor.character_index,
                name(selection.focus.node),
                selection.focus.character_index
            );
        }
        if !node.children().is_empty() {
            let _ = write!(output, " children=[{}]", names(node.children()));
        }
        let _ = writeln!(output);
    }
    let _ = writeln!(output, "focus={}", name(update.focus));
    output
}

/// Creates a new 1x1 image. Each call returns a pixmap that is not equal to the others.
pub(crate) fn test_pixmap() -> Pixmap {
    tiny_skia::Pixmap::new(1, 1).unwrap().into()
}

/// A font file for the tests that measure texts.
pub(crate) fn test_font_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tester/assets/fonts/NotoSans-Regular.ttf")
}

/// A user interface together with the global state that its methods require.
///
/// It has the methods of `Ui` that require the global state, without that parameter.
/// Other methods of `Ui` and `Tree` are available through `Deref`.
/// All widgets are removed when it is dropped (see `Ui::clear`).
#[derive(Debug)]
pub(crate) struct TestTree {
    pub ui: Ui,
    pub system: System,
}

impl TestTree {
    /// Creates a tree containing only the root widget, without stylesheets and fonts.
    pub(crate) fn new(root: WidgetBox, event_sender: EventQueueSender) -> Self {
        let mut system = System::new();
        let ui = Ui::new(&mut system, root, event_sender);
        Self { ui, system }
    }

    pub(crate) fn system_mut(&mut self) -> &mut System {
        &mut self.system
    }

    pub(crate) fn handle_event(&mut self, call: QueuedCall) -> Option<WidgetId> {
        self.ui.handle_event(&mut self.system, call)
    }

    pub(crate) fn unrestricted_text_size(
        &mut self,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        measure_text(&self.ui, &mut self.system, id, width)
    }

    /// Reconciles the child widgets of `parent` with an output of `build`
    /// that contains only `new_widget`. Returns the id of the resulting child.
    pub(crate) fn reconcile_built(
        &mut self,
        parent: WidgetId,
        new_widget: &WidgetArc,
    ) -> anyhow::Result<WidgetId> {
        let output = BuildOutput::from(new_widget.clone());
        let key = output.children().keys().next().cloned();
        let children = self.ui.reconcile_built(&mut self.system, parent, &output)?;
        key.and_then(|key| children.get(&key))
            .copied()
            .context("no child for the built widget")
    }

    pub(crate) fn reconcile_built_output(
        &mut self,
        parent: WidgetId,
        output: &BuildOutput,
    ) -> anyhow::Result<&NodeChildren> {
        self.ui.reconcile_built(&mut self.system, parent, output)
    }

    /// Builds `parent` and reconciles its child widgets with the output.
    pub(crate) fn build_and_reconcile(
        &mut self,
        parent: WidgetId,
    ) -> anyhow::Result<&NodeChildren> {
        let (sender, _receiver) = event_queue(1);
        let mut ctx = BuildContext::new(parent, &sender);
        let output = self.ui.widget(parent)?.build(&mut ctx)?;
        self.ui.reconcile_built(&mut self.system, parent, &output)
    }

    pub(crate) fn add_child(
        &mut self,
        parent: WidgetId,
        key: impl Into<Key>,
        widget: WidgetBox,
    ) -> anyhow::Result<WidgetId> {
        self.ui.add_child(&mut self.system, parent, key, widget)
    }

    pub(crate) fn remove_subtree(&mut self, id: WidgetId) -> anyhow::Result<()> {
        self.ui.remove_subtree(&mut self.system, id)
    }

    pub(crate) fn expand(&mut self, start: WidgetId) -> anyhow::Result<()> {
        self.ui.expand(&mut self.system, start)
    }

    pub(crate) fn expand_many(
        &mut self,
        starts: impl IntoIterator<Item = WidgetId>,
    ) -> anyhow::Result<()> {
        self.ui.expand_many(&mut self.system, starts)
    }

    pub(crate) fn update_styles(&mut self) {
        self.ui.update_styles(&mut self.system);
    }

    pub(crate) fn update_layout(&mut self) {
        self.ui.update_layout(&mut self.system);
    }

    pub(crate) fn size_hint(
        &mut self,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<SizeHints> {
        self.ui.size_hint(&mut self.system, id, width)
    }
}

impl Deref for TestTree {
    type Target = Ui;

    fn deref(&self) -> &Ui {
        &self.ui
    }
}

impl DerefMut for TestTree {
    fn deref_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }
}

impl Drop for TestTree {
    fn drop(&mut self) {
        self.ui.clear(&mut self.system);
    }
}

/// Creates a tree whose event queue is not processed.
pub(crate) fn new_tree(root: WidgetBox) -> TestTree {
    let (sender, _receiver) = event_queue(1);
    TestTree::new(root, sender)
}

/// Builds a copy of the widget stored in `content`.
///
/// Tests change `content` of a persistent `Proxy` to simulate
/// a widget whose build output changes over time.
#[derive(Debug, Clone)]
pub(crate) struct Proxy {
    pub content: WidgetArc,
    #[debug(skip)]
    pub common: WidgetCommon,
}

impl Proxy {
    pub(crate) fn new(content: WidgetArc) -> Self {
        Self {
            content,
            common: WidgetCommon::default(),
        }
    }
}

impl Build for Proxy {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.content.clone().into())
    }
}

impl Widget for Proxy {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { content, common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        if !self.content.ptr_eq(content) {
            self.content = content.clone();
            flags |= UpdateFlags::data_modified;
        }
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

/// Returns a copy of a built widget with the specified key (see `Widget::with_key`).
pub(crate) fn keyed(key: impl Into<Key>, widget: WidgetArc) -> WidgetArc {
    let mut copy = widget.clone_box();
    copy.common_mut().set_key(Some(key.into()));
    copy.into_arc()
}

/// Builds the widgets stored in `content` with their keys.
///
/// Tests change `content` of a persistent `Group` to simulate
/// a widget whose build output changes over time.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub content: Children,
    #[debug(skip)]
    pub common: WidgetCommon,
}

impl Group {
    /// Creates a widget that builds nothing.
    pub(crate) fn empty() -> Self {
        Self {
            content: Children::new(),
            common: WidgetCommon::default(),
        }
    }

    /// Creates a widget that builds the specified widgets. The keys must be unique.
    pub(crate) fn new(content: impl IntoIterator<Item = WidgetArc>) -> Self {
        let mut children = Children::new();
        for widget in content {
            children.add(widget).unwrap();
        }
        Self {
            content: children,
            common: WidgetCommon::default(),
        }
    }
}

impl Build for Group {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.content.clone().into())
    }
}

impl Widget for Group {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { content, common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.content.update(content);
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

/// Builds a `Text` showing all its fields:
/// a required property, an optional property and internal state.
#[derive(Debug, Clone, Widget)]
pub(crate) struct Caption {
    #[property(required)]
    pub text: Property<String>,
    pub is_highlighted: ObservableProperty<bool>,
    /// Internal state: not controlled by the creator of the widget.
    pub clicks: u32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Caption {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = format!(
            "{} clicks={} highlighted={}",
            self.text(),
            self.clicks,
            self.is_highlighted()
        );
        Ok(Text::new().with_text(text).arc().into())
    }
}

/// Produces a tree of arbitrary depth: builds a `Block` containing a `Nest`
/// with `depth` reduced by one, down to a `Text` at depth 0.
#[derive(Debug, Clone, Widget)]
pub(crate) struct Nest {
    #[property(required)]
    pub depth: Property<usize>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Nest {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let Some(next_depth) = self.depth().checked_sub(1) else {
            return Ok(Text::new().with_text("leaf").arc().into());
        };
        Ok(Block::new()
            .with_child(Nest::new(next_depth).with_key("next").arc())?
            .arc()
            .into())
    }
}

/// A widget whose `build` fails because it adds two children with the same key.
#[derive(Debug, Clone, Widget)]
pub(crate) struct Broken {
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Broken {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Block::new()
            .with_children([
                Text::new().with_text("first").with_key("a").arc(),
                Text::new().with_text("second").with_key("a").arc(),
            ])?
            .arc()
            .into())
    }
}

/// Builds a `Text` showing `text`, or fails if `fail` is set.
#[derive(Debug, Clone)]
pub(crate) struct Flaky {
    pub text: String,
    pub fail: bool,
    #[debug(skip)]
    pub common: WidgetCommon,
}

impl Flaky {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail: false,
            common: WidgetCommon::default(),
        }
    }

    /// Creates a widget that fails to build.
    pub(crate) fn failing(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail: true,
            common: WidgetCommon::default(),
        }
    }
}

impl Build for Flaky {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        if self.fail {
            bail!("cannot build {:?}", self.text);
        }
        Ok(Text::new().with_text(&self.text).arc().into())
    }
}

impl Widget for Flaky {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { text, fail, common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.text, text);
        flags |= update_field(&mut self.fail, fail);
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

/// Builds a `Block` with a `text` child that shows the number of clicks
/// and the typed characters.
///
/// A mouse button press on the layout is a click; it emits `clicked` with the new number
/// of clicks. Clicks are handled only until `max_clicks` is reached.
/// Keys pressed on the clicker itself are typed; the Enter key makes
/// the keyboard callback fail.
#[derive(Debug, Clone, Widget)]
pub(crate) struct Clicker {
    #[property(required)]
    pub max_clicks: Property<u32>,
    #[debug(skip)]
    pub clicked: EventEmitter<u32>,
    pub clicks: u32,
    pub typed: String,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Clicker {
    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<()> {
        if event.data().state() == ElementState::Pressed {
            self.clicks += 1;
            self.clicked.emit(self.clicks);
        }
        Ok(())
    }
}

impl WidgetWithKeyEvents for Clicker {
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if !input.is_pressed() {
            return Ok(false);
        }
        match key_code(input) {
            Some(KeyCode::Char(char)) => self.typed.push(char),
            Some(KeyCode::Space) => self.typed.push(' '),
            Some(KeyCode::Backspace) => {
                self.typed.pop();
            }
            Some(KeyCode::Enter) => bail!("Enter is not supported"),
            None => return Ok(false),
        }
        Ok(true)
    }
}

impl Build for Clicker {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new().with_text(format!("clicks={} typed={:?}", self.clicks, self.typed));
        let mut layout = Block::new().with_child(text.with_key("text").arc())?;
        if self.clicks < self.max_clicks() {
            layout = layout.after_mouse_input(ctx, Self::mouse_input);
        }
        Ok(layout.arc().into())
    }
}

/// Builds a `Block` with a `summary` text and a `clicker` child.
///
/// The summary shows the number of clicks reported by the clicker's `clicked` event.
/// A key press on the panel itself hides the clicker, the next one shows it again.
/// `build` fails while `fail` is set.
#[derive(Debug, Clone, Default, Widget)]
pub(crate) struct Panel {
    pub clicker_clicks: u32,
    pub clicker_hidden: bool,
    pub fail: bool,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Panel {
    fn clicker_clicked(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.clicker_clicks = event.into_data();
        Ok(())
    }
}

impl WidgetWithKeyEvents for Panel {
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if !event.data().is_pressed() {
            return Ok(false);
        }
        self.clicker_hidden = !self.clicker_hidden;
        Ok(true)
    }
}

impl Build for Panel {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        if self.fail {
            bail!("panel failed");
        }
        let summary = Text::new().with_text(format!("clicker clicks={}", self.clicker_clicks));
        let mut layout = Block::vertical();
        if !self.clicker_hidden {
            let clicker = Clicker::new(10).on_clicked(ctx, Self::clicker_clicked);
            layout = layout.with_child(clicker.with_key("clicker").arc())?;
        }
        layout = layout.with_child(summary.with_key("summary").arc())?;
        Ok(layout.arc().into())
    }
}

/// Reports calls of its `added` and `removed` to `log`.
///
/// Builds `content`, or a `Text` showing `name` if there is none.
/// `added` and `removed` fail after reporting the call if `fail` is set.
#[derive(Debug, Clone)]
pub(crate) struct Tracked {
    pub name: String,
    pub log: LifecycleLog,
    pub content: Option<WidgetArc>,
    pub fail: bool,
    #[debug(skip)]
    pub common: WidgetCommon,
}

impl Tracked {
    pub(crate) fn new(name: impl Into<String>, log: &LifecycleLog) -> Self {
        Self {
            name: name.into(),
            log: log.clone(),
            content: None,
            fail: false,
            common: WidgetCommon::default(),
        }
    }

    pub(crate) fn with_content(mut self, content: WidgetArc) -> Self {
        self.content = Some(content);
        self
    }

    /// Makes `added` and `removed` fail.
    pub(crate) fn failing(mut self) -> Self {
        self.fail = true;
        self
    }
}

impl Build for Tracked {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        match &self.content {
            Some(content) => Ok(content.clone().into()),
            None => Ok(Text::new().with_text(&self.name).arc().into()),
        }
    }
}

impl Widget for Tracked {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            name,
            log,
            content,
            fail,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.name, name);
        self.log = log.clone();
        let same_content = match (&self.content, content) {
            (Some(current), Some(new)) => current.ptr_eq(new),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if !same_content {
            self.content = content.clone();
            flags |= UpdateFlags::data_modified;
        }
        self.fail = *fail;
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn added(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.log.push(format!("added {}", self.name));
        if self.fail {
            bail!("cannot add {:?}", self.name);
        }
        Ok(())
    }

    fn removed(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.log.push(format!("removed {}", self.name));
        if self.fail {
            bail!("cannot remove {:?}", self.name);
        }
        Ok(())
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

/// Calls `Widget::update` outside of a tree.
pub(crate) trait UpdateForTests {
    /// Calls `Widget::update` with an event that gives access to a new `System`.
    fn update_for_tests(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch>;
}

impl<W: Widget + ?Sized> UpdateForTests for W {
    fn update_for_tests(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let mut system = System::new();
        self.update(new, Event::new((), &mut system, WidgetId::for_tests(0)))
    }
}

/// Moves the clock of the application forward, then processes all events:
/// the timers whose time has come tick, each of them at most once.
pub(crate) fn advance_time(app: &mut App, duration: Duration) {
    app.system_mut().advance_clock(duration);
    app.process_events().unwrap();
}
