//! Example application used by the end-to-end tests.

use {
    crate::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, EventEmitter},
        input::{KeyboardInput, WidgetWithKeyEvents},
        widget::{Build, Widget, WidgetCommon},
        widgets::{Block, Button, Text, TextInput, Window},
    },
    derive_more::Debug,
    winit::keyboard::Key,
};

#[cfg(test)]
mod tests;

/// Stylesheet added by `MyApp` when the dark theme is requested.
/// It redefines variables of the built-in theme.
const DARK_THEME_CSS: &str = "
    :root {
        --foreground: #ffffff;
        --background: #202020;
    }
";

/// The root widget: a window containing a `MyForm`.
/// The window title shows the name that was submitted last.
/// When the form requests the dark theme, the application switches to it.
#[derive(Debug, Clone, Default, Widget)]
pub(crate) struct MyApp {
    submitted_name: Option<String>,
    is_dark: bool,
    #[debug(skip)]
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

impl Build for MyApp {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let title = match &self.submitted_name {
            Some(name) => format!("My app: {name}"),
            None => "My app".into(),
        };
        Ok(Window::new(title)
            .with_child(
                MyForm::new()
                    .with_key("form")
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
struct MyForm {
    name: String,
    submit_count: u32,
    /// Emitted with the name when the form is submitted.
    #[debug(skip)]
    submitted: EventEmitter<String>,
    /// Emitted when the user asks for the dark theme.
    #[debug(skip)]
    dark_theme_requested: EventEmitter<()>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl MyForm {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    fn submit_count(&self) -> u32 {
        self.submit_count
    }

    fn submit_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.submit_count += 1;
        self.submitted.emit(self.name.clone());
        Ok(())
    }

    /// Called before the Submit button handles a key. Consumes the D key.
    fn submit_keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.logical_key != Key::Character("d".into()) {
            return Ok(false);
        }
        if input.is_pressed() {
            self.dark_theme_requested.emit(());
        }
        Ok(true)
    }

    fn reset_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.name.clear();
        self.submit_count = 0;
        Ok(())
    }
}

impl Build for MyForm {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut layout = Block::vertical()
            .with_child(
                TextInput::new()
                    .with_key("name")
                    .bind_value(ctx, bind!(self.name))
                    .arc(),
            )?
            .with_child(TextInput::new().with_key("comment").arc())?
            .with_child(
                Button::new("Submit")
                    .with_key("submit")
                    .on_triggered(ctx, Self::submit_triggered)
                    .before_keyboard_input(ctx, Self::submit_keyboard_input)
                    .arc(),
            )?
            .with_child(
                Text::new()
                    .with_key("status")
                    .with_text(format!("Submitted {} times", self.submit_count))
                    .arc(),
            )?;
        if !self.name.is_empty() {
            let greeting = Text::new()
                .with_key("greeting")
                .with_text(format!("Hello, {}!", self.name));
            layout = layout.with_child(greeting.arc())?;
        }
        if self.submit_count > 0 {
            let reset = Button::new("Reset")
                .with_key("reset")
                .on_triggered(ctx, Self::reset_triggered);
            layout = layout.with_child(reset.arc())?;
        }
        Ok(layout.arc().into())
    }
}
