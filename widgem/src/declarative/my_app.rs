//! Example application used by the end-to-end tests.

use crate::declarative::{
    event::{Event, EventEmitter, Handler},
    render_context::RenderContext,
    widget::{TypeMismatch, Widget, WidgetArc, WidgetBox},
    widgets::{Button, Layout, Text, TextInput, Window},
};

#[cfg(test)]
mod tests;

/// The root widget: a window containing a `MyForm`.
/// The window title shows the name that was submitted last.
#[derive(Debug, Clone, Default)]
pub struct MyApp {
    submitted_name: Option<String>,
}

impl MyApp {
    pub fn new() -> Self {
        Self::default()
    }

    fn form_submitted(&mut self, event: Event<String>) -> anyhow::Result<()> {
        self.submitted_name = Some(event.into_data());
        Ok(())
    }
}

impl Widget for MyApp {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let title = match &self.submitted_name {
            Some(name) => format!("My app: {name}"),
            None => "My app".into(),
        };
        Ok(Window::new(title)
            .with_child(
                "form",
                MyForm::new().on_submitted(ctx, Self::form_submitted).arc(),
            )?
            .arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self { submitted_name: _ } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(false)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}

/// A form with two text inputs and buttons.
///
/// - `name` is a text input whose value is kept by the form.
/// - `comment` is a text input that keeps its value itself.
/// - `greeting` is displayed while the name is not empty.
/// - `submit` counts submissions and emits `submitted` with the name.
/// - `status` displays the number of submissions.
/// - `reset` is displayed after the first submission; it clears the name and the count.
#[derive(Debug, Clone, Default)]
pub struct MyForm {
    name: String,
    submit_count: u32,
    submitted: EventEmitter<String>,
}

impl MyForm {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a handler called with the name when the form is submitted.
    pub fn on_submitted<W: Widget>(
        mut self,
        ctx: &RenderContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self {
        self.submitted.add_handler(ctx, handler);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn submit_count(&self) -> u32 {
        self.submit_count
    }

    fn name_edited(&mut self, event: Event<String>) -> anyhow::Result<()> {
        self.name = event.into_data();
        Ok(())
    }

    fn submit_triggered(&mut self, _event: Event<()>) -> anyhow::Result<()> {
        self.submit_count += 1;
        self.submitted.emit(self.name.clone());
        Ok(())
    }

    fn reset_triggered(&mut self, _event: Event<()>) -> anyhow::Result<()> {
        self.name.clear();
        self.submit_count = 0;
        Ok(())
    }
}

impl Widget for MyForm {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        let mut layout = Layout::new()
            .with_child(
                "name",
                TextInput::new()
                    .with_value(&self.name)
                    .on_value_edited(ctx, Self::name_edited)
                    .arc(),
            )?
            .with_child("comment", TextInput::new().arc())?
            .with_child(
                "submit",
                Button::new("Submit")
                    .on_triggered(ctx, Self::submit_triggered)
                    .arc(),
            )?
            .with_child(
                "status",
                Text::new(format!("Submitted {} times", self.submit_count)).arc(),
            )?;
        if !self.name.is_empty() {
            let greeting = Text::new(format!("Hello, {}!", self.name));
            layout = layout.with_child("greeting", greeting.arc())?;
        }
        if self.submit_count > 0 {
            let reset = Button::new("Reset").on_triggered(ctx, Self::reset_triggered);
            layout = layout.with_child("reset", reset.arc())?;
        }
        Ok(layout.arc())
    }

    fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
        let Self {
            name: _,
            submit_count: _,
            submitted,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        self.submitted.update(submitted);
        Ok(false)
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }
}
