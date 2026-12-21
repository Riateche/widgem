use {
    crate::{
        declarative::{
            event::{Event, EventEmitter},
            input::{
                Action, KeyCode, KeyboardInput, MouseEvents, MouseInputEvent, MouseMoveEvent,
                WidgetWithKeyEvents, WidgetWithMouseEvents,
            },
            property::Property,
            render_context::RenderContext,
            render_output::RenderOutput,
            style::{
                Style, WidgetWithBackground, WidgetWithItemStyle, WidgetWithLayoutStyle,
                values::GridAutoFlow,
            },
            widget::{Render, Widget, WidgetCommon},
            widgets::{Image, Layout, Text},
        },
        pixmap::Pixmap,
    },
    winit::event::{ElementState, MouseButton},
};

#[cfg(test)]
mod tests;

/// A push button with a text and an optional icon.
///
/// Renders a `Layout` with the children `icon` (an `Image`, if the icon is set)
/// and `text` (a `Text`), arranged horizontally.
///
/// Emits `triggered` when the left mouse button is released over the button
/// after it was pressed over it (or when it's pressed, see `trigger_on_press`),
/// and when the Space key is pressed. While the mouse button or the key
/// is held down, the button has the `:active` pseudo-class.
///
/// The button consumes all mouse button events and mouse movements over it.
#[derive(Debug, Clone, Widget)]
#[extensions(WidgetWithMouseEvents)]
pub struct Button {
    #[required]
    text: String,
    /// The image displayed before the text.
    icon: Property<Option<Pixmap>>,
    /// Whether `triggered` is emitted repeatedly while the button is held down.
    ///
    /// The value is only stored: repeating needs a timer, which does not exist yet.
    auto_repeat: Property<bool>,
    /// Whether `triggered` is emitted when the mouse button is pressed
    /// instead of when it's released. Default is `false`.
    trigger_on_press: Property<bool>,
    /// Whether the button stops being pressed when the mouse pointer leaves it
    /// while the mouse button is held down, so that releasing the mouse button
    /// outside of the button doesn't emit `triggered`. The button is pressed again
    /// when the pointer returns. Default is `true`.
    #[property(default = true)]
    mouse_leave_sensitive: Property<bool>,
    /// Emitted when the button is triggered.
    triggered: EventEmitter<()>,
    mouse_events: MouseEvents,
    style: Style,
    #[hidden]
    #[pseudoclass(active)]
    is_active: bool,
    /// Whether the button is pressed with the mouse.
    #[hidden]
    is_pressed_by_mouse: bool,
    /// Whether the button was pressed with the mouse and stopped being pressed
    /// because the pointer left it.
    #[hidden]
    was_pressed_but_moved_out: bool,
    common: WidgetCommon,
}

impl Button {
    /// Changes whether the button is pressed with the mouse.
    /// Emits `triggered` according to `trigger_on_press`, unless `suppress_trigger` is set.
    fn set_pressed(&mut self, value: bool, suppress_trigger: bool) {
        if self.is_pressed_by_mouse == value {
            return;
        }
        self.is_pressed_by_mouse = value;
        self.is_active = value;
        if value == self.trigger_on_press() && !suppress_trigger {
            self.triggered.emit(());
        }
    }

    fn layout_keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.key == KeyCode::Space {
            match input.action {
                Action::Down => {
                    self.is_active = true;
                    self.triggered.emit(());
                }
                Action::Up => self.is_active = false,
            }
        }
        Ok(())
    }
}

impl Render for Button {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut layout = Layout::new().with_grid_auto_flow(GridAutoFlow::Column);
        if let Some(icon) = self.icon() {
            layout = layout.with_child("icon", Image::new(icon.clone()).arc())?;
        }
        Ok(layout
            .with_child("text", Text::new(&self.text).arc())?
            .on_keyboard_input(ctx, Self::layout_keyboard_input)
            .arc()
            .into())
    }
}

impl WidgetWithMouseEvents for Button {
    fn mouse_events(&self) -> &MouseEvents {
        &self.mouse_events
    }

    fn mouse_events_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }

    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.button() == MouseButton::Left {
            match input.state() {
                ElementState::Pressed => self.set_pressed(true, false),
                ElementState::Released => {
                    self.was_pressed_but_moved_out = false;
                    self.set_pressed(false, false);
                }
            }
        }
        Ok(true)
    }

    fn mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        if event.data().is_inside() {
            if self.was_pressed_but_moved_out {
                self.was_pressed_but_moved_out = false;
                self.set_pressed(true, true);
            }
        } else if self.is_pressed_by_mouse && self.mouse_leave_sensitive() {
            self.was_pressed_but_moved_out = true;
            self.set_pressed(false, true);
        }
        Ok(true)
    }
}

impl WidgetWithItemStyle for Button {}
impl WidgetWithBackground for Button {}
impl WidgetWithLayoutStyle for Button {}
