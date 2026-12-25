use {
    crate::declarative::{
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
/// The children are arranged vertically by default. Use `with_grid_auto_flow`
/// (or `grid-auto-flow` in CSS) to arrange them horizontally.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    children: Children,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Layout {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }
}

impl Build for Layout {
    /// Returns the children.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Layout {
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

impl AsRef<MouseEvents> for Layout {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Layout {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Layout {}

impl AsRef<Style> for Layout {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Layout {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Layout {}

impl WidgetWithItemStyle for Layout {}
impl WidgetWithBackground for Layout {}
impl WidgetWithLayoutStyle for Layout {}
