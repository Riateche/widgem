//! Widgets used in tests.

use {
    crate::{
        declarative::{
            app::{App, AppBuilder},
            build_context::BuildContext,
            build_output::{BuildOutput, SINGLE_CHILD_KEY},
            children::Children,
            event::{Event, EventEmitter, EventQueueSender, QueuedCall, event_queue},
            input::{
                Action, KeyCode, KeyEvents, KeyboardInput, MouseInputEvent, WidgetWithKeyEvents,
                WidgetWithMouseEvents,
            },
            key::{Key, KeyPath},
            property::Property,
            style::StyleChange,
            system::System,
            tree::{LifecycleAction, WidgetId},
            ui::{SizeHints, Ui},
            widget::{
                Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon,
                update_field,
            },
            widgets::{Layout, Text},
        },
        pixmap::Pixmap,
        shortcut::{KeyCombinations, Modifiers, ShortcutKey},
        types::{PhysicalPixels, Point, Size},
    },
    anyhow::{Context, bail},
    std::{
        collections::BTreeMap,
        mem,
        ops::{Deref, DerefMut},
        path::PathBuf,
        sync::{Arc, Mutex},
        time::Duration,
    },
    winit::{
        event::{DeviceId, ElementState, MouseButton},
        keyboard::ModifiersState,
    },
};

/// Returns a `mouse_input` event of the left mouse button at zero position.
pub fn mouse_input_event(state: ElementState) -> MouseInputEvent {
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

/// Emits the `mouse_input` event of the widget at `path` and processes all events.
///
/// The event is only sent to the handlers registered by the parent of the widget:
/// it's not dispatched (see `move_mouse_to` and `mouse_button` for that),
/// so the widget doesn't have to be in a `Window`.
pub fn emit_mouse_input(
    app: &mut App,
    path: &KeyPath,
    event: MouseInputEvent,
) -> anyhow::Result<()> {
    let id = app
        .ui()
        .find(path)
        .with_context(|| format!("no widget at {path}"))?;
    let widget = app
        .ui()
        .widget(id)?
        .as_widget_with_mouse_events()
        .with_context(|| format!("widget at {path} does not have mouse events"))?;
    widget.mouse_events().mouse_input.emit(event);
    app.process_events()
}

/// Returns the window that contains the widget at `path`.
pub fn window_of(app: &App, path: &KeyPath) -> WidgetId {
    let id = app.ui().find(path).unwrap();
    app.ui().window_of(id).unwrap().unwrap()
}

/// Returns the position of the centre of the widget at `path` in its window.
pub fn center_of(app: &App, path: &KeyPath) -> Point {
    let id = app.ui().find(path).unwrap();
    let rect = app.ui().rect_in_window(id).unwrap().unwrap();
    Point::new(
        rect.left() + rect.size_x() / 2,
        rect.top() + rect.size_y() / 2,
    )
}

/// Moves the mouse pointer to the centre of the widget at `path`.
pub fn move_mouse_to(app: &mut App, path: &KeyPath) {
    let (window, pos) = (window_of(app, path), center_of(app, path));
    app.cursor_moved(window, DeviceId::dummy(), pos).unwrap();
}

/// Presses or releases a mouse button in the window that contains the widget at `path`,
/// at the current position of the mouse pointer.
pub fn mouse_button(app: &mut App, path: &KeyPath, state: ElementState, button: MouseButton) {
    let window = window_of(app, path);
    app.mouse_input(window, DeviceId::dummy(), state, button)
        .unwrap();
}

/// Returns a press of the first key combination of a shortcut on this platform.
pub fn shortcut_press(shortcut: &KeyCombinations) -> KeyboardInput {
    let combination = &shortcut.0[0];
    let input = match &combination.key {
        ShortcutKey::Logical(key) => KeyboardInput::named(*key, ElementState::Pressed),
        ShortcutKey::Physical(key) => {
            KeyboardInput::new(KeyCode::Char('?'), Action::Down).with_physical_key(*key)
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
pub fn click_at(app: &mut App, path: &KeyPath) {
    move_mouse_to(app, path);
    mouse_button(app, path, ElementState::Pressed, MouseButton::Left);
    mouse_button(app, path, ElementState::Released, MouseButton::Left);
}

/// List of widgets reported by a hook of a `Tree`. Clones share the list.
#[derive(Debug, Clone, Default)]
pub struct IdLog(Arc<Mutex<Vec<WidgetId>>>);

impl IdLog {
    /// Returns the widgets reported since the previous call, in the order of the reports.
    pub fn take(&self) -> Vec<WidgetId> {
        mem::take(&mut *self.0.lock().unwrap())
    }

    fn push(&self, id: WidgetId) {
        self.0.lock().unwrap().push(id);
    }
}

/// List of calls reported by `Tracked` and `StyleTracked` widgets.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub struct LifecycleLog(Arc<Mutex<Vec<String>>>);

impl LifecycleLog {
    /// Returns the calls reported since the previous call, in the order of the reports:
    /// `added <name>` or `removed <name>` for each of them.
    pub fn take(&self) -> Vec<String> {
        mem::take(&mut *self.0.lock().unwrap())
    }

    fn push(&self, entry: String) {
        self.0.lock().unwrap().push(entry);
    }
}

/// Starts recording the widgets built by `tree`.
pub fn log_builds(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_build(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose event handlers are called by `tree`.
pub fn log_events(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_event(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose styles are calculated by `tree`.
pub fn log_styles(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_style(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets that arrange the widgets they contain in `tree`.
pub fn log_layouts(ui: &mut Ui) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    ui.on_layout(move |id| hook_log.push(id));
    log
}

/// A size hint reported by the `on_size_hint` hook of a `Tree`: the widget
/// and the width that its vertical size hint is calculated for,
/// or `None` for its horizontal size hint.
pub type SizeHintReport = (WidgetId, Option<PhysicalPixels>);

/// List of size hints reported by the `on_size_hint` hook of a `Tree`.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub struct SizeHintLog(Arc<Mutex<Vec<SizeHintReport>>>);

impl SizeHintLog {
    /// Returns the reports since the previous call, in the order they were made.
    pub fn take(&self) -> Vec<SizeHintReport> {
        mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Starts recording the size hints calculated by `tree`.
pub fn log_size_hints(ui: &mut Ui) -> SizeHintLog {
    let log = SizeHintLog::default();
    let hook_log = log.clone();
    ui.on_size_hint(move |id, width| hook_log.0.lock().unwrap().push((id, width)));
    log
}

/// List of widgets and actions reported by the `on_lifecycle` hook of a `Tree`.
/// Clones share the list.
#[derive(Debug, Clone, Default)]
pub struct ActionLog(Arc<Mutex<Vec<(WidgetId, LifecycleAction)>>>);

impl ActionLog {
    /// Returns the reports since the previous call, in the order they were made.
    pub fn take(&self) -> Vec<(WidgetId, LifecycleAction)> {
        mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Starts recording the widgets added to `tree` and removed from it.
pub fn log_lifecycle(ui: &mut Ui) -> ActionLog {
    let log = ActionLog::default();
    let hook_log = log.clone();
    ui.on_lifecycle(move |id, action| hook_log.0.lock().unwrap().push((id, action)));
    log
}

/// Calls `build` of a widget that is not in a tree. Returns the widgets it builds.
pub fn built_children(widget: &dyn Widget) -> Children {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = BuildContext::new(WidgetId::for_tests(0), &sender);
    widget.build(&mut ctx).unwrap().children().clone()
}

/// Returns the widget of an output of `build` that was created from a single widget.
pub fn single_built(output: &BuildOutput) -> anyhow::Result<WidgetArc> {
    let children = output.children();
    let widget = children.get(&SINGLE_CHILD_KEY);
    match widget {
        Some(widget) if children.len() == 1 => Ok(widget.clone()),
        _ => bail!("expected a single built widget, got {output:?}"),
    }
}

/// Starts creating an application that doesn't load the fonts installed in the OS:
/// loading them is slow and makes the result depend on the environment.
pub fn test_app_builder(root: impl Widget) -> AppBuilder {
    App::builder(root).with_system_fonts(false)
}

/// Creates an application with the built-in theme that doesn't load
/// the fonts installed in the OS.
pub fn test_app(root: impl Widget) -> anyhow::Result<App> {
    test_app_builder(root).build()
}

/// Creates an application with the built-in theme and the test font:
/// a text cannot be measured, drawn or edited without fonts.
pub fn test_app_with_font(root: impl Widget) -> App {
    test_app_builder(root)
        .with_font(test_font_path())
        .build()
        .unwrap()
}

/// Requests the accessibility tree of the `Window` at `path`
/// and returns it as a text (see `accessibility_dump`).
pub fn accessibility_tree(app: &mut App, path: &KeyPath) -> String {
    let window = app.ui().find(path).unwrap();
    app.set_accessibility_active(window, true).unwrap();
    accessibility_changes(app, path)
}

/// Returns what has changed in the accessibility tree of the `Window` at `path`
/// as a text (see `accessibility_dump`). Returns an empty text if nothing has changed.
pub fn accessibility_changes(app: &mut App, path: &KeyPath) -> String {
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
/// (the position and the size), whether it's disabled, the actions (only `Focus`,
/// `Click`, `SetValue` and `SetTextSelection` are shown), the text selection
/// (the anchor and the focus) and the children. The name of the primary node
/// of a widget is the path of the widget. The name of an additional node
/// is `+` and its number. The first line names the root if the update
/// is the whole tree, and the last line names the focused node.
pub fn accessibility_dump(ui: &Ui, update: &accesskit::TreeUpdate) -> String {
    use std::fmt::Write;

    const ADDITIONAL_NODE_BIT: u64 = 1 << 63;
    let name = |id: accesskit::NodeId| {
        if id.0 & ADDITIONAL_NODE_BIT != 0 {
            return format!("+{}", id.0 & !ADDITIONAL_NODE_BIT);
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
        if node.is_disabled() {
            let _ = write!(output, " disabled");
        }
        let actions = [
            accesskit::Action::Focus,
            accesskit::Action::Click,
            accesskit::Action::SetValue,
            accesskit::Action::SetTextSelection,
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
pub fn test_pixmap() -> Pixmap {
    tiny_skia::Pixmap::new(1, 1).unwrap().into()
}

/// A font file for the tests that measure texts.
pub fn test_font_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tester/assets/fonts/NotoSans-Regular.ttf")
}

/// A user interface together with the global state that its methods require.
///
/// It has the methods of `Ui` that require the global state, without that parameter.
/// Other methods of `Ui` and `Tree` are available through `Deref`.
/// All widgets are removed when it is dropped (see `Ui::clear`).
#[derive(Debug)]
pub struct TestTree {
    pub ui: Ui,
    pub system: System,
}

impl TestTree {
    /// Creates a tree containing only the root widget, without stylesheets and fonts.
    pub fn new(root: WidgetBox, event_sender: EventQueueSender) -> Self {
        let mut system = System::new();
        let ui = Ui::new(&mut system, root, event_sender);
        Self { ui, system }
    }

    pub fn system_mut(&mut self) -> &mut System {
        &mut self.system
    }

    pub fn handle_event(&mut self, call: QueuedCall) -> Option<WidgetId> {
        self.ui.handle_event(&mut self.system, call)
    }

    pub fn unrestricted_text_size(
        &mut self,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        self.ui.unrestricted_text_size(&mut self.system, id, width)
    }

    /// Reconciles the child widgets of `parent` with an output of `build`
    /// that contains only `new_widget`. Returns the id of the resulting child.
    pub fn reconcile_built(
        &mut self,
        parent: WidgetId,
        new_widget: &WidgetArc,
    ) -> anyhow::Result<WidgetId> {
        let output = BuildOutput::from(new_widget.clone());
        let children = self.ui.reconcile_built(&mut self.system, parent, &output)?;
        children
            .get(&SINGLE_CHILD_KEY)
            .copied()
            .context("no child for the built widget")
    }

    pub fn reconcile_built_output(
        &mut self,
        parent: WidgetId,
        output: &BuildOutput,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        self.ui.reconcile_built(&mut self.system, parent, output)
    }

    /// Builds `parent` and reconciles its child widgets with the output.
    pub fn build_and_reconcile(
        &mut self,
        parent: WidgetId,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        let (sender, _receiver) = event_queue(1);
        let mut ctx = BuildContext::new(parent, &sender);
        let output = self.ui.widget(parent)?.build(&mut ctx)?;
        self.ui.reconcile_built(&mut self.system, parent, &output)
    }

    pub fn add_child(
        &mut self,
        parent: WidgetId,
        key: impl Into<Key>,
        widget: WidgetBox,
    ) -> anyhow::Result<WidgetId> {
        self.ui.add_child(&mut self.system, parent, key, widget)
    }

    pub fn remove_subtree(&mut self, id: WidgetId) -> anyhow::Result<()> {
        self.ui.remove_subtree(&mut self.system, id)
    }

    pub fn expand(&mut self, start: WidgetId) -> anyhow::Result<()> {
        self.ui.expand(&mut self.system, start)
    }

    pub fn expand_many(
        &mut self,
        starts: impl IntoIterator<Item = WidgetId>,
    ) -> anyhow::Result<()> {
        self.ui.expand_many(&mut self.system, starts)
    }

    pub fn update_styles(&mut self) {
        self.ui.update_styles(&mut self.system);
    }

    pub fn update_layout(&mut self) {
        self.ui.update_layout(&mut self.system);
    }

    pub fn size_hint(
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
pub fn new_tree(root: WidgetBox) -> TestTree {
    let (sender, _receiver) = event_queue(1);
    TestTree::new(root, sender)
}

/// Builds a copy of the widget stored in `content`.
///
/// Tests change `content` of a persistent `Proxy` to simulate
/// a widget whose build output changes over time.
#[derive(Debug, Clone)]
pub struct Proxy {
    pub content: WidgetArc,
    pub common: WidgetCommon,
}

impl Proxy {
    pub fn new(content: WidgetArc) -> Self {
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

/// Builds the widgets stored in `content` with their keys.
///
/// Tests change `content` of a persistent `Group` to simulate
/// a widget whose build output changes over time.
#[derive(Debug, Clone)]
pub struct Group {
    pub content: Children,
    pub common: WidgetCommon,
}

impl Group {
    /// Creates a widget that builds nothing.
    pub fn empty() -> Self {
        Self {
            content: Children::new(),
            common: WidgetCommon::default(),
        }
    }

    /// Creates a widget that builds the specified widgets. The keys must be unique.
    pub fn new<K: Into<Key>>(content: impl IntoIterator<Item = (K, WidgetArc)>) -> Self {
        let mut children = Children::new();
        for (key, widget) in content {
            children.add(key, widget).unwrap();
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
pub struct Caption {
    #[required]
    pub text: String,
    pub highlighted: Property<bool>,
    /// Internal state: not controlled by the creator of the widget.
    #[hidden]
    pub clicks: u32,
    common: WidgetCommon,
}

impl Build for Caption {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = format!(
            "{} clicks={} highlighted={}",
            self.text,
            self.clicks,
            self.highlighted.get()
        );
        Ok(Text::new(text).arc().into())
    }
}

/// Produces a tree of arbitrary depth: builds a `Layout` containing a `Nest`
/// with `depth` reduced by one, down to a `Text` at depth 0.
#[derive(Debug, Clone, Widget)]
pub struct Nest {
    #[required]
    pub depth: usize,
    common: WidgetCommon,
}

impl Build for Nest {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let Some(next_depth) = self.depth.checked_sub(1) else {
            return Ok(Text::new("leaf").arc().into());
        };
        Ok(Layout::new()
            .with_child("next", Nest::new(next_depth).arc())?
            .arc()
            .into())
    }
}

/// A widget whose `build` fails because it adds two children with the same key.
#[derive(Debug, Clone, Widget)]
pub struct Broken {
    common: WidgetCommon,
}

impl Build for Broken {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Layout::new()
            .with_child("a", Text::new("first").arc())?
            .with_child("a", Text::new("second").arc())?
            .arc()
            .into())
    }
}

/// Builds a `Text` showing `text`, or fails if `fail` is set.
#[derive(Debug, Clone)]
pub struct Flaky {
    pub text: String,
    pub fail: bool,
    pub common: WidgetCommon,
}

impl Flaky {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail: false,
            common: WidgetCommon::default(),
        }
    }

    /// Creates a widget that fails to build.
    pub fn failing(text: impl Into<String>) -> Self {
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
        Ok(Text::new(&self.text).arc().into())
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

/// Builds a `Layout` with a `text` child that shows the number of clicks
/// and the typed characters.
///
/// A mouse button press on the layout is a click; it emits `clicked` with the new number
/// of clicks. Clicks are handled only until `max_clicks` is reached.
/// Keys pressed on the clicker itself are typed; the Enter key makes
/// the keyboard callback fail.
#[derive(Debug, Clone, Widget)]
#[extensions(WidgetWithKeyEvents)]
pub struct Clicker {
    #[required]
    pub max_clicks: u32,
    pub clicked: EventEmitter<u32>,
    #[hidden]
    pub clicks: u32,
    #[hidden]
    pub typed: String,
    key_events: KeyEvents,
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
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.action() != Action::Down {
            return Ok(false);
        }
        match input.key() {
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
        let text = Text::new(format!("clicks={} typed={:?}", self.clicks, self.typed));
        let mut layout = Layout::new().with_child("text", text.arc())?;
        if self.clicks < self.max_clicks {
            layout = layout.on_mouse_input(ctx, Self::mouse_input);
        }
        Ok(layout.arc().into())
    }
}

/// Builds a `Layout` with a `summary` text and a `clicker` child.
///
/// The summary shows the number of clicks reported by the clicker's `clicked` event.
/// A key press on the panel itself hides the clicker, the next one shows it again.
/// `build` fails while `fail` is set.
#[derive(Debug, Clone, Default, Widget)]
#[extensions(WidgetWithKeyEvents)]
pub struct Panel {
    #[hidden]
    pub clicker_clicks: u32,
    #[hidden]
    pub clicker_hidden: bool,
    #[hidden]
    pub fail: bool,
    key_events: KeyEvents,
    common: WidgetCommon,
}

impl Panel {
    fn clicker_clicked(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.clicker_clicks = event.into_data();
        Ok(())
    }
}

impl WidgetWithKeyEvents for Panel {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }

    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        if event.data().action() != Action::Down {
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
        let summary = Text::new(format!("clicker clicks={}", self.clicker_clicks));
        let mut layout = Layout::new().with_child("summary", summary.arc())?;
        if !self.clicker_hidden {
            let clicker = Clicker::new(10).on_clicked(ctx, Self::clicker_clicked);
            layout = layout.with_child("clicker", clicker.arc())?;
        }
        Ok(layout.arc().into())
    }
}

/// Reports calls of its `added` and `removed` to `log`.
///
/// Builds `content`, or a `Text` showing `name` if there is none.
/// `added` and `removed` fail after reporting the call if `fail` is set.
#[derive(Debug, Clone)]
pub struct Tracked {
    pub name: String,
    pub log: LifecycleLog,
    pub content: Option<WidgetArc>,
    pub fail: bool,
    pub common: WidgetCommon,
}

impl Tracked {
    pub fn new(name: impl Into<String>, log: &LifecycleLog) -> Self {
        Self {
            name: name.into(),
            log: log.clone(),
            content: None,
            fail: false,
            common: WidgetCommon::default(),
        }
    }

    pub fn with_content(mut self, content: WidgetArc) -> Self {
        self.content = Some(content);
        self
    }

    /// Makes `added` and `removed` fail.
    pub fn failing(mut self) -> Self {
        self.fail = true;
        self
    }
}

impl Build for Tracked {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        match &self.content {
            Some(content) => Ok(content.clone().into()),
            None => Ok(Text::new(&self.name).arc().into()),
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

/// Reports calls of its `style_changed` to `log` as `style <name> <font size>`.
///
/// Builds a `Text` showing `name`. `style_changed` fails after reporting the call
/// if `fail` is set.
#[derive(Debug, Clone)]
pub struct StyleTracked {
    pub name: String,
    pub log: LifecycleLog,
    pub fail: bool,
    pub common: WidgetCommon,
}

impl StyleTracked {
    pub fn new(name: impl Into<String>, log: &LifecycleLog) -> Self {
        Self {
            name: name.into(),
            log: log.clone(),
            fail: false,
            common: WidgetCommon::default(),
        }
    }

    /// Makes `style_changed` fail.
    pub fn failing(mut self) -> Self {
        self.fail = true;
        self
    }
}

impl Build for StyleTracked {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new(&self.name).arc().into())
    }
}

impl Widget for StyleTracked {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            name,
            log,
            fail,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.name, name);
        self.log = log.clone();
        self.fail = *fail;
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn style_changed(&mut self, event: Event<'_, StyleChange<'_>>) -> anyhow::Result<()> {
        let font_size = event.data().inherited().font_size.to_f32();
        self.log.push(format!("style {} {font_size}", self.name));
        if self.fail {
            bail!("cannot style {:?}", self.name);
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
pub trait UpdateForTests {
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
pub fn advance_time(app: &mut App, duration: Duration) {
    app.system_mut().advance_clock(duration);
    app.process_events().unwrap();
}
