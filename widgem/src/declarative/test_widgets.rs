//! Widgets used in tests.

use {
    crate::declarative::{
        event::event_queue,
        property::Property,
        render_context::RenderContext,
        tree::{Tree, WidgetId},
        widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
        widgets::{Layout, Text},
    },
    anyhow::bail,
};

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

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { content } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.content = content.clone();
        Ok(())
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

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self {
            text,
            highlighted,
            clicks: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.text.clone_from(text);
        self.highlighted.reconcile(*highlighted);
        Ok(())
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

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        let Self { depth } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.depth = *depth;
        Ok(())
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

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// Renders a `Text` showing `text`, or fails if `fail` is set.
#[derive(Debug, Clone)]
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

    fn update(&mut self, new: &dyn Widget) -> Result<(), TypeMismatch> {
        self.clone_from(new.downcast_ref::<Self>().ok_or(TypeMismatch)?);
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
