use {
    widgem::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::WidgetWithLayoutStyle,
        widget::{Build, Widget, WidgetCommon},
        widgets::{RadioButton, RadioGroup, Window},
    },
    widgem_tester::{Context, Key},
};

/// Builds a window with radio buttons, until the user requests to close the window.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct RootWidget {
    choice: u32,
    /// The value of the group of disabled radio buttons.
    disabled_choice: u32,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    fn new() -> Self {
        Self {
            choice: 1,
            disabled_choice: 2,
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
        let choice = RadioGroup::new(ctx, bind!(self.choice)).with_ref(ctx.new_ref());
        let disabled = RadioGroup::new(ctx, bind!(self.disabled_choice)).with_ref(ctx.new_ref());
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(0, RadioButton::new(&choice, 1, "First option").arc())?
            .with_child(1, RadioButton::new(&choice, 2, "Second option").arc())?
            .with_child(2, RadioButton::new(&choice, 3, "Third option").arc())?
            .with_child(3, choice.arc())?
            .with_child(
                4,
                RadioButton::new(&disabled, 1, "Disabled option")
                    .with_enabled(false)
                    .arc(),
            )?
            .with_child(
                5,
                RadioButton::new(&disabled, 2, "Disabled checked option")
                    .with_enabled(false)
                    .arc(),
            )?
            .with_child(6, disabled.arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("radio buttons")?;

    // Over the image of the second radio button.
    window.mouse_move(18, 48)?;
    ctx.mouse_left_press()?;
    window.snapshot("second held down")?;
    window.mouse_move(18, 200)?;
    window.snapshot("pointer left second")?;
    window.mouse_move(18, 48)?;
    window.snapshot("pointer returned to second")?;
    ctx.mouse_left_release()?;
    window.snapshot("second checked")?;

    // The arrow keys move the focus inside the group and check the button.
    ctx.input_key(Key::DownArrow)?;
    window.snapshot("third checked with arrow key")?;
    ctx.input_key(Key::DownArrow)?;
    window.snapshot("first checked with arrow key")?;
    ctx.input_key(Key::UpArrow)?;
    window.snapshot("third checked again")?;
    // Space and Enter do nothing with a checked radio button, and the group
    // is the only stop of the Tab key.
    ctx.input_key(Key::Space)?;
    ctx.input_key(Key::Return)?;
    ctx.input_key(Key::Tab)?;

    // Over the text of the first radio button.
    window.mouse_move(60, 21)?;
    ctx.mouse_left_click()?;
    window.snapshot("first checked with click on text")?;

    window.close()?;
    Ok(())
}
