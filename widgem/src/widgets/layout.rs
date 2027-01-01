use {
    crate::{
        build_context::BuildContext,
        build_output::BuildOutput,
        children::Children,
        event::Event,
        input::{MouseEvents, WidgetWithMouseEvents},
        key::Key,
        style::{
            Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle,
            WidgetWithStyle,
        },
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon},
    },
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// A widget that arranges its children and clips them to its area.
///
/// Use `Block::horizontal()` for a single row of children and `Block::vertical()`
/// for a single column. Use `Block::new()` for any other arrangement and position
/// the children with the grid properties (e.g. `with_grid_column` or `grid-auto-flow` in CSS).
#[derive(Debug, Clone, Default)]
pub struct Block {
    children: Children,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Block {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a block that arranges its children in a single row.
    ///
    /// The block has the `horizontal` class. The theme sets `grid-auto-flow` for it.
    pub fn horizontal() -> Self {
        Self::new().with_class("horizontal")
    }

    /// Creates a block that arranges its children in a single column.
    ///
    /// The block has the `vertical` class. The theme sets `grid-auto-flow` for it.
    pub fn vertical() -> Self {
        Self::new().with_class("vertical")
    }

    /// Adds a child with the key of `widget`, or with the next auto key
    /// if it has no key (see `Widget::with_key`).
    /// Returns an error if a child with this key already exists.
    pub fn with_child(mut self, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(widget)?;
        Ok(self)
    }

    /// Adds children after the ones that the block already has: each of them
    /// is added like `with_child` does, in the order of the iterator.
    /// Returns an error if a child with the key of one of them already exists.
    pub fn with_children(
        mut self,
        widgets: impl IntoIterator<Item = WidgetArc>,
    ) -> anyhow::Result<Self> {
        for widget in widgets {
            self.children.add(widget)?;
        }
        Ok(self)
    }

    /// Adds a child with the specified key. Returns an error if a child
    /// with this key already exists. The key of `widget` has no effect
    /// (see `Children::add_with_key`).
    pub(crate) fn with_child_at(
        mut self,
        key: impl Into<Key>,
        widget: WidgetArc,
    ) -> anyhow::Result<Self> {
        self.children.add_with_key(key, widget)?;
        Ok(self)
    }
}

impl Build for Block {
    /// Returns the children.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Block {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            children,
            mouse_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.children.update(children);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<MouseEvents> for Block {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Block {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Block {}

impl AsRef<Style> for Block {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Block {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Block {}

impl WidgetWithItemStyle for Block {}
impl WidgetWithBackground for Block {}
impl WidgetWithLayoutStyle for Block {}
