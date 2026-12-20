use crate::declarative::{
    children::Children,
    input::{KeyEvents, MouseEvents, WidgetWithKeyEvents, WidgetWithMouseEvents},
    key::Key,
    render_context::RenderContext,
    render_output::RenderOutput,
    style::{Style, WidgetWithBackground, WidgetWithLayoutStyle, WidgetWithStyle},
    widget::{
        Render, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetBox, WidgetCommon, update_field,
    },
};

#[cfg(test)]
mod tests;

/// Atomic widget backed by an OS window. It delimits layout areas.
///
/// The children are arranged like the children of a `Layout`.
#[derive(Debug, Clone)]
pub struct Window {
    title: String,
    children: Children,
    mouse_events: MouseEvents,
    key_events: KeyEvents,
    style: Style,
    common: WidgetCommon,
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            children: Children::new(),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
        }
    }

    /// Adds a child. Returns an error if a child with this key already exists.
    pub fn with_child(mut self, key: impl Into<Key>, widget: WidgetArc) -> anyhow::Result<Self> {
        self.children.add(key, widget)?;
        Ok(self)
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

impl Render for Window {
    /// Returns the children.
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(self.children.clone().into())
    }
}

impl Widget for Window {
    fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            title,
            children,
            mouse_events,
            key_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= update_field(&mut self.title, title);
        flags |= self.children.update(children);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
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

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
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

impl WidgetWithMouseEvents for Window {
    fn mouse_events(&self) -> &MouseEvents {
        &self.mouse_events
    }

    fn mouse_events_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithKeyEvents for Window {
    fn key_events(&self) -> &KeyEvents {
        &self.key_events
    }

    fn key_events_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl WidgetWithStyle for Window {
    fn style(&self) -> &Style {
        &self.style
    }

    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithBackground for Window {}
impl WidgetWithLayoutStyle for Window {}
