//! Example application used by the end-to-end tests.

use crate::declarative::{
    event::{Event, EventEmitter},
    input::{KeyCode, KeyboardInput, WidgetWithKeyEvents},
    render_context::RenderContext,
    render_output::RenderOutput,
    widget::{Render, Widget, WidgetCommon},
    widgets::{Button, Layout, Text, TextInput, Window},
};

#[cfg(test)]
mod tests;

/// Stylesheet added by `MyApp` when the dark theme is requested.
/// It redefines variables of the built-in theme.
pub const DARK_THEME_CSS: &str = "
    :root {
        --foreground: #ffffff;
        --background: #202020;
    }
";

/// The root widget: a window containing a `MyForm`.
/// The window title shows the name that was submitted last.
/// When the form requests the dark theme, the application switches to it.
#[derive(Debug, Clone, Default, Widget)]
pub struct MyApp {
    #[hidden]
    submitted_name: Option<String>,
    #[hidden]
    is_dark: bool,
    common: WidgetCommon,
}

impl MyApp {
    fn form_submitted(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.submitted_name = Some(event.into_data());
        Ok(())
    }

    fn dark_theme_requested(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if !self.is_dark {
            event.system().add_css(DARK_THEME_CSS)?;
            self.is_dark = true;
        }
        Ok(())
    }
}

impl Render for MyApp {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let title = match &self.submitted_name {
            Some(name) => format!("My app: {name}"),
            None => "My app".into(),
        };
        Ok(Window::new(title)
            .with_child(
                "form",
                MyForm::new()
                    .on_submitted(ctx, Self::form_submitted)
                    .on_dark_theme_requested(ctx, Self::dark_theme_requested)
                    .arc(),
            )?
            .arc()
            .into())
    }
}

/// A form with two text inputs and buttons.
///
/// - `name` is a text input whose value is kept by the form.
/// - `comment` is a text input that keeps its value itself.
/// - `greeting` is displayed while the name is not empty.
/// - `submit` counts submissions and emits `submitted` with the name.
///   Pressing `d` on it emits `dark_theme_requested`.
/// - `status` displays the number of submissions.
/// - `reset` is displayed after the first submission; it clears the name and the count.
#[derive(Debug, Clone, Default, Widget)]
pub struct MyForm {
    #[hidden]
    name: String,
    #[hidden]
    submit_count: u32,
    /// Emitted with the name when the form is submitted.
    submitted: EventEmitter<String>,
    /// Emitted when the user asks for the dark theme.
    dark_theme_requested: EventEmitter<()>,
    common: WidgetCommon,
}

impl MyForm {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn submit_count(&self) -> u32 {
        self.submit_count
    }

    fn name_edited(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.name = event.into_data();
        Ok(())
    }

    fn submit_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.submit_count += 1;
        self.submitted.emit(self.name.clone());
        Ok(())
    }

    fn submit_keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<()> {
        let input = event.data();
        if input.key() == Some(KeyCode::Char('d')) && input.is_pressed() {
            self.dark_theme_requested.emit(());
        }
        Ok(())
    }

    fn reset_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.name.clear();
        self.submit_count = 0;
        Ok(())
    }
}

impl Render for MyForm {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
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
                    .on_keyboard_input(ctx, Self::submit_keyboard_input)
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
        Ok(layout.arc().into())
    }
}
