//! The widget tree together with the subsystems that work on it.

use {
    crate::{
        declarative::{
            event::{EventQueueSender, QueuedCall, ReceiverFn},
            input::{FocusReason, InputMethodEvent, KeyboardInput},
            key::Key,
            render_output::RenderOutput,
            system::System,
            tree::{LifecycleAction, SizeHints, Tree, WidgetId},
            widget::WidgetBox,
        },
        types::{PhysicalPixels, Point, Size},
    },
    std::{collections::BTreeMap, ops::Deref},
    tiny_skia::Pixmap,
    winit::{
        event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::ModifiersState,
    },
};

/// The user interface: the persistent widget tree and the state of everything
/// that works on it (styles, layout, mouse, keyboard focus).
///
/// The tree can be read through `Deref`. Everything that changes the tree
/// or the state around it is done with the methods of this type.
#[derive(Debug)]
pub struct Ui {
    tree: Tree,
}

impl Ui {
    /// Creates a user interface whose tree contains only the root widget (see `Tree::new`).
    pub fn new(system: &mut System, root: WidgetBox, event_sender: EventQueueSender) -> Self {
        Self {
            tree: Tree::new(system, root, event_sender),
        }
    }

    /// See `Tree::on_render`.
    pub fn on_render(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_render(hook);
    }

    /// See `Tree::on_event`.
    pub fn on_event(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_event(hook);
    }

    /// See `Tree::on_style`.
    pub fn on_style(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_style(hook);
    }

    /// See `Tree::on_lifecycle`.
    pub fn on_lifecycle(&mut self, hook: impl FnMut(WidgetId, LifecycleAction) + Send + 'static) {
        self.tree.on_lifecycle(hook);
    }

    /// See `Tree::on_size_hint`.
    pub fn on_size_hint(
        &mut self,
        hook: impl FnMut(WidgetId, Option<PhysicalPixels>) + Send + 'static,
    ) {
        self.tree.on_size_hint(hook);
    }

    /// See `Tree::on_layout`.
    pub fn on_layout(&mut self, hook: impl FnMut(WidgetId) + Send + 'static) {
        self.tree.on_layout(hook);
    }

    /// See `Tree::handle_event`.
    pub fn handle_event(&mut self, system: &mut System, call: QueuedCall) -> Option<WidgetId> {
        self.tree.handle_event(system, call)
    }

    /// See `Tree::handle_timer`.
    pub(crate) fn handle_timer(
        &mut self,
        system: &mut System,
        id: WidgetId,
        callback: &ReceiverFn<()>,
    ) -> Option<WidgetId> {
        self.tree.handle_timer(system, id, callback)
    }

    /// See `Tree::widget_mut`.
    pub fn widget_mut(&mut self, id: WidgetId) -> anyhow::Result<&mut WidgetBox> {
        self.tree.widget_mut(id)
    }

    /// See `Tree::unrestricted_text_size`.
    pub fn unrestricted_text_size(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        self.tree.unrestricted_text_size(system, id, width)
    }

    /// See `Tree::reconcile_rendered`.
    pub fn reconcile_rendered(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        output: &RenderOutput,
    ) -> anyhow::Result<&BTreeMap<Key, WidgetId>> {
        self.tree.reconcile_rendered(system, parent, output)
    }

    /// See `Tree::add_child`.
    pub fn add_child(
        &mut self,
        system: &mut System,
        parent: WidgetId,
        key: impl Into<Key>,
        widget: WidgetBox,
    ) -> anyhow::Result<WidgetId> {
        self.tree.add_child(system, parent, key, widget)
    }

    /// See `Tree::remove_subtree`.
    pub fn remove_subtree(&mut self, system: &mut System, id: WidgetId) -> anyhow::Result<()> {
        self.tree.remove_subtree(system, id)
    }

    /// See `Tree::clear`.
    pub fn clear(&mut self, system: &mut System) {
        self.tree.clear(system);
    }

    /// See `Tree::expand`.
    pub fn expand(&mut self, system: &mut System, start: WidgetId) -> anyhow::Result<()> {
        self.tree.expand(system, start)
    }

    /// See `Tree::expand_many`.
    pub fn expand_many(
        &mut self,
        system: &mut System,
        starts: impl IntoIterator<Item = WidgetId>,
    ) -> anyhow::Result<()> {
        self.tree.expand_many(system, starts)
    }

    /// See `Tree::update_styles`.
    pub fn update_styles(&mut self, system: &mut System) {
        self.tree.update_styles(system);
    }

    /// See `Tree::update_layout`.
    pub fn update_layout(&mut self, system: &mut System) {
        self.tree.update_layout(system);
    }

    /// See `Tree::invalidate_layout`.
    pub fn invalidate_layout(&mut self) {
        self.tree.invalidate_layout();
    }

    /// See `Tree::set_window_size`.
    pub fn set_window_size(&mut self, id: WidgetId, size: Option<Size>) -> anyhow::Result<()> {
        self.tree.set_window_size(id, size)
    }

    /// See `Tree::size_hint`.
    pub fn size_hint(
        &mut self,
        system: &mut System,
        id: WidgetId,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<SizeHints> {
        self.tree.size_hint(system, id, width)
    }

    /// See `Tree::draw_window`.
    pub fn draw_window(
        &mut self,
        system: &mut System,
        window: WidgetId,
        pixmap: &mut Pixmap,
    ) -> anyhow::Result<()> {
        self.tree.draw_window(system, window, pixmap)
    }

    /// See `Tree::cursor_moved`.
    pub fn cursor_moved(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        pos: Point,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.cursor_moved(system, window, device_id, pos)
    }

    /// See `Tree::cursor_left`.
    pub fn cursor_left(
        &mut self,
        system: &mut System,
        window: WidgetId,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.cursor_left(system, window)
    }

    /// See `Tree::mouse_input`.
    pub fn mouse_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        state: ElementState,
        button: MouseButton,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree
            .mouse_input(system, window, device_id, state, button)
    }

    /// See `Tree::mouse_wheel`.
    pub fn mouse_wheel(
        &mut self,
        system: &mut System,
        window: WidgetId,
        device_id: DeviceId,
        delta: MouseScrollDelta,
        touch_phase: TouchPhase,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree
            .mouse_wheel(system, window, device_id, delta, touch_phase)
    }

    /// See `Tree::window_focus_changed`.
    pub fn window_focus_changed(
        &mut self,
        system: &mut System,
        window: WidgetId,
        is_focused: bool,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.window_focus_changed(system, window, is_focused)
    }

    /// See `Tree::keyboard_input`.
    pub fn keyboard_input(
        &mut self,
        system: &mut System,
        id: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        self.tree.keyboard_input(system, id, input)
    }

    /// See `Tree::input_method_event`.
    pub fn input_method_event(
        &mut self,
        system: &mut System,
        id: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<(bool, Vec<WidgetId>)> {
        self.tree.input_method_event(system, id, event)
    }

    /// See `Tree::update_focus`.
    pub fn update_focus(&mut self, system: &mut System) -> Vec<WidgetId> {
        self.tree.update_focus(system)
    }

    /// See `Tree::set_focus`.
    pub fn set_focus(
        &mut self,
        system: &mut System,
        id: WidgetId,
        reason: FocusReason,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.set_focus(system, id, reason)
    }

    /// See `Tree::set_modifiers`.
    pub fn set_modifiers(
        &mut self,
        window: WidgetId,
        modifiers: ModifiersState,
    ) -> anyhow::Result<()> {
        self.tree.set_modifiers(window, modifiers)
    }

    /// See `Tree::take_ime_reset_request`.
    pub fn take_ime_reset_request(&mut self, window: WidgetId) -> bool {
        self.tree.take_ime_reset_request(window)
    }

    /// See `Tree::sync_native_ime`.
    pub(crate) fn sync_native_ime(&mut self) {
        self.tree.sync_native_ime();
    }

    /// See `Tree::window_keyboard_input`.
    pub fn window_keyboard_input(
        &mut self,
        system: &mut System,
        window: WidgetId,
        input: KeyboardInput,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.window_keyboard_input(system, window, input)
    }

    /// See `Tree::window_input_method_event`.
    pub fn window_input_method_event(
        &mut self,
        system: &mut System,
        window: WidgetId,
        event: InputMethodEvent,
    ) -> anyhow::Result<Vec<WidgetId>> {
        self.tree.window_input_method_event(system, window, event)
    }
}

impl Deref for Ui {
    type Target = Tree;

    fn deref(&self) -> &Tree {
        &self.tree
    }
}
