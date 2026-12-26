use {
    crate::common::TestWindow,
    std::{thread::sleep, time::Duration},
    widgem::{
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            style::{WidgetWithItemStyle, WidgetWithLayoutStyle, values::SizePolicy},
            widget::{Build, Widget, WidgetCommon},
            widgets::{Block, Label, ScrollArea, Window},
        },
        shortcut::KeyCombinations,
    },
    widgem_tester::{Context, Key},
};

/// Creates a column of 20 labels.
fn text_items() -> anyhow::Result<Block> {
    let mut column = Block::vertical();
    for i in 0..20 {
        column = column.with_child(i, Label::new(format!("text item {i}")).arc())?;
    }
    Ok(column)
}

/// Builds a window with a scroll area, until the user requests to close the window.
/// The "R" shortcut of the window changes whether the window is resizable.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
pub struct RootWidget {
    resizable: bool,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    pub fn new() -> Self {
        Self {
            resizable: true,
            closed: false,
            common: WidgetCommon::default(),
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }

    fn toggle_resizable(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.resizable = !self.resizable;
        Ok(())
    }
}

impl Build for RootWidget {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let content = text_items()?.with_default_padding();
        let scroll_area = ScrollArea::new(content.arc()).with_size_policy_x(SizePolicy::Expanding);
        let window = Window::new(module_path!())
            .with_resizable(self.resizable)
            .on_close_requested(ctx, Self::close_requested)
            .on_shortcut(
                ctx,
                KeyCombinations::from_str_portable("R")?,
                Self::toggle_resizable,
            )
            .with_child(0, scroll_area.arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
pub fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("scroll area")?;
    window.resize(150, 150)?;
    window.snapshot("resized 150x150")?;

    // Avoid conflict with macos window resizing
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
    }
    // scroll down button
    window.mouse_move(144, 144)?;
    sleep(Duration::from_secs(1));
    ctx.mouse_left_click()?;
    sleep(Duration::from_secs(1));
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
    }
    window.snapshot("step down")?;
    ctx.mouse_scroll_down()?;
    window.snapshot("scroll down")?;
    window.resize(110, 150)?;
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
    }
    window.mouse_move(10, 10)?;
    window.mouse_move(-100, -100)?;
    window.snapshot("resized 110x150")?;
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
        sleep(Duration::from_secs(1));
    }
    window.resize(100, 150)?;
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
    }
    window.mouse_move(-100, -100)?;
    window.snapshot("resized 100x150")?;
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Unicode('r'))?;
        sleep(Duration::from_secs(1));
    }
    // horizontal scroll slider
    window.mouse_move(30, 145)?;
    ctx.mouse_left_press()?;
    window.mouse_move(100, 145)?;
    ctx.mouse_left_release()?;
    window.snapshot("scroll right")?;
    window.resize(160, 150)?;
    window.snapshot("resized 160x150")?;
    window.resize(160, 500)?;
    window.snapshot("resized 160x500")?;
    window.resize(160, 600)?;
    window.snapshot("resized 160x600")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn layout(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| {
        TestWindow::new(|| {
            Window::new(module_path!())
                .with_default_padding()
                .with_child(0, Label::new("before").arc())?
                .with_child(1, ScrollArea::new(text_items()?.arc()).arc())?
                .with_child(2, Label::new("after").arc())
        })
    })?;

    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("initial")?;
    window.resize(300, 800)?;
    window.snapshot("resized to 300x800")?;
    window.resize(300, 350)?;
    window.snapshot("resized to 300x350")?;

    window.close()?;
    Ok(())
}
