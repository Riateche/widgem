//! Widgets used in tests.

use {
    crate::declarative::{
        property::Property,
        render_context::RenderContext,
        widget::{Widget, WidgetBox},
        widgets::{Layout, Text},
    },
    anyhow::bail,
};

/// Renders a copy of the widget stored in `content`.
///
/// Tests change `content` of a persistent `Proxy` to simulate
/// a widget whose render output changes over time.
#[derive(Debug, Clone)]
pub struct Proxy {
    pub content: WidgetBox,
}

impl Proxy {
    pub fn new(content: WidgetBox) -> Self {
        Self { content }
    }
}

impl Widget for Proxy {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        Ok(self.content.clone())
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { content } = *new.downcast::<Self>()?;
        self.content = content;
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
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        let text = format!(
            "{} clicks={} highlighted={}",
            self.text,
            self.clicks,
            self.highlighted.get()
        );
        Ok(Text::new(text).boxed())
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self {
            text,
            highlighted,
            clicks: _,
        } = *new.downcast::<Self>()?;
        self.text = text;
        self.highlighted.reconcile(highlighted);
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
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        let Some(next_depth) = self.depth.checked_sub(1) else {
            return Ok(Text::new("leaf").boxed());
        };
        Ok(Layout::new()
            .with_child("next", Nest::new(next_depth).boxed())?
            .boxed())
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        let Self { depth } = *new.downcast::<Self>()?;
        self.depth = depth;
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
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        Ok(Layout::new()
            .with_child("a", Text::new("first").boxed())?
            .with_child("a", Text::new("second").boxed())?
            .boxed())
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        new.downcast::<Self>()?;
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
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetBox> {
        if self.fail {
            bail!("cannot render {:?}", self.text);
        }
        Ok(Text::new(&self.text).boxed())
    }

    fn update(&mut self, new: WidgetBox) -> Result<(), WidgetBox> {
        *self = *new.downcast::<Self>()?;
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
