use crate::declarative::{
    event::{Event, EventEmitter, Handler},
    input::{Action, KeyCode, KeyboardInput, MouseButton, MouseInput},
    property::Property,
    render_context::RenderContext,
    widget::{update_field, TypeMismatch, Widget, WidgetArc, WidgetBox},
    widgets::{Direction, Image, Layout, Text},
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
/// Renders a `Layout` with the children `icon` (an `Image`, if the icon is set)
/// and `text` (a `Text`). Emits `triggered` when the left mouse button is pressed
/// over the button or the Space key is pressed.
#[derive(Debug, Clone)]
pub struct Button {
    text: String,
    icon: Property<Option<String>>,
    auto_repeat: Property<bool>,
    visible: Property<bool>,
    triggered: EventEmitter<()>,
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            icon: Property::default(),
            auto_repeat: Property::default(),
            visible: Property::unspecified(true),
            triggered: EventEmitter::new(),
        }
    }

    /// Sets the source of the image displayed before the text.
    pub fn with_icon(mut self, source: impl Into<String>) -> Self {
        self.icon = Property::specified(Some(source.into()));
        self
    }

    /// Sets whether `triggered` is emitted repeatedly while the button is held down.
    ///
    /// The value is only stored: repeating needs a timer, which does not exist yet.
    pub fn with_auto_repeat(mut self, auto_repeat: bool) -> Self {
        self.auto_repeat = Property::specified(auto_repeat);
        self
    }

    /// Sets whether the button is displayed. A button that is not visible
    /// renders an empty `Layout` and cannot be triggered.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = Property::specified(visible);
        self
    }

    /// Registers a handler called when the button is pressed.
    pub fn on_triggered<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, ()>,
    ) -> Self {
        self.triggered.add_handler(ctx, handler);
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn icon(&self) -> Option<&str> {
        self.icon.get().as_deref()
    }

    pub fn auto_repeat(&self) -> bool {
        *self.auto_repeat.get()
    }

    pub fn visible(&self) -> bool {
        *self.visible.get()
    }

    fn layout_mouse_input(&mut self, event: Event<MouseInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.button == MouseButton::Left && input.action == Action::Down {
            self.triggered.emit(());
        }
        Ok(())
    }

    fn layout_keyboard_input(&mut self, event: Event<KeyboardInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.key == KeyCode::Space && input.action == Action::Down {
            self.triggered.emit(());
        }
        Ok(())
    }
}

impl Widget for Button {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let mut layout = Layout::new().with_direction(Direction::Row);
        if !self.visible() {
            return Ok(layout.arc());
        }
        if let Some(icon) = self.icon() {
            layout = layout.with_child("icon", Image::new(icon).arc())?;
        }
        Ok(layout
            .with_child("text", Text::new(&self.text).arc())?
            .on_mouse_input(ctx, Self::layout_mouse_input)
            .on_keyboard_input(ctx, Self::layout_keyboard_input)
            .arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            text,
            icon,
            auto_repeat,
            visible,
            triggered,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut modified = false;
        modified |= update_field(&mut self.text, text);
        modified |= self.icon.reconcile(icon.clone());
        modified |= self.auto_repeat.reconcile(*auto_repeat);
        modified |= self.visible.reconcile(*visible);
        self.triggered.update(triggered);
        Ok(modified)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
