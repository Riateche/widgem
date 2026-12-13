//! Widgets used in tests.

use {
    crate::declarative::{
        event::{event_queue, Event, EventEmitter, Handler},
        input::{Action, KeyCode, KeyboardInput, MouseInput},
        property::Property,
        render_context::RenderContext,
        tree::{Tree, WidgetId},
        widget::{update_field, TypeMismatch, Widget, WidgetArc, WidgetBox},
        widgets::{Layout, Text},
    },
    anyhow::bail,
    std::{
        mem,
        sync::{Arc, Mutex},
    },
};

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

/// Starts recording the widgets rendered by `tree`.
pub fn log_renders(tree: &mut Tree) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    tree.on_render(move |id| hook_log.push(id));
    log
}

/// Starts recording the widgets whose event handlers are called by `tree`.
pub fn log_events(tree: &mut Tree) -> IdLog {
    let log = IdLog::default();
    let hook_log = log.clone();
    tree.on_event(move |id| hook_log.push(id));
    log
}

/// Calls `render` of a widget that is not in a tree.
pub fn render_standalone(widget: &dyn Widget) -> anyhow::Result<WidgetArc> {
    let (sender, _receiver) = event_queue(1);
    widget.render(&mut RenderContext::new(WidgetId::for_tests(0), &sender))
}

/// Creates a tree whose event queue is not processed.
pub fn new_tree(root: WidgetBox) -> Tree {
    let (sender, _receiver) = event_queue(1);
    Tree::new(root, sender)
}

/// Renders a copy of the widget stored in `content`.
///
/// Tests change `content` of a persistent `Proxy` to simulate
/// a widget whose render output changes over time.
#[derive(Debug, Clone)]
pub struct Proxy {
    pub content: WidgetArc,
}

impl Proxy {
    pub fn new(content: WidgetArc) -> Self {
        Self { content }
    }
}

impl Widget for Proxy {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(self.content.clone())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self { content } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        if self.content.ptr_eq(content) {
            return Ok(false);
        }
        self.content = content.clone();
        Ok(true)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Text` showing all its fields:
/// a required property, an optional property and internal state.
#[derive(Debug, Clone)]
pub struct Label {
    pub text: String,
    pub highlighted: Property<bool>,
    /// Internal state: not controlled by the creator of the widget.
    pub clicks: u32,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            highlighted: Property::default(),
            clicks: 0,
        }
    }

    pub fn with_highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = Property::specified(highlighted);
        self
    }
}

impl Widget for Label {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let text = format!(
            "{} clicks={} highlighted={}",
            self.text,
            self.clicks,
            self.highlighted.get()
        );
        Ok(Text::new(text).arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            text,
            highlighted,
            clicks: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.text, text);
        modified |= self.highlighted.reconcile(*highlighted);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Produces a tree of arbitrary depth: renders a `Layout` containing a `Nest`
/// with `depth` reduced by one, down to a `Text` at depth 0.
#[derive(Debug, Clone)]
pub struct Nest {
    pub depth: usize,
}

impl Nest {
    pub fn new(depth: usize) -> Self {
        Self { depth }
    }
}

impl Widget for Nest {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let Some(next_depth) = self.depth.checked_sub(1) else {
            return Ok(Text::new("leaf").arc());
        };
        Ok(Layout::new()
            .with_child("next", Nest::new(next_depth).arc())?
            .arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self { depth } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(update_field(&mut self.depth, depth))
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// A widget whose `render` fails because it adds two children with the same key.
#[derive(Debug, Clone)]
pub struct Broken;

impl Widget for Broken {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Layout::new()
            .with_child("a", Text::new("first").arc())?
            .with_child("a", Text::new("second").arc())?
            .arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(false)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Text` showing `text`, or fails if `fail` is set.
#[derive(Debug, Clone, PartialEq)]
pub struct Flaky {
    pub text: String,
    pub fail: bool,
}

impl Flaky {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail: false,
        }
    }

    /// Creates a widget that fails to render.
    pub fn failing(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fail: true,
        }
    }
}

impl Widget for Flaky {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        if self.fail {
            bail!("cannot render {:?}", self.text);
        }
        Ok(Text::new(&self.text).arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let new = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(update_field(self, new))
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Layout` with a `text` child that shows the number of clicks
/// and the typed characters.
///
/// A mouse button press on the layout is a click; it emits `clicked` with the new number
/// of clicks. Clicks are handled only until `max_clicks` is reached.
/// Keys pressed on the layout are typed; the Enter key makes the keyboard handler fail.
#[derive(Debug, Clone)]
pub struct Clicker {
    pub max_clicks: u32,
    pub clicked: EventEmitter<u32>,
    pub clicks: u32,
    pub typed: String,
}

impl Clicker {
    pub fn new(max_clicks: u32) -> Self {
        Self {
            max_clicks,
            clicked: EventEmitter::new(),
            clicks: 0,
            typed: String::new(),
        }
    }

    pub fn on_clicked<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, u32>,
    ) -> Self {
        self.clicked.add_handler(ctx, handler);
        self
    }

    fn mouse_input(&mut self, event: Event<MouseInput>) -> anyhow::Result<()> {
        if event.data().action == Action::Down {
            self.clicks += 1;
            self.clicked.emit(self.clicks);
        }
        Ok(())
    }

    fn keyboard_input(&mut self, event: Event<KeyboardInput>) -> anyhow::Result<()> {
        let KeyboardInput { key, action } = event.into_data();
        if action == Action::Down {
            match key {
                KeyCode::Char(char) => self.typed.push(char),
                KeyCode::Space => self.typed.push(' '),
                KeyCode::Backspace => {
                    self.typed.pop();
                }
                KeyCode::Enter => bail!("Enter is not supported"),
            }
        }
        Ok(())
    }
}

impl Widget for Clicker {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let text = Text::new(format!("clicks={} typed={:?}", self.clicks, self.typed));
        let mut layout = Layout::new()
            .on_keyboard_input(ctx, Self::keyboard_input)
            .with_child("text", text.arc())?;
        if self.clicks < self.max_clicks {
            layout = layout.on_mouse_input(ctx, Self::mouse_input);
        }
        Ok(layout.arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            max_clicks,
            clicked,
            clicks: _,
            typed: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.max_clicks, max_clicks);
        self.clicked.update(clicked);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Layout` with a `summary` text and a `clicker` child.
///
/// The summary shows the number of clicks reported by the clicker's `clicked` event.
/// A key press on the layout hides the clicker, the next one shows it again.
/// `render` fails while `fail` is set.
#[derive(Debug, Clone, Default)]
pub struct Panel {
    pub clicker_clicks: u32,
    pub clicker_hidden: bool,
    pub fail: bool,
}

impl Panel {
    pub fn new() -> Self {
        Self::default()
    }

    fn clicker_clicked(&mut self, event: Event<u32>) -> anyhow::Result<()> {
        self.clicker_clicks = event.into_data();
        Ok(())
    }

    fn keyboard_input(&mut self, event: Event<KeyboardInput>) -> anyhow::Result<()> {
        if event.data().action == Action::Down {
            self.clicker_hidden = !self.clicker_hidden;
        }
        Ok(())
    }
}

impl Widget for Panel {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        if self.fail {
            bail!("panel failed");
        }
        let summary = Text::new(format!("clicker clicks={}", self.clicker_clicks));
        let mut layout = Layout::new()
            .on_keyboard_input(ctx, Self::keyboard_input)
            .with_child("summary", summary.arc())?;
        if !self.clicker_hidden {
            let clicker = Clicker::new(10).on_clicked(ctx, Self::clicker_clicked);
            layout = layout.with_child("clicker", clicker.arc())?;
        }
        Ok(layout.arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(false)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
