use {
    widgem::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::WidgetWithLayoutStyle,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Checkbox, Window},
    },
    widgem_tester::{Context, Key},
};

/// Builds a window with checkboxes, until the user requests to close the window.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct RootWidget {
    first: bool,
    second: bool,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    fn new() -> Self {
        Self {
            first: false,
            second: true,
            closed: false,
            common: WidgetCommon::default(),
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

impl Build for RootWidget {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let first = Checkbox::new("First option").bind_is_checked(ctx, bind!(self.first));
        let second = Checkbox::new("Second option").bind_is_checked(ctx, bind!(self.second));
        let disabled = Checkbox::new("Disabled option").with_enabled(false);
        let disabled_checked = Checkbox::new("Disabled checked option")
            .with_is_checked(true)
            .with_enabled(false);
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(0, first.arc())?
            .with_child(1, second.arc())?
            .with_child(2, disabled.arc())?
            .with_child(3, disabled_checked.arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("checkboxes")?;

    // Over the image of the first checkbox.
    window.mouse_move(18, 21)?;
    ctx.mouse_left_press()?;
    window.snapshot("first held down")?;
    window.mouse_move(18, 200)?;
    window.snapshot("pointer left first")?;
    window.mouse_move(18, 21)?;
    window.snapshot("pointer returned to first")?;
    ctx.mouse_left_release()?;
    window.snapshot("first checked")?;

    ctx.input_key(Key::Tab)?;
    window.snapshot("second focused")?;
    ctx.input_key(Key::Space)?;
    window.snapshot("second unchecked")?;
    // Enter does nothing. If it toggled the checkbox, the click would uncheck it.
    ctx.input_key(Key::Return)?;

    // Over the text of the second checkbox.
    window.mouse_move(60, 48)?;
    ctx.mouse_left_click()?;
    window.snapshot("second checked")?;

    window.close()?;
    Ok(())
}
