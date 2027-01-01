use {
    std::{thread::sleep, time::Duration},
    widgem::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::{WidgetWithLayoutStyle, values::GridAutoFlow},
        widget::{Build, Widget, WidgetCommon},
        widgets::{Label, TextInput, Window},
    },
    widgem_tester::{Context, Key},
};

/// Builds a window with a text input, until the user requests to close the window.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct RootWidget {
    /// Whether the window has a label to the left of the text input.
    with_placeholder: bool,
    text: String,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    pub(crate) fn new(with_placeholder: bool) -> Self {
        Self {
            with_placeholder,
            text: "Hello world".into(),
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
        let mut window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested);
        if self.with_placeholder {
            window = window
                .with_grid_auto_flow(GridAutoFlow::Column)
                .with_child(Label::new("Placeholder").arc())?;
        }
        let input = TextInput::new().bind_value(ctx, bind!(self.text));
        // The key keeps the input with its state when the placeholder is added or removed.
        window = window.with_child(input.with_key("input").arc())?;
        output = output.with_child(window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn keys(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| RootWidget::new(false))?;
    ctx.set_blinking_expected(true);
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("window with text input - text Hello world")?;
    ctx.input_key(Key::RightArrow)?;
    window.snapshot("cursor moved to the right of H")?;
    ctx.input_key_combination(&[Key::Shift, Key::RightArrow])?;
    ctx.set_blinking_expected(false);
    window.snapshot("selected e")?;
    ctx.input_key(Key::RightArrow)?;
    ctx.set_blinking_expected(true);
    window.snapshot("cleared selection and cursor moved to the right of He")?;
    ctx.input_key(Key::LeftArrow)?;
    window.snapshot("cursor moved to the right of H")?;

    let word_jump_modifier = if cfg!(target_os = "macos") {
        Key::Option
    } else {
        Key::Control
    };
    let end_of_line = if cfg!(target_os = "macos") {
        vec![Key::Meta, Key::RightArrow]
    } else {
        vec![Key::End]
    };

    ctx.input_key_combination(&[word_jump_modifier, Key::RightArrow])?;
    window.snapshot("cursor moved to the right of Hello")?;
    ctx.input_key_combination(&[word_jump_modifier, Key::RightArrow])?;
    window.snapshot("cursor moved to the end")?;
    ctx.input_key_combination(&[word_jump_modifier, Key::LeftArrow])?;
    window.snapshot("cursor moved to the right of Hello after space")?;
    ctx.input_key_combination(&[word_jump_modifier, Key::LeftArrow])?;
    window.snapshot("cursor moved to the start")?;
    ctx.input_key_combination(&end_of_line)?;
    window.snapshot("cursor moved to the end")?;
    ctx.input_key_combination(&[Key::Shift, Key::LeftArrow])?;
    ctx.set_blinking_expected(false);
    window.snapshot("selected d")?;
    ctx.input_key(Key::LeftArrow)?;
    ctx.set_blinking_expected(true);
    window.snapshot("cleared selection and cursor moved to the right of worl")?;
    ctx.input_key_combination(&[word_jump_modifier, Key::Shift, Key::LeftArrow])?;
    ctx.set_blinking_expected(false);
    window.snapshot("selected worl")?;
    ctx.input_key_combination(&end_of_line)?;
    ctx.input_text(" Lorem Ipsum")?;
    ctx.set_blinking_expected(true);
    window.snapshot("added space Lorem Ipsum to the end")?;
    // Checking horizontal scroll.
    ctx.input_key_combination(&[word_jump_modifier, Key::LeftArrow])?;
    ctx.input_key_combination(&[word_jump_modifier, Key::LeftArrow])?;
    ctx.input_key_combination(&[word_jump_modifier, Key::LeftArrow])?;
    window.snapshot("cursor moved to the right of Hello after space")?;
    ctx.input_key(Key::LeftArrow)?;
    window.snapshot("cursor moved to the right of Hello and scrolled")?;
    ctx.input_key(Key::LeftArrow)?;
    window.snapshot("cursor moved to the right of Hell and scrolled")?;
    ctx.input_key(Key::LeftArrow)?;
    window.snapshot("cursor moved to the right of Hel and scrolled")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub(crate) fn empty(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| RootWidget::new(false))?;
    ctx.set_blinking_expected(true);
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("window with text input - text Hello world")?;

    let select_all = if cfg!(target_os = "macos") {
        vec![Key::Meta, Key::Unicode('a')]
    } else {
        vec![Key::Control, Key::Unicode('a')]
    };
    ctx.input_key_combination(&select_all)?;
    ctx.set_blinking_expected(false);
    window.snapshot("selected all")?;

    ctx.input_key(Key::Backspace)?;
    ctx.set_blinking_expected(true);
    window.snapshot("deleted all")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
fn mouse(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| RootWidget::new(false))?;
    ctx.set_blinking_expected(true);
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("text input")?;
    window.mouse_move(48, 27)?;
    ctx.mouse_left_click()?;
    // TODO: wait for screenshot change while capturing with blinking
    sleep(Duration::from_secs(1));
    window.snapshot("cursor moved after hello")?;
    window.mouse_move(73, 29)?;
    ctx.mouse_left_press()?;
    sleep(Duration::from_secs(1));
    window.snapshot("cursor moved after wor")?;
    window.mouse_move(52, 17)?;
    ctx.mouse_left_release()?;
    ctx.set_blinking_expected(false);
    sleep(Duration::from_secs(1));
    window.snapshot("selected wor")?;
    // Click on the border/padding.
    window.mouse_move(48, 14)?;
    ctx.mouse_left_click()?;
    ctx.set_blinking_expected(true);
    sleep(Duration::from_secs(1));
    window.snapshot("cursor moved to beginning")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub(crate) fn resize(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| RootWidget::new(true))?;
    ctx.set_blinking_expected(true);
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("text input")?;

    window.resize(280, 50)?;
    window.snapshot("expand horizontally")?;

    window.resize(280, 10)?;
    window.snapshot("min vertical size")?;

    window.resize(180, 100)?;
    window.snapshot("normal horizontal and not expanding vertical")?;

    window.resize(10, 100)?;
    window.snapshot("min horizontal size")?;

    window.resize(10, 10)?;
    window.snapshot("min size")?;

    window.close()?;
    Ok(())
}
